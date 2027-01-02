package app.qingjian.inputmethod.voice

import android.annotation.SuppressLint
import android.content.Context
import android.content.res.AssetManager
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Handler
import android.os.Looper
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread
import kotlin.math.sqrt

/**
 * 基于 `sherpa-onnx` 的多模型离线语音识别器（支持自动切换预设、空闲 5 分钟自动释放内存）：
 * - **录音与模型加载完全并行解耦**：按下即刻启动 `AudioRecord` 采集音频并缓冲至队列，
 *   冷启动加载模型期间不丢弃开口第一个字；模型就绪后自动回放缓冲队列并无缝衔接实时流。
 * - **改良伪流式（`sensevoice_vad`）**：Silero VAD 0.22s 快速断句 + 每 0.65s 滑动窗口增量预览。
 * - **真流式 + 自动标点（`online_transducer` / `online_paraformer`）**：`OnlineRecognizer` 毫秒级逐字上屏，
 *   停顿（0.8s）或结束时调用 `OfflinePunctuation`（CT-Transformer）自动补标点。
 */
class SherpaRecognizer(private val context: Context) : VoiceRecognizer {
    override val available: Boolean
        get() = OfflineVoiceModel.activeInstalledPreset(context) != null && runtimePresent()

    override val needsMicrophone = true

    private val main = Handler(Looper.getMainLooper())
    private val recording = AtomicBoolean(false)
    private val cancelled = AtomicBoolean(false)
    private val previewBusy = AtomicBoolean(false)
    private val queueLock = Object()
    private val pcmQueue = ArrayDeque<FloatArray>()
    private var queuedSamples = 0
    private var audioDone = false

    private var listener: VoiceRecognizer.Listener? = null
    private var activePreset: OfflineVoiceModel.ModelPreset? = null

    private val committedSegments = ArrayList<String>()
    private val fallbackPcm = ArrayList<Float>()
    private val vadQueue = ArrayList<Float>()
    private val liveSpeechPcm = ArrayList<Float>()
    private var lastPreviewSamples = 0
    private var vadUsed = false
    private var onlineStream: Any? = null
    private var lastOnlinePartial = ""

    private val unloadTask = Runnable {
        if (!recording.get() && activeSessionCount.get() == 0) {
            unloadModels()
        }
    }

    @SuppressLint("MissingPermission")
    override fun start(listener: VoiceRecognizer.Listener) {
        val preset = OfflineVoiceModel.activeInstalledPreset(context)
        if (preset == null || !runtimePresent()) {
            listener.onError(
                if (preset == null) {
                    "离线语音模型未下载，请在设置 → 语音识别中选择并下载模型组合"
                } else {
                    "当前安装包未内置 sherpa-onnx 运行库"
                },
            )
            return
        }
        main.removeCallbacks(unloadTask)
        this.listener = listener
        this.activePreset = preset
        recording.set(true)
        cancelled.set(false)
        previewBusy.set(false)
        synchronized(queueLock) {
            pcmQueue.clear()
            queuedSamples = 0
            audioDone = false
        }
        clearSessionBuffers()
        vadUsed = false
        onlineStream = null
        activeSessionCount.incrementAndGet()

        // 1) 第 0ms 立即启动麦克风采集，绝不被冷启动模型加载阻塞导致首句漏录
        thread(name = "hspinput-sherpa-rec", isDaemon = true) {
            val minBuf = AudioRecord.getMinBufferSize(
                SAMPLE_RATE,
                AudioFormat.CHANNEL_IN_MONO,
                AudioFormat.ENCODING_PCM_16BIT,
            ).coerceAtLeast(SAMPLE_RATE / 5)
            val recorder = AudioRecord(
                MediaRecorder.AudioSource.MIC,
                SAMPLE_RATE,
                AudioFormat.CHANNEL_IN_MONO,
                AudioFormat.ENCODING_PCM_16BIT,
                minBuf,
            )
            if (recorder.state != AudioRecord.STATE_INITIALIZED) {
                recorder.release()
                val wasCancelled = cancelled.getAndSet(true)
                synchronized(queueLock) {
                    audioDone = true
                    queueLock.notifyAll()
                }
                if (!wasCancelled) {
                    main.post {
                        val cb = this.listener
                        this.listener = null
                        cb?.onError("无法初始化麦克风录音")
                    }
                }
                return@thread
            }
            val chunk = ShortArray(1024)
            try {
                recorder.startRecording()
                while (recording.get() && !cancelled.get()) {
                    val read = recorder.read(chunk, 0, chunk.size)
                    if (read <= 0) continue
                    var sum = 0.0
                    val floats = FloatArray(read) { i ->
                        val f = chunk[i] / 32768f
                        sum += f * f
                        f
                    }
                    val rms = sqrt(sum / read).toFloat()
                    val level = (rms * 5f).coerceIn(0f, 1f)
                    main.post { this.listener?.onLevel(level) }

                    synchronized(queueLock) {
                        if (queuedSamples < MAX_QUEUED_SAMPLES) {
                            pcmQueue.addLast(floats)
                            queuedSamples += floats.size
                            queueLock.notifyAll()
                        }
                    }
                }
            } finally {
                runCatching { recorder.stop() }
                recorder.release()
                synchronized(queueLock) {
                    audioDone = true
                    queueLock.notifyAll()
                }
            }
        }

        // 2) 并行加载/复用原生模型，就绪后自动回放队列中的全部音频并消费实时流，结束时冲刷尾段
        thread(name = "hspinput-sherpa-dec", isDaemon = true) {
            try {
                runDecodeLoop(preset)
            } catch (e: Exception) {
                if (!cancelled.get()) {
                    main.post {
                        val cb = this.listener
                        this.listener = null
                        cb?.onError("离线识别失败：${e.message}")
                    }
                }
            } finally {
                releaseOnlineStream()
                clearSessionBuffers()
                activeSessionCount.decrementAndGet()
                main.removeCallbacks(unloadTask)
                main.postDelayed(unloadTask, IDLE_UNLOAD_MS)
            }
        }
    }

    private fun runDecodeLoop(preset: OfflineVoiceModel.ModelPreset) {
        val isOnline = preset.kind != OfflineVoiceModel.KIND_SENSEVOICE_VAD
        var vad: Any? = null
        var onRec: Any? = null
        var onStream: Any? = null

        if (isOnline) {
            onRec = ensureOnlineRecognizer(context, preset)
            // 顺手预热标点模型，避免停顿加标点时卡顿
            runCatching { ensurePunctuation(context, preset) }
            if (cancelled.get()) return
            onStream = onRec.javaClass.getMethod("createStream", String::class.java).invoke(onRec, "")
            synchronized(this) { onlineStream = onStream }
        } else {
            vad = runCatching { ensureSenseVoiceVad(context, preset) }.getOrNull()?.also { v ->
                runCatching { v.javaClass.getMethod("reset").invoke(v) }
                synchronized(this) { vadUsed = true }
            }
            // 冷启动时同步预热主识别模型，避免首段出字等待
            runCatching { ensureSenseVoiceRecognizer(context, preset) }
        }

        while (!cancelled.get()) {
            val batch = drainPendingPcm()
            if (batch == null) {
                // audioDone == true 且队列已全部排空，退出循环进入尾段冲刷
                break
            }
            for (floats in batch) {
                if (cancelled.get()) return
                if (onRec != null && onStream != null) {
                    feedOnlineChunk(preset, onRec, onStream, floats)
                } else if (vad != null) {
                    feedVadAndPreview(preset, vad, floats)
                } else {
                    synchronized(this) {
                        for (f in floats) fallbackPcm.add(f)
                    }
                }
            }
        }

        if (cancelled.get()) return

        val finalText = if (isOnline) {
            finishOnline(preset, onRec!!, onStream)
        } else {
            finishSenseVoice(preset)
        }
        main.post {
            if (!cancelled.get()) {
                val cb = listener
                listener = null
                cb?.onFinal(finalText)
            }
        }
    }

    /** 取走当前所有待处理音频块；若队列空且录音未结束则短暂等待；若已结束且队列空返回 null。 */
    private fun drainPendingPcm(): List<FloatArray>? {
        synchronized(queueLock) {
            while (pcmQueue.isEmpty() && !audioDone && !cancelled.get()) {
                runCatching { queueLock.wait(50) }
            }
            if (cancelled.get()) return null
            if (pcmQueue.isEmpty() && audioDone) return null
            val out = ArrayList<FloatArray>(pcmQueue.size)
            while (pcmQueue.isNotEmpty()) {
                val chunk = pcmQueue.removeFirst()
                queuedSamples = (queuedSamples - chunk.size).coerceAtLeast(0)
                out.add(chunk)
            }
            return out
        }
    }

    /** 真流式分块送入：逐字实时刷新 `onPartial`，遇端点立即加标点固化并重置流。 */
    private fun feedOnlineChunk(
        preset: OfflineVoiceModel.ModelPreset,
        rec: Any,
        stream: Any,
        floats: FloatArray,
    ) {
        val streamCls = stream.javaClass
        val recCls = rec.javaClass
        streamCls.getMethod("acceptWaveform", FloatArray::class.java, Int::class.javaPrimitiveType)
            .invoke(stream, floats, SAMPLE_RATE)
        val isReady = recCls.getMethod("isReady", streamCls)
        val decode = recCls.getMethod("decode", streamCls)
        while (isReady.invoke(rec, stream) as Boolean) {
            decode.invoke(rec, stream)
        }
        val res = recCls.getMethod("getResult", streamCls).invoke(rec, stream)
        val liveText = (res.javaClass.getMethod("getText").invoke(res) as? String).orEmpty().trim()
        val isEndpoint = recCls.getMethod("isEndpoint", streamCls).invoke(rec, stream) as Boolean

        if (isEndpoint && liveText.isNotEmpty()) {
            val punctuated = applyPunctuation(context, preset, liveText)
            recCls.getMethod("reset", streamCls).invoke(rec, stream)
            val full = synchronized(this) {
                committedSegments.add(punctuated)
                lastOnlinePartial = ""
                committedSegments.joinToString("")
            }
            if (!cancelled.get()) main.post { this.listener?.onPartial(full) }
        } else if (liveText != lastOnlinePartial) {
            val full = synchronized(this) {
                lastOnlinePartial = liveText
                committedSegments.joinToString("") + liveText
            }
            if (full.isNotEmpty() && !cancelled.get()) {
                main.post { this.listener?.onPartial(full) }
            }
        }
    }

    /** 改良伪流式：Silero VAD 0.22s 快速断句 + 说话中每 0.65s 异步快照预览当前句。 */
    private fun feedVadAndPreview(
        preset: OfflineVoiceModel.ModelPreset,
        vad: Any,
        floats: FloatArray,
    ) {
        val windows = ArrayList<FloatArray>()
        synchronized(this) {
            for (f in floats) {
                vadQueue.add(f)
                fallbackPcm.add(f)
            }
            while (vadQueue.size >= VAD_WINDOW) {
                val win = FloatArray(VAD_WINDOW) { vadQueue[it] }
                vadQueue.subList(0, VAD_WINDOW).clear()
                windows.add(win)
            }
        }
        val accept = vad.javaClass.getMethod("acceptWaveform", FloatArray::class.java)
        val isSpeech = vad.javaClass.getMethod("isSpeechDetected")
        for (win in windows) {
            runCatching { accept.invoke(vad, win) }
            val speaking = runCatching { isSpeech.invoke(vad) as Boolean }.getOrDefault(false)
            if (speaking) {
                synchronized(this) {
                    for (f in win) liveSpeechPcm.add(f)
                    if (liveSpeechPcm.size > MAX_PREVIEW_SAMPLES) {
                        val drop = liveSpeechPcm.size - MAX_PREVIEW_SAMPLES
                        liveSpeechPcm.subList(0, drop).clear()
                    }
                }
            }
        }
        val drained = drainVadSegments(preset, vad, emitPartial = true)
        if (drained) {
            synchronized(this) {
                liveSpeechPcm.clear()
                lastPreviewSamples = 0
            }
            return
        }
        // 未断句但持续说话：用当前未切段录音尾部做 0.8s 滑动预览（不丢句首起音）
        val snapshot: FloatArray? = synchronized(this) {
            val source = if (committedSegments.isEmpty()) fallbackPcm else liveSpeechPcm
            if (recording.get() &&
                source.size - lastPreviewSamples >= PREVIEW_STEP_SAMPLES &&
                source.size >= MIN_PREVIEW_SAMPLES &&
                previewBusy.compareAndSet(false, true)
            ) {
                lastPreviewSamples = source.size
                val start = (source.size - MAX_PREVIEW_SAMPLES).coerceAtLeast(0)
                FloatArray(source.size - start) { source[start + it] }
            } else {
                null
            }
        }
        if (snapshot != null) {
            thread(name = "hspinput-sherpa-preview", isDaemon = true) {
                try {
                    if (!recording.get() || cancelled.get()) return@thread
                    val partial = runCatching { decodeSenseVoice(context, preset, snapshot).trim() }
                        .getOrNull().orEmpty()
                    if (partial.isNotEmpty() && recording.get() && !cancelled.get()) {
                        val full = synchronized(this@SherpaRecognizer) {
                            committedSegments.joinToString("") + partial
                        }
                        main.post { this@SherpaRecognizer.listener?.onPartial(full) }
                    }
                } finally {
                    previewBusy.set(false)
                }
            }
        }
    }

    private fun drainVadSegments(
        preset: OfflineVoiceModel.ModelPreset,
        vad: Any,
        emitPartial: Boolean,
    ): Boolean {
        val emptyMethod = vad.javaClass.getMethod("empty")
        val frontMethod = vad.javaClass.getMethod("front")
        val popMethod = vad.javaClass.getMethod("pop")
        var any = false
        while (!(emptyMethod.invoke(vad) as Boolean)) {
            val seg = frontMethod.invoke(vad)
            popMethod.invoke(vad)
            val samples = seg.javaClass.getMethod("getSamples").invoke(seg) as? FloatArray ?: continue
            if (samples.size < SAMPLE_RATE / 10) continue
            val piece = runCatching { decodeSenseVoice(context, preset, samples).trim() }
                .getOrNull().orEmpty()
            if (piece.isNotEmpty()) {
                any = true
                val preview = synchronized(this) {
                    committedSegments.add(piece)
                    committedSegments.joinToString("")
                }
                if (emitPartial && !cancelled.get()) {
                    main.post { this.listener?.onPartial(preview) }
                }
            }
        }
        return any
    }

    override fun finish() {
        // 只需通知采集线程停止：解码线程会自动等待冷加载完成、排空全部缓冲音频并回调 onFinal
        recording.set(false)
        synchronized(queueLock) { queueLock.notifyAll() }
    }

    private fun finishOnline(
        preset: OfflineVoiceModel.ModelPreset,
        rec: Any,
        stream: Any?,
    ): String {
        if (stream != null) {
            val streamCls = stream.javaClass
            val recCls = rec.javaClass
            // 补 0.4s 尾静音冲刷流式上下文
            streamCls
                .getMethod("acceptWaveform", FloatArray::class.java, Int::class.javaPrimitiveType)
                .invoke(stream, FloatArray(6400), SAMPLE_RATE)
            streamCls.getMethod("inputFinished").invoke(stream)
            val isReady = recCls.getMethod("isReady", streamCls)
            val decode = recCls.getMethod("decode", streamCls)
            while (isReady.invoke(rec, stream) as Boolean) {
                decode.invoke(rec, stream)
            }
            val res = recCls.getMethod("getResult", streamCls).invoke(rec, stream)
            val tail = (res.javaClass.getMethod("getText").invoke(res) as? String).orEmpty().trim()
            if (tail.isNotEmpty()) {
                val punctTail = applyPunctuation(context, preset, tail)
                synchronized(this) { committedSegments.add(punctTail) }
            }
        }
        return synchronized(this) { committedSegments.joinToString("").trim() }
    }

    private fun finishSenseVoice(preset: OfflineVoiceModel.ModelPreset): String {
        val all = synchronized(this) { fallbackPcm.toFloatArray().also { fallbackPcm.clear() } }
        // 18 秒以内的日常语音输入：直接用未切碎的完整录音做一次整句离线解码（前后补 0.15s 静音防裁切起尾音），
        // 彻底避免 VAD 碎片切分丢失整句上下文；超长听写（>18 秒）才走 VAD 分段拼接。
        if (all.size in (SAMPLE_RATE / 6)..(SAMPLE_RATE * 18)) {
            val pad = SAMPLE_RATE * 3 / 20
            val padded = FloatArray(all.size + pad * 2)
            all.copyInto(padded, destinationOffset = pad)
            val whole = runCatching { decodeSenseVoice(context, preset, padded).trim() }
                .getOrNull()
                .orEmpty()
            if (whole.isNotEmpty()) return whole
        }
        val usedVad = synchronized(this) { vadUsed }
        if (usedVad) {
            val vad = ensureSenseVoiceVad(context, preset)
            val tail = synchronized(this) {
                if (vadQueue.isNotEmpty()) {
                    FloatArray(VAD_WINDOW) { idx -> vadQueue.getOrElse(idx) { 0f } }
                        .also { vadQueue.clear() }
                } else {
                    null
                }
            }
            if (tail != null) {
                vad.javaClass.getMethod("acceptWaveform", FloatArray::class.java).invoke(vad, tail)
            }
            vad.javaClass.getMethod("flush").invoke(vad)
            drainVadSegments(preset, vad, emitPartial = false)
            val joined = synchronized(this) { committedSegments.joinToString("").trim() }
            if (joined.isNotEmpty()) return joined
        }
        return decodeSenseVoice(context, preset, all).trim()
    }

    override fun cancel() {
        cancelled.set(true)
        recording.set(false)
        listener = null
        synchronized(queueLock) {
            pcmQueue.clear()
            queuedSamples = 0
            queueLock.notifyAll()
        }
    }

    private fun releaseOnlineStream() {
        val stream = synchronized(this) { onlineStream.also { onlineStream = null } }
        if (stream != null) {
            runCatching { stream.javaClass.getMethod("release").invoke(stream) }
        }
    }

    private fun clearSessionBuffers() {
        synchronized(this) {
            committedSegments.clear()
            fallbackPcm.clear()
            vadQueue.clear()
            liveSpeechPcm.clear()
            lastPreviewSamples = 0
            lastOnlinePartial = ""
        }
    }

    companion object {
        private const val SAMPLE_RATE = 16_000
        private const val VAD_WINDOW = 512
        private const val PREVIEW_STEP_SAMPLES = 10_400 // 0.65 秒增量预览
        private const val MIN_PREVIEW_SAMPLES = 8_000 // 至少 0.5 秒才触发预览
        private const val MAX_PREVIEW_SAMPLES = 16_000 * 10
        private const val MAX_QUEUED_SAMPLES = 16_000 * 60
        private const val IDLE_UNLOAD_MS = 300_000L // 空闲 5 分钟自动释放原生内存

        private val activeSessionCount = java.util.concurrent.atomic.AtomicInteger(0)

        @Volatile
        private var loadedPresetId: String? = null

        @Volatile
        private var cachedOfflineRec: Any? = null

        @Volatile
        private var cachedVad: Any? = null

        @Volatile
        private var cachedOnlineRec: Any? = null

        @Volatile
        private var cachedPunct: Any? = null

        private fun runtimePresent(): Boolean =
            runCatching { Class.forName("com.k2fsa.sherpa.onnx.OfflineRecognizer") }.isSuccess

        @Synchronized
        fun unloadModels() {
            cachedOfflineRec?.let { runCatching { it.javaClass.getMethod("release").invoke(it) } }
            cachedOfflineRec = null
            cachedVad?.let { runCatching { it.javaClass.getMethod("release").invoke(it) } }
            cachedVad = null
            cachedOnlineRec?.let { runCatching { it.javaClass.getMethod("release").invoke(it) } }
            cachedOnlineRec = null
            cachedPunct?.let { runCatching { it.javaClass.getMethod("release").invoke(it) } }
            cachedPunct = null
            loadedPresetId = null
        }

        @Synchronized
        private fun switchPresetIfNeeded(presetId: String) {
            if (loadedPresetId != null && loadedPresetId != presetId) {
                unloadModels()
            }
            loadedPresetId = presetId
        }

        @Synchronized
        private fun ensureSenseVoiceRecognizer(
            context: Context,
            preset: OfflineVoiceModel.ModelPreset,
        ): Any {
            switchPresetIfNeeded(preset.id)
            cachedOfflineRec?.let { return it }
            val root = OfflineVoiceModel.modelsRoot(context)
            val modelPath = preset.fileForRole(root, "model")?.absolutePath ?: error("缺少模型文件")
            val tokensPath = preset.fileForRole(root, "tokens")?.absolutePath ?: error("缺少 tokens.txt")

            val senseCfgCls = Class.forName("com.k2fsa.sherpa.onnx.OfflineSenseVoiceModelConfig")
            val senseCfg = senseCfgCls.getDeclaredConstructor().newInstance()
            senseCfgCls.getMethod("setModel", String::class.java).invoke(senseCfg, modelPath)
            // 固定为 zh 避免短句被 auto 误判为粤语 / 日语 / 韩语导致错字乱码
            senseCfgCls.getMethod("setLanguage", String::class.java).invoke(senseCfg, "zh")
            senseCfgCls
                .getMethod("setUseInverseTextNormalization", Boolean::class.javaPrimitiveType)
                .invoke(senseCfg, true)

            val modelCfgCls = Class.forName("com.k2fsa.sherpa.onnx.OfflineModelConfig")
            val modelCfg = modelCfgCls.getDeclaredConstructor().newInstance()
            modelCfgCls.getMethod("setSenseVoice", senseCfgCls).invoke(modelCfg, senseCfg)
            modelCfgCls.getMethod("setTokens", String::class.java).invoke(modelCfg, tokensPath)
            modelCfgCls.getMethod("setNumThreads", Int::class.javaPrimitiveType).invoke(modelCfg, 2)
            modelCfgCls.getMethod("setProvider", String::class.java).invoke(modelCfg, "cpu")

            val recCfgCls = Class.forName("com.k2fsa.sherpa.onnx.OfflineRecognizerConfig")
            val recCfg = recCfgCls.getDeclaredConstructor().newInstance()
            recCfgCls.getMethod("setModelConfig", modelCfgCls).invoke(recCfg, modelCfg)

            val recCls = Class.forName("com.k2fsa.sherpa.onnx.OfflineRecognizer")
            val rec = recCls.getDeclaredConstructor(AssetManager::class.java, recCfgCls)
                .newInstance(null, recCfg)
            cachedOfflineRec = rec
            return rec
        }

        @Synchronized
        private fun ensureSenseVoiceVad(
            context: Context,
            preset: OfflineVoiceModel.ModelPreset,
        ): Any {
            switchPresetIfNeeded(preset.id)
            cachedVad?.let { return it }
            val root = OfflineVoiceModel.modelsRoot(context)
            val vadPath = preset.fileForRole(root, "vad")?.absolutePath ?: error("缺少 silero_vad.onnx")

            val sileroCls = Class.forName("com.k2fsa.sherpa.onnx.SileroVadModelConfig")
            val sileroCfg = sileroCls.getDeclaredConstructor().newInstance()
            sileroCls.getMethod("setModel", String::class.java).invoke(sileroCfg, vadPath)
            sileroCls.getMethod("setThreshold", Float::class.javaPrimitiveType).invoke(sileroCfg, 0.5f)
            sileroCls
                .getMethod("setMinSilenceDuration", Float::class.javaPrimitiveType)
                .invoke(sileroCfg, 0.60f)
            sileroCls
                .getMethod("setMinSpeechDuration", Float::class.javaPrimitiveType)
                .invoke(sileroCfg, 0.25f)
            sileroCls.getMethod("setWindowSize", Int::class.javaPrimitiveType).invoke(sileroCfg, VAD_WINDOW)
            sileroCls
                .getMethod("setMaxSpeechDuration", Float::class.javaPrimitiveType)
                .invoke(sileroCfg, 12.0f)

            val vadCfgCls = Class.forName("com.k2fsa.sherpa.onnx.VadModelConfig")
            val vadCfg = vadCfgCls.getDeclaredConstructor().newInstance()
            vadCfgCls.getMethod("setSileroVadModelConfig", sileroCls).invoke(vadCfg, sileroCfg)
            vadCfgCls.getMethod("setSampleRate", Int::class.javaPrimitiveType).invoke(vadCfg, SAMPLE_RATE)
            vadCfgCls.getMethod("setNumThreads", Int::class.javaPrimitiveType).invoke(vadCfg, 1)
            vadCfgCls.getMethod("setProvider", String::class.java).invoke(vadCfg, "cpu")

            val vadCls = Class.forName("com.k2fsa.sherpa.onnx.Vad")
            val vad = vadCls.getDeclaredConstructor(AssetManager::class.java, vadCfgCls)
                .newInstance(null, vadCfg)
            cachedVad = vad
            return vad
        }

        @Synchronized
        private fun ensureOnlineRecognizer(
            context: Context,
            preset: OfflineVoiceModel.ModelPreset,
        ): Any {
            switchPresetIfNeeded(preset.id)
            cachedOnlineRec?.let { return it }
            val root = OfflineVoiceModel.modelsRoot(context)
            val encoderPath = preset.fileForRole(root, "encoder")?.absolutePath ?: error("缺少 encoder")
            val decoderPath = preset.fileForRole(root, "decoder")?.absolutePath ?: error("缺少 decoder")
            val tokensPath = preset.fileForRole(root, "tokens")?.absolutePath ?: error("缺少 tokens.txt")

            val modelCfgCls = Class.forName("com.k2fsa.sherpa.onnx.OnlineModelConfig")
            val modelCfg = modelCfgCls.getDeclaredConstructor().newInstance()

            if (preset.kind == OfflineVoiceModel.KIND_ONLINE_TRANSDUCER) {
                val joinerPath = preset.fileForRole(root, "joiner")?.absolutePath ?: error("缺少 joiner")
                val transCls = Class.forName("com.k2fsa.sherpa.onnx.OnlineTransducerModelConfig")
                val trans = transCls.getDeclaredConstructor().newInstance()
                transCls.getMethod("setEncoder", String::class.java).invoke(trans, encoderPath)
                transCls.getMethod("setDecoder", String::class.java).invoke(trans, decoderPath)
                transCls.getMethod("setJoiner", String::class.java).invoke(trans, joinerPath)
                modelCfgCls.getMethod("setTransducer", transCls).invoke(modelCfg, trans)
            } else {
                val paraCls = Class.forName("com.k2fsa.sherpa.onnx.OnlineParaformerModelConfig")
                val para = paraCls.getDeclaredConstructor().newInstance()
                paraCls.getMethod("setEncoder", String::class.java).invoke(para, encoderPath)
                paraCls.getMethod("setDecoder", String::class.java).invoke(para, decoderPath)
                modelCfgCls.getMethod("setParaformer", paraCls).invoke(modelCfg, para)
            }
            modelCfgCls.getMethod("setTokens", String::class.java).invoke(modelCfg, tokensPath)
            modelCfgCls.getMethod("setNumThreads", Int::class.javaPrimitiveType).invoke(modelCfg, 2)
            modelCfgCls.getMethod("setProvider", String::class.java).invoke(modelCfg, "cpu")

            val ruleCls = Class.forName("com.k2fsa.sherpa.onnx.EndpointRule")
            val ruleCtor = ruleCls.getDeclaredConstructor(
                Boolean::class.javaPrimitiveType,
                Float::class.javaPrimitiveType,
                Float::class.javaPrimitiveType,
            )
            val epCls = Class.forName("com.k2fsa.sherpa.onnx.EndpointConfig")
            val ep = epCls.getDeclaredConstructor().newInstance()
            epCls.getMethod("setRule1", ruleCls).invoke(ep, ruleCtor.newInstance(false, 2.0f, 0.0f))
            epCls.getMethod("setRule2", ruleCls).invoke(ep, ruleCtor.newInstance(true, 0.8f, 0.0f))
            epCls.getMethod("setRule3", ruleCls).invoke(ep, ruleCtor.newInstance(false, 0.0f, 15.0f))

            val recCfgCls = Class.forName("com.k2fsa.sherpa.onnx.OnlineRecognizerConfig")
            val recCfg = recCfgCls.getDeclaredConstructor().newInstance()
            recCfgCls.getMethod("setModelConfig", modelCfgCls).invoke(recCfg, modelCfg)
            recCfgCls.getMethod("setEndpointConfig", epCls).invoke(recCfg, ep)
            recCfgCls.getMethod("setEnableEndpoint", Boolean::class.javaPrimitiveType).invoke(recCfg, true)

            val hotwordsFile = java.io.File(root, "voice-hotwords.txt")
            val useHotwords = preset.kind == OfflineVoiceModel.KIND_ONLINE_TRANSDUCER &&
                VoiceConfig.load(context).habitSynergy &&
                hotwordsFile.isFile &&
                hotwordsFile.length() > 0L
            val appliedHotwords = if (useHotwords) {
                runCatching {
                    // sherpa-onnx C++ EncodeHotwords 要求启用热词时 modelingUnit 必须显式指定（否则 SHERPA_ONNX_EXIT(-1) 杀进程）
                    modelCfgCls.getMethod("setModelingUnit", String::class.java)
                        .invoke(modelCfg, "cjkchar")
                    recCfgCls.getMethod("setDecodingMethod", String::class.java)
                        .invoke(recCfg, "modified_beam_search")
                    recCfgCls.getMethod("setMaxActivePaths", Int::class.javaPrimitiveType)
                        .invoke(recCfg, 4)
                    recCfgCls.getMethod("setHotwordsFile", String::class.java)
                        .invoke(recCfg, hotwordsFile.absolutePath)
                    recCfgCls.getMethod("setHotwordsScore", Float::class.javaPrimitiveType)
                        .invoke(recCfg, 1.5f)
                    true
                }.getOrElse {
                    runCatching {
                        recCfgCls.getMethod("setHotwordsFile", String::class.java).invoke(recCfg, "")
                    }
                    false
                }
            } else {
                false
            }
            if (!appliedHotwords) {
                recCfgCls.getMethod("setDecodingMethod", String::class.java).invoke(recCfg, "greedy_search")
            }

            val recCls = Class.forName("com.k2fsa.sherpa.onnx.OnlineRecognizer")
            val rec = recCls.getDeclaredConstructor(AssetManager::class.java, recCfgCls)
                .newInstance(null, recCfg)
            cachedOnlineRec = rec
            return rec
        }

        @Synchronized
        private fun ensurePunctuation(
            context: Context,
            preset: OfflineVoiceModel.ModelPreset,
        ): Any? {
            cachedPunct?.let { return it }
            val root = OfflineVoiceModel.modelsRoot(context)
            val punctFile = preset.fileForRole(root, "punct") ?: return null
            if (!punctFile.isFile) return null
            return runCatching {
                val pmCls = Class.forName("com.k2fsa.sherpa.onnx.OfflinePunctuationModelConfig")
                val pm = pmCls.getDeclaredConstructor().newInstance()
                pmCls.getMethod("setCtTransformer", String::class.java).invoke(pm, punctFile.absolutePath)
                pmCls.getMethod("setNumThreads", Int::class.javaPrimitiveType).invoke(pm, 1)
                pmCls.getMethod("setProvider", String::class.java).invoke(pm, "cpu")

                val pCfgCls = Class.forName("com.k2fsa.sherpa.onnx.OfflinePunctuationConfig")
                val pCfg = pCfgCls.getDeclaredConstructor(pmCls).newInstance(pm)

                val pCls = Class.forName("com.k2fsa.sherpa.onnx.OfflinePunctuation")
                val p = pCls.getDeclaredConstructor(AssetManager::class.java, pCfgCls)
                    .newInstance(null, pCfg)
                cachedPunct = p
                p
            }.getOrNull()
        }

        private fun applyPunctuation(
            context: Context,
            preset: OfflineVoiceModel.ModelPreset,
            raw: String,
        ): String {
            val trimmed = raw.trim()
            if (trimmed.isEmpty()) return ""
            val punct = ensurePunctuation(context, preset) ?: return trimmed
            return runCatching {
                (punct.javaClass.getMethod("addPunctuation", String::class.java)
                    .invoke(punct, trimmed) as? String)?.trim().takeUnless { it.isNullOrEmpty() }
                    ?: trimmed
            }.getOrDefault(trimmed)
        }

        private fun decodeSenseVoice(
            context: Context,
            preset: OfflineVoiceModel.ModelPreset,
            samples: FloatArray,
        ): String {
            if (samples.isEmpty()) return ""
            val rec = ensureSenseVoiceRecognizer(context, preset)
            val stream = rec.javaClass.getMethod("createStream").invoke(rec)
            try {
                stream.javaClass
                    .getMethod("acceptWaveform", FloatArray::class.java, Int::class.javaPrimitiveType)
                    .invoke(stream, samples, SAMPLE_RATE)
                rec.javaClass.getMethod("decode", stream.javaClass).invoke(rec, stream)
                val result = rec.javaClass.getMethod("getResult", stream.javaClass).invoke(rec, stream)
                return result.javaClass.getMethod("getText").invoke(result) as? String ?: ""
            } finally {
                runCatching { stream.javaClass.getMethod("release").invoke(stream) }
            }
        }
    }
}
