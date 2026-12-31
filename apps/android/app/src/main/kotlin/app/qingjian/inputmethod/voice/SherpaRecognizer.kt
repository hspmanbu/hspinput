package app.qingjian.inputmethod.voice

import android.annotation.SuppressLint
import android.content.Context
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Handler
import android.os.Looper
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread
import kotlin.math.sqrt

/**
 * 基于 `sherpa-onnx` 的离线伪流式语音识别器（`SenseVoiceSmall int8` + `Silero VAD`）。
 *
 * - 打开时懒加载模型，空闲 60 秒自动释放原生内存。
 * - 实时采集 16kHz PCM 单声道音频，按 512 采样窗口送入 Silero VAD：
 *   每当 VAD 切出一段完整语段，即立刻在后台用 SenseVoiceSmall 解码并回传 `onPartial` 实时预览；
 *   说话结束时 flush 尾段并合并输出带标点/ITN 的最终文本。
 * - 采用 Kotlin setter 反射桥接 `com.k2fsa.sherpa.onnx`（兼容无 AAR 的 CI 校验，打包 AAR 后自动启用完整原生识别）。
 */
class SherpaRecognizer(private val context: Context) : VoiceRecognizer {
    override val available: Boolean
        get() = OfflineVoiceModel.isInstalled(context) && runtimePresent()

    override val needsMicrophone = true

    private val main = Handler(Looper.getMainLooper())
    private val recording = AtomicBoolean(false)
    private var audioThread: Thread? = null
    private var listener: VoiceRecognizer.Listener? = null
    private val committedSegments = ArrayList<String>()
    private val fallbackPcm = ArrayList<Float>()
    private val vadQueue = ArrayList<Float>()
    private var vadUsed = false

    private val unloadTask = Runnable { unloadModels() }

    @SuppressLint("MissingPermission")
    override fun start(listener: VoiceRecognizer.Listener) {
        if (!available) {
            listener.onError(
                if (!OfflineVoiceModel.isInstalled(context)) {
                    "离线语音模型未下载，请在设置 → 语音识别中下载"
                } else {
                    "当前安装包未内置 sherpa-onnx 运行库"
                },
            )
            return
        }
        main.removeCallbacks(unloadTask)
        this.listener = listener
        recording.set(true)
        synchronized(this) {
            committedSegments.clear()
            fallbackPcm.clear()
            vadQueue.clear()
            vadUsed = false
        }

        audioThread = thread(name = "hspinput-sherpa-rec", isDaemon = true) {
            val vad = runCatching { ensureVad(context) }.getOrNull()
            if (vad != null) {
                runCatching { vad.javaClass.getMethod("reset").invoke(vad) }
                synchronized(this@SherpaRecognizer) { vadUsed = true }
            }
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
                main.post { listener.onError("无法初始化麦克风录音") }
                return@thread
            }
            val chunk = ShortArray(1024)
            try {
                recorder.startRecording()
                while (recording.get()) {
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

                    if (vad != null) {
                        feedVadAndDecodeReady(vad, floats)
                    } else {
                        synchronized(this@SherpaRecognizer) {
                            for (f in floats) fallbackPcm.add(f)
                        }
                    }
                }
            } finally {
                runCatching { recorder.stop() }
                recorder.release()
            }
        }
    }

    private fun feedVadAndDecodeReady(vad: Any, floats: FloatArray) {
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
        for (win in windows) {
            runCatching { accept.invoke(vad, win) }
        }
        drainVadSegments(vad, emitPartial = true)
    }

    private fun drainVadSegments(vad: Any, emitPartial: Boolean) {
        val emptyMethod = vad.javaClass.getMethod("empty")
        val frontMethod = vad.javaClass.getMethod("front")
        val popMethod = vad.javaClass.getMethod("pop")
        while (!(emptyMethod.invoke(vad) as Boolean)) {
            val seg = frontMethod.invoke(vad)
            popMethod.invoke(vad)
            val samples = seg.javaClass.getMethod("getSamples").invoke(seg) as? FloatArray ?: continue
            if (samples.size < SAMPLE_RATE / 10) continue
            val piece = runCatching { decodeOffline(context, samples).trim() }.getOrNull().orEmpty()
            if (piece.isNotEmpty()) {
                val preview = synchronized(this) {
                    committedSegments.add(piece)
                    committedSegments.joinToString("")
                }
                if (emitPartial) {
                    main.post { this.listener?.onPartial(preview) }
                }
            }
        }
    }

    override fun finish() {
        val cb = listener ?: return
        recording.set(false)
        val worker = audioThread
        audioThread = null
        thread(name = "hspinput-sherpa-decode", isDaemon = true) {
            runCatching { worker?.join(1000) }
            val result = runCatching {
                val usedVad = synchronized(this@SherpaRecognizer) { vadUsed }
                if (usedVad) {
                    val vad = ensureVad(context)
                    val tail = synchronized(this@SherpaRecognizer) {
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
                    drainVadSegments(vad, emitPartial = false)
                    val joined = synchronized(this@SherpaRecognizer) {
                        committedSegments.joinToString("").trim()
                    }
                    if (joined.isNotEmpty()) {
                        joined
                    } else {
                        // VAD 未触发分段时，整段兜底解码，避免短句被吞
                        val all = synchronized(this@SherpaRecognizer) {
                            fallbackPcm.toFloatArray().also { fallbackPcm.clear() }
                        }
                        decodeOffline(context, all).trim()
                    }
                } else {
                    val all = synchronized(this@SherpaRecognizer) {
                        fallbackPcm.toFloatArray().also { fallbackPcm.clear() }
                    }
                    decodeOffline(context, all).trim()
                }
            }
            val text = result
                .onFailure { main.post { cb.onError("离线识别失败：${it.message}") } }
                .getOrNull() ?: return@thread
            synchronized(this@SherpaRecognizer) {
                committedSegments.clear()
                fallbackPcm.clear()
                vadQueue.clear()
            }
            main.post {
                listener = null
                cb.onFinal(text)
                main.removeCallbacks(unloadTask)
                main.postDelayed(unloadTask, IDLE_UNLOAD_MS)
            }
        }
    }

    override fun cancel() {
        recording.set(false)
        listener = null
        synchronized(this) {
            committedSegments.clear()
            fallbackPcm.clear()
            vadQueue.clear()
        }
        main.removeCallbacks(unloadTask)
        main.postDelayed(unloadTask, IDLE_UNLOAD_MS)
    }

    companion object {
        private const val SAMPLE_RATE = 16_000
        private const val VAD_WINDOW = 512
        private const val IDLE_UNLOAD_MS = 60_000L

        @Volatile
        private var cachedRecognizer: Any? = null

        @Volatile
        private var cachedVad: Any? = null

        private fun runtimePresent(): Boolean =
            runCatching { Class.forName("com.k2fsa.sherpa.onnx.OfflineRecognizer") }.isSuccess

        @Synchronized
        private fun unloadModels() {
            cachedRecognizer?.let { rec ->
                runCatching { rec.javaClass.getMethod("release").invoke(rec) }
            }
            cachedRecognizer = null
            cachedVad?.let { vad ->
                runCatching { vad.javaClass.getMethod("release").invoke(vad) }
            }
            cachedVad = null
        }

        /** 通过 Kotlin setter 反射创建 `OfflineRecognizer`（SenseVoiceSmall int8 + ITN）。 */
        @Synchronized
        private fun ensureRecognizer(context: Context): Any {
            cachedRecognizer?.let { return it }
            val dir = OfflineVoiceModel.modelDir(context)
            val modelPath = File(dir, OfflineVoiceModel.MODEL_FILE).absolutePath
            val tokensPath = File(dir, OfflineVoiceModel.TOKENS_FILE).absolutePath

            val senseCfgCls = Class.forName("com.k2fsa.sherpa.onnx.OfflineSenseVoiceModelConfig")
            val senseCfg = senseCfgCls.getDeclaredConstructor().newInstance()
            senseCfgCls.getMethod("setModel", String::class.java).invoke(senseCfg, modelPath)
            senseCfgCls.getMethod("setLanguage", String::class.java).invoke(senseCfg, "auto")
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
            val rec = recCls.getDeclaredConstructor(
                android.content.res.AssetManager::class.java,
                recCfgCls,
            ).newInstance(null, recCfg)
            cachedRecognizer = rec
            return rec
        }

        /** 通过 Kotlin setter 反射创建 `Vad`（Silero VAD）。 */
        @Synchronized
        private fun ensureVad(context: Context): Any {
            cachedVad?.let { return it }
            val dir = OfflineVoiceModel.modelDir(context)
            val vadPath = File(dir, OfflineVoiceModel.VAD_FILE).absolutePath

            val sileroCls = Class.forName("com.k2fsa.sherpa.onnx.SileroVadModelConfig")
            val sileroCfg = sileroCls.getDeclaredConstructor().newInstance()
            sileroCls.getMethod("setModel", String::class.java).invoke(sileroCfg, vadPath)
            sileroCls.getMethod("setThreshold", Float::class.javaPrimitiveType).invoke(sileroCfg, 0.5f)
            sileroCls
                .getMethod("setMinSilenceDuration", Float::class.javaPrimitiveType)
                .invoke(sileroCfg, 0.35f)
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
            val vad = vadCls.getDeclaredConstructor(
                android.content.res.AssetManager::class.java,
                vadCfgCls,
            ).newInstance(null, vadCfg)
            cachedVad = vad
            return vad
        }

        private fun decodeOffline(context: Context, samples: FloatArray): String {
            if (samples.isEmpty()) return ""
            val rec = ensureRecognizer(context)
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
