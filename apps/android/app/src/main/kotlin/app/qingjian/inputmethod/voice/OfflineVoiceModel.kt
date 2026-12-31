package app.qingjian.inputmethod.voice

import android.content.Context
import org.json.JSONObject
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import kotlin.concurrent.thread

/**
 * 离线语音模型管理器（`SenseVoiceSmall int8` + `Silero VAD`）。
 *
 * - 支持用户自定义自建仓库地址（含 HTTP 镜像站），按需下载至 `filesDir/user/downloads/models/sensevoice/`。
 * - 优先拉取 `<repo>/manifest.json` 获取服务端文件列表、大小与 SHA-256 校验值；若服务端未提供 manifest，
 *   则回退至扁平 3 文件直连下载（`model.int8.onnx`、`tokens.txt`、`silero_vad.onnx`）。
 */
object OfflineVoiceModel {
    const val MODEL_FILE = "model.int8.onnx"
    const val TOKENS_FILE = "tokens.txt"
    const val VAD_FILE = "silero_vad.onnx"

    private val REQUIRED_FILES = listOf(MODEL_FILE, TOKENS_FILE, VAD_FILE)

    data class ManifestFile(val name: String, val size: Long, val sha256: String)

    @Volatile
    var downloading = false
        private set

    fun modelDir(context: Context): File =
        File(context.filesDir, "user/downloads/models/sensevoice")

    fun isInstalled(context: Context): Boolean {
        val dir = modelDir(context)
        return REQUIRED_FILES.all { File(dir, it).isFile }
    }

    fun installedSizeText(context: Context): String {
        val dir = modelDir(context)
        if (!dir.exists()) return "0 MB"
        val total = REQUIRED_FILES
            .map { File(dir, it) }
            .filter { it.isFile }
            .sumOf { it.length() }
        return "${total / (1024 * 1024)} MB"
    }

    fun delete(context: Context) {
        modelDir(context).deleteRecursively()
    }

    private fun applyToken(conn: HttpURLConnection, token: String) {
        val clean = token.trim()
        if (clean.isNotEmpty()) {
            conn.setRequestProperty("Authorization", "Bearer $clean")
            conn.setRequestProperty("X-Access-Token", clean)
        }
    }

    /** 尝试读取自建服务端 `<repo>/manifest.json`，不存在时返回空表；鉴权失败直接抛错。 */
    private fun fetchManifest(base: String, token: String): Map<String, ManifestFile> {
        val conn = runCatching {
            (URL("$base/manifest.json").openConnection() as HttpURLConnection).apply {
                connectTimeout = 8_000
                readTimeout = 10_000
                instanceFollowRedirects = true
                applyToken(this, token)
            }
        }.getOrNull() ?: return emptyMap()
        return try {
            val code = conn.responseCode
            if (code == 401 || code == 403) error("下载口令错误或未填写（HTTP $code）")
            if (code !in 200..299) return emptyMap()
            val raw = conn.inputStream.bufferedReader().use { it.readText() }
            val filesObj = JSONObject(raw).optJSONObject("files") ?: return emptyMap()
            buildMap {
                for (name in REQUIRED_FILES) {
                    val entry = filesObj.optJSONObject(name) ?: continue
                    put(
                        name,
                        ManifestFile(
                            name = name,
                            size = entry.optLong("size", 0L),
                            sha256 = entry.optString("sha256", "").lowercase(),
                        ),
                    )
                }
            }
        } finally {
            conn.disconnect()
        }
    }

    /**
     * 从用户配置的仓库根地址下载模型文件（支持可选 Bearer Token 鉴权与 `manifest.json` SHA-256 校验）。
     */
    fun download(
        context: Context,
        repoUrl: String,
        token: String = "",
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
                onProgress("正在获取模型清单…")
                val manifest = fetchManifest(base, token)
                for (name in REQUIRED_FILES) {
                    val meta = manifest[name]
                    val dest = File(dir, name)
                    if (meta != null && meta.sha256.isNotEmpty() && dest.isFile &&
                        (meta.size <= 0L || dest.length() == meta.size) &&
                        sha256Of(dest) == meta.sha256
                    ) {
                        onProgress("$name 已是最新（校验通过）")
                        continue
                    }
                    onProgress("正在下载 $name …")
                    val tmp = File(dir, "$name.tmp")
                    downloadFile("$base/$name", token, tmp, dest, meta?.sha256.orEmpty()) { pct ->
                        onProgress("正在下载 $name（$pct%）")
                    }
                }
                downloading = false
                onDone(true, "离线语音模型已下载并校验完成")
            } catch (e: Exception) {
                downloading = false
                onDone(false, "下载失败：${e.message}")
            }
        }
    }

    private fun downloadFile(
        url: String,
        token: String,
        tmp: File,
        dest: File,
        expectedSha256: String,
        onPercent: (Int) -> Unit,
    ) {
        val conn = (URL(url).openConnection() as HttpURLConnection).apply {
            connectTimeout = 15_000
            readTimeout = 30_000
            instanceFollowRedirects = true
            applyToken(this, token)
        }
        try {
            val code = conn.responseCode
            if (code == 401 || code == 403) error("下载口令错误或未填写（HTTP $code）")
            if (code !in 200..299) error("HTTP $code")
            val total = conn.contentLengthLong
            var done = 0L
            var lastPct = -1
            val digest = MessageDigest.getInstance("SHA-256")
            conn.inputStream.use { input ->
                FileOutputStream(tmp).use { output ->
                    val buf = ByteArray(64 * 1024)
                    while (true) {
                        val n = input.read(buf)
                        if (n <= 0) break
                        output.write(buf, 0, n)
                        digest.update(buf, 0, n)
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
            if (total > 0 && done != total) {
                error("服务端提前中断传输（已收 $done / 预期 $total 字节，请检查服务端文件读权限 chmod -R a+rX）")
            }
            if (expectedSha256.isNotEmpty()) {
                val actual = digest.digest().joinToString("") { "%02x".format(it) }
                if (!actual.equals(expectedSha256, ignoreCase = true)) {
                    error("SHA-256 校验失败（文件可能损坏）")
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

    private fun sha256Of(file: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        val buf = ByteArray(128 * 1024)
        FileInputStream(file).use { input ->
            while (true) {
                val n = input.read(buf)
                if (n <= 0) break
                digest.update(buf, 0, n)
            }
        }
        return digest.digest().joinToString("") { "%02x".format(it) }
    }
}
