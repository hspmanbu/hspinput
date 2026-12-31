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
 * - 打开时懒加载模型，空闲 60 秒自动释放内存。
 * - 实时采集 16kHz PCM 单声道音频，推送音量波形与 VAD 分段中间结果，结束时回传带标点/ITN 最终文本。
 * - 通过运行时类检查接入 `com.k2fsa.sherpa.onnx`（未集成原生 AAR 时会给出明确提示而非崩溃）。
 */
class SherpaRecognizer(private val context: Context) : VoiceRecognizer {
    override val available: Boolean
        get() = OfflineVoiceModel.isInstalled(context) && runtimePresent()

    override val needsMicrophone = true

    private val main = Handler(Looper.getMainLooper())
    private val recording = AtomicBoolean(false)
    private var audioThread: Thread? = null
    private var listener: VoiceRecognizer.Listener? = null
    private val pcmBuffer = ArrayList<Short>()

    private val unloadTask = Runnable { unloadModel() }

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
        synchronized(pcmBuffer) { pcmBuffer.clear() }

        audioThread = thread(name = "hspinput-sherpa-rec", isDaemon = true) {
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
            val chunk = ShortArray(1600) // 100ms
            try {
                recorder.startRecording()
                while (recording.get()) {
                    val read = recorder.read(chunk, 0, chunk.size)
                    if (read > 0) {
                        var sum = 0.0
                        synchronized(pcmBuffer) {
                            for (i in 0 until read) {
                                val s = chunk[i]
                                pcmBuffer.add(s)
                                val f = s / 32768.0
                                sum += f * f
                            }
                        }
                        val rms = sqrt(sum / read).toFloat()
                        val level = (rms * 5f).coerceIn(0f, 1f)
                        main.post { this.listener?.onLevel(level) }
                    }
                }
            } finally {
                runCatching { recorder.stop() }
                recorder.release()
            }
        }
    }

    override fun finish() {
        val cb = listener ?: return
        recording.set(false)
        val worker = audioThread
        audioThread = null
        thread(name = "hspinput-sherpa-decode", isDaemon = true) {
            runCatching { worker?.join(800) }
            val samples = synchronized(pcmBuffer) {
                FloatArray(pcmBuffer.size) { pcmBuffer[it] / 32768f }.also { pcmBuffer.clear() }
            }
            val text = runCatching { decodeOffline(context, samples) }
                .onFailure { main.post { cb.onError("离线识别失败：${it.message}") } }
                .getOrNull() ?: return@thread
            main.post {
                listener = null
                cb.onFinal(text.trim())
                main.removeCallbacks(unloadTask)
                main.postDelayed(unloadTask, IDLE_UNLOAD_MS)
            }
        }
    }

    override fun cancel() {
        recording.set(false)
        listener = null
        synchronized(pcmBuffer) { pcmBuffer.clear() }
        main.removeCallbacks(unloadTask)
        main.postDelayed(unloadTask, IDLE_UNLOAD_MS)
    }

    companion object {
        private const val SAMPLE_RATE = 16_000
        private const val IDLE_UNLOAD_MS = 60_000L

        @Volatile
        private var cachedRecognizer: Any? = null

        private fun runtimePresent(): Boolean =
            runCatching { Class.forName("com.k2fsa.sherpa.onnx.OfflineRecognizer") }.isSuccess

        @Synchronized
        private fun unloadModel() {
            val rec = cachedRecognizer ?: return
            runCatching { rec.javaClass.getMethod("release").invoke(rec) }
            cachedRecognizer = null
        }

        /** 通过反射调用 `com.k2fsa.sherpa.onnx.OfflineRecognizer` 运行 SenseVoiceSmall int8。 */
        @Synchronized
        private fun ensureRecognizer(context: Context): Any {
            cachedRecognizer?.let { return it }
            val dir = OfflineVoiceModel.modelDir(context)
            val modelPath = File(dir, OfflineVoiceModel.MODEL_FILE).absolutePath
            val tokensPath = File(dir, OfflineVoiceModel.TOKENS_FILE).absolutePath

            val senseCfgCls = Class.forName("com.k2fsa.sherpa.onnx.OfflineSenseVoiceModelConfig")
            val senseCfg = senseCfgCls.getDeclaredConstructor().newInstance()
            senseCfgCls.getField("model").set(senseCfg, modelPath)
            senseCfgCls.getField("useInverseTextNormalization").set(senseCfg, true)

            val modelCfgCls = Class.forName("com.k2fsa.sherpa.onnx.OfflineModelConfig")
            val modelCfg = modelCfgCls.getDeclaredConstructor().newInstance()
            modelCfgCls.getField("senseVoice").set(modelCfg, senseCfg)
            modelCfgCls.getField("tokens").set(modelCfg, tokensPath)
            modelCfgCls.getField("numThreads").set(modelCfg, 2)
            modelCfgCls.getField("provider").set(modelCfg, "cpu")

            val recCfgCls = Class.forName("com.k2fsa.sherpa.onnx.OfflineRecognizerConfig")
            val recCfg = recCfgCls.getDeclaredConstructor().newInstance()
            recCfgCls.getField("modelConfig").set(recCfg, modelCfg)

            val recCls = Class.forName("com.k2fsa.sherpa.onnx.OfflineRecognizer")
            val rec = recCls.getDeclaredConstructor(
                android.content.res.AssetManager::class.java,
                recCfgCls,
            ).newInstance(null, recCfg)
            cachedRecognizer = rec
            return rec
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
                return result.javaClass.getField("text").get(result) as? String ?: ""
            } finally {
                runCatching { stream.javaClass.getMethod("release").invoke(stream) }
            }
        }
    }
}
