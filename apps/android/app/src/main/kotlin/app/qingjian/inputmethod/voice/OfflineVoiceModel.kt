package app.qingjian.inputmethod.voice

import android.content.Context
import java.io.File
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import kotlin.concurrent.thread

/**
 * 离线语音模型管理器（`SenseVoiceSmall int8` + `Silero VAD`）。
 * 支持用户自定义仓库地址（含 HTTP 镜像站），按需下载至 `filesDir/user/downloads/models/sensevoice/`。
 */
object OfflineVoiceModel {
    const val MODEL_FILE = "model.int8.onnx"
    const val TOKENS_FILE = "tokens.txt"
    const val VAD_FILE = "silero_vad.onnx"

    @Volatile
    var downloading = false
        private set

    fun modelDir(context: Context): File =
        File(context.filesDir, "user/downloads/models/sensevoice")

    fun isInstalled(context: Context): Boolean {
        val dir = modelDir(context)
        return File(dir, MODEL_FILE).isFile &&
            File(dir, TOKENS_FILE).isFile &&
            File(dir, VAD_FILE).isFile
    }

    fun installedSizeText(context: Context): String {
        val dir = modelDir(context)
        if (!dir.exists()) return "0 MB"
        val total = listOf(MODEL_FILE, TOKENS_FILE, VAD_FILE)
            .map { File(dir, it) }
            .filter { it.isFile }
            .sumOf { it.length() }
        return "${total / (1024 * 1024)} MB"
    }

    fun delete(context: Context) {
        modelDir(context).deleteRecursively()
    }

    /**
     * 从用户配置的仓库根地址下载模型文件（按 `<repo>/model.int8.onnx`、`tokens.txt`、`silero_vad.onnx` 布局）。
     */
    fun download(
        context: Context,
        repoUrl: String,
        onProgress: (String) -> Unit,
        onDone: (Boolean, String) -> Unit,
    ) {
        if (downloading) return
        val base = repoUrl.trim().trimEnd('/')
        if (!base.startsWith("http://") && !base.startsWith("https://")) {
            onDone(false, "模型仓库地址必须以 http:// 或 https:// 开头")
            return
        }
        downloading = true
        val dir = modelDir(context).apply { mkdirs() }
        thread(name = "hspinput-voice-dl", isDaemon = true) {
            try {
                for (name in listOf(MODEL_FILE, TOKENS_FILE, VAD_FILE)) {
                    onProgress("正在下载 $name …")
                    downloadFile("$base/$name", File(dir, "$name.tmp"), File(dir, name)) { pct ->
                        onProgress("正在下载 $name（$pct%）")
                    }
                }
                downloading = false
                onDone(true, "离线语音模型已下载完成")
            } catch (e: Exception) {
                downloading = false
                onDone(false, "下载失败：${e.message}")
            }
        }
    }

    private fun downloadFile(url: String, tmp: File, dest: File, onPercent: (Int) -> Unit) {
        val conn = (URL(url).openConnection() as HttpURLConnection).apply {
            connectTimeout = 15_000
            readTimeout = 30_000
            instanceFollowRedirects = true
        }
        try {
            val code = conn.responseCode
            if (code !in 200..299) error("HTTP $code")
            val total = conn.contentLengthLong
            var done = 0L
            var lastPct = -1
            conn.inputStream.use { input ->
                FileOutputStream(tmp).use { output ->
                    val buf = ByteArray(64 * 1024)
                    while (true) {
                        val n = input.read(buf)
                        if (n <= 0) break
                        output.write(buf, 0, n)
                        done += n
                        if (total > 0) {
                            val pct = ((done * 100L) / total).toInt().coerceIn(0, 100)
                            if (pct != lastPct) {
                                lastPct = pct
                                onPercent(pct)
                            }
                        }
                    }
                }
            }
            if (!tmp.renameTo(dest)) {
                tmp.copyTo(dest, overwrite = true)
                tmp.delete()
            }
        } catch (e: Exception) {
            tmp.delete()
            throw e
        } finally {
            conn.disconnect()
        }
    }
}
