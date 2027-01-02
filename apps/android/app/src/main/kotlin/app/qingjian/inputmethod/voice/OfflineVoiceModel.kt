package app.qingjian.inputmethod.voice

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import kotlin.concurrent.thread

/**
 * 离线语音多模型预设管理器：
 * - 优先拉取 `<repo>/catalog.json` 获取服务端提供的全部模型组合（含改良伪流式、多套真流式 + 共享标点模型）及 SHA-256；
 * - 兼容旧版仅提供 `manifest.json` 的仓库；
 * - 本地统一落盘至 `filesDir/user/downloads/models/`，共享标点文件（`punct/model.int8.onnx`）仅下载一次、互不重复。
 */
object OfflineVoiceModel {
    const val KIND_SENSEVOICE_VAD = "sensevoice_vad"
    const val KIND_ONLINE_TRANSDUCER = "online_transducer"
    const val KIND_ONLINE_PARAFORMER = "online_paraformer"

    data class PresetFile(
        val role: String,
        val remote: String,
        val local: String,
        val size: Long,
        val sha256: String = "",
    )

    data class ModelPreset(
        val id: String,
        val name: String,
        val kind: String,
        val tag: String,
        val description: String,
        val totalBytes: Long,
        val files: List<PresetFile>,
    ) {
        fun fileForRole(root: File, role: String): File? =
            files.firstOrNull { it.role == role }?.let { File(root, it.local) }
    }

    private val PUNCT_FILE = PresetFile(
        role = "punct",
        remote = "punct/model.int8.onnx",
        local = "punct/model.int8.onnx",
        size = 75_519_198L,
    )

    val BUILTIN_PRESETS: List<ModelPreset> = listOf(
        ModelPreset(
            id = "paraformer-bilingual-punct",
            name = "Paraformer 中英双语真流式 + 标点",
            kind = KIND_ONLINE_PARAFORMER,
            tag = "真流式 · 综合准确率最高（推荐）",
            description = "流式 Paraformer 中英双语模型，实测准确率最高，共享 CT-Transformer 标点（仅下载一次）",
            totalBytes = 312_720_000L,
            files = listOf(
                PresetFile("encoder", "paraformer-bilingual/encoder.int8.onnx", "paraformer-bilingual/encoder.int8.onnx", 165_460_000L),
                PresetFile("decoder", "paraformer-bilingual/decoder.int8.onnx", "paraformer-bilingual/decoder.int8.onnx", 71_660_000L),
                PresetFile("tokens", "paraformer-bilingual/tokens.txt", "paraformer-bilingual/tokens.txt", 75_756L),
                PUNCT_FILE,
            ),
        ),
        ModelPreset(
            id = "zipformer-zh-2025-punct",
            name = "Zipformer 中文真流式 (2025) + 标点",
            kind = KIND_ONLINE_TRANSDUCER,
            tag = "真流式 · 支持热词 · 纯中文极快",
            description = "2025 版中文真流式 Zipformer，支持解码期热词偏置，共享 CT-Transformer 标点",
            totalBytes = 242_850_000L,
            files = listOf(
                PresetFile("encoder", "zipformer-zh-2025/encoder.int8.onnx", "zipformer-zh-2025/encoder.int8.onnx", 161_141_793L),
                PresetFile("decoder", "zipformer-zh-2025/decoder.onnx", "zipformer-zh-2025/decoder.onnx", 5_165_083L),
                PresetFile("joiner", "zipformer-zh-2025/joiner.int8.onnx", "zipformer-zh-2025/joiner.int8.onnx", 1_033_416L),
                PresetFile("tokens", "zipformer-zh-2025/tokens.txt", "zipformer-zh-2025/tokens.txt", 20_628L),
                PUNCT_FILE,
            ),
        ),
        ModelPreset(
            id = "zipformer-bilingual-punct",
            name = "Zipformer 中英双语真流式 + 标点",
            kind = KIND_ONLINE_TRANSDUCER,
            tag = "真流式 · 支持热词 · 中英混说",
            description = "中英双语真流式 Zipformer，支持解码期热词偏置，共享 CT-Transformer 标点",
            totalBytes = 273_790_000L,
            files = listOf(
                PresetFile("encoder", "zipformer-bilingual/encoder.int8.onnx", "zipformer-bilingual/encoder.int8.onnx", 181_895_032L),
                PresetFile("decoder", "zipformer-bilingual/decoder.int8.onnx", "zipformer-bilingual/decoder.int8.onnx", 13_091_040L),
                PresetFile("joiner", "zipformer-bilingual/joiner.int8.onnx", "zipformer-bilingual/joiner.int8.onnx", 3_228_404L),
                PresetFile("tokens", "zipformer-bilingual/tokens.txt", "zipformer-bilingual/tokens.txt", 56_317L),
                PUNCT_FILE,
            ),
        ),
        ModelPreset(
            id = "sensevoice-vad",
            name = "SenseVoiceSmall + Silero VAD",
            kind = KIND_SENSEVOICE_VAD,
            tag = "整句精解 · 自带标点",
            description = "说话中滑动预览、结束时对 18 秒内整句完整解码，自带标点与数字规范化",
            totalBytes = 240_193_589L,
            files = listOf(
                PresetFile("model", "model.int8.onnx", "sensevoice/model.int8.onnx", 239_233_841L),
                PresetFile("tokens", "tokens.txt", "sensevoice/tokens.txt", 315_894L),
                PresetFile("vad", "silero_vad.onnx", "sensevoice/silero_vad.onnx", 643_854L),
            ),
        ),
    )

    @Volatile
    var busy = false
        private set

    fun modelsRoot(context: Context): File =
        File(context.filesDir, "user/downloads/models")

    /** 读取已缓存的服务端目录，未刷新过则使用内置 4 套预设。 */
    fun loadCatalog(context: Context): List<ModelPreset> {
        val raw = VoiceConfig.prefs(context).getString(VoiceConfig.KEY_CATALOG_CACHE, null)
        if (!raw.isNullOrBlank()) {
            val parsed = runCatching { parseCatalogJson(raw) }.getOrNull()
            if (!parsed.isNullOrEmpty()) return parsed
        }
        return BUILTIN_PRESETS
    }

    fun findPreset(context: Context, id: String): ModelPreset {
        val all = loadCatalog(context)
        return all.firstOrNull { it.id == id } ?: all.first()
    }

    fun isPresetInstalled(context: Context, preset: ModelPreset): Boolean {
        val root = modelsRoot(context)
        return preset.files.isNotEmpty() && preset.files.all { f ->
            val file = File(root, f.local)
            file.isFile && file.length() > 0L
        }
    }

    /** 返回当前配置选中且已安装的预设；若所选尚未下载则自动回退到任一已安装预设。 */
    fun activeInstalledPreset(context: Context): ModelPreset? {
        val all = loadCatalog(context)
        val wantedId = VoiceConfig.load(context).modelPreset
        val wanted = all.firstOrNull { it.id == wantedId }
        if (wanted != null && isPresetInstalled(context, wanted)) return wanted
        return all.firstOrNull { isPresetInstalled(context, it) }
    }

    fun isInstalled(context: Context): Boolean = activeInstalledPreset(context) != null

    fun presetSizeText(context: Context, preset: ModelPreset): String {
        val root = modelsRoot(context)
        if (isPresetInstalled(context, preset)) {
            val bytes = preset.files.sumOf { File(root, it.local).takeIf(File::isFile)?.length() ?: 0L }
            return "${bytes / (1024 * 1024)} MB"
        }
        var needBytes = 0L
        var reusedPunct = 0L
        for (f in preset.files) {
            val local = File(root, f.local)
            if (local.isFile && local.length() > 0L && (f.size <= 0L || local.length() == f.size)) {
                if (f.role == "punct") reusedPunct += local.length()
            } else {
                needBytes += f.size
            }
        }
        val needMb = (if (needBytes > 0L) needBytes else preset.totalBytes) / (1024 * 1024)
        return if (reusedPunct > 0L) {
            "需下 $needMb MB · 已复用共享标点 ${reusedPunct / (1024 * 1024)} MB"
        } else {
            "$needMb MB"
        }
    }

    /** 删除指定预设文件；共享标点模型若仍被其他已安装预设引用则自动保留。 */
    fun deletePreset(context: Context, preset: ModelPreset) {
        val root = modelsRoot(context)
        val all = loadCatalog(context)
        val stillNeeded = HashSet<String>()
        for (other in all) {
            if (other.id == preset.id) continue
            if (isPresetInstalled(context, other)) {
                other.files.forEach { stillNeeded.add(it.local) }
            }
        }
        for (f in preset.files) {
            if (stillNeeded.contains(f.local)) continue
            File(root, f.local).delete()
        }
    }

    private fun applyToken(conn: HttpURLConnection, token: String) {
        val clean = token.trim()
        if (clean.isNotEmpty()) {
            conn.setRequestProperty("Authorization", "Bearer $clean")
            conn.setRequestProperty("X-Access-Token", clean)
        }
    }

    /** 从服务端拉取 `catalog.json` 并缓存到本地 prefs；兼容旧版 `manifest.json`。 */
    fun refreshCatalog(
        context: Context,
        repoUrl: String,
        token: String,
        onDone: (Boolean, String, List<ModelPreset>) -> Unit,
    ) {
        if (busy) return
        val base = repoUrl.trim().trimEnd('/')
        if (!base.startsWith("http://") && !base.startsWith("https://")) {
            onDone(false, "仓库地址必须以 http:// 或 https:// 开头", loadCatalog(context))
            return
        }
        busy = true
        val app = context.applicationContext
        thread(name = "hspinput-voice-cat", isDaemon = true) {
            try {
                val (presets, rawJson) = fetchCatalogBlocking(base, token)
                if (rawJson != null) {
                    VoiceConfig.set(app, VoiceConfig.KEY_CATALOG_CACHE, rawJson)
                }
                busy = false
                onDone(true, "已从服务端刷新 ${presets.size} 套模型组合", presets)
            } catch (e: Exception) {
                busy = false
                onDone(false, "刷新失败：${e.message}", loadCatalog(app))
            }
        }
    }

    /** 下载并校验指定模型组合（自动跳过已存在且 SHA-256 匹配的共享文件）。 */
    fun downloadPreset(
        context: Context,
        repoUrl: String,
        token: String,
        presetId: String,
        onProgress: (String) -> Unit,
        onDone: (Boolean, String) -> Unit,
    ) {
        if (busy) return
        val base = repoUrl.trim().trimEnd('/')
        if (!base.startsWith("http://") && !base.startsWith("https://")) {
            onDone(false, "仓库地址必须以 http:// 或 https:// 开头")
            return
        }
        busy = true
        val app = context.applicationContext
        val root = modelsRoot(app).apply { mkdirs() }
        thread(name = "hspinput-voice-dl", isDaemon = true) {
            try {
                onProgress("正在获取服务端模型清单…")
                val (presets, rawJson) = fetchCatalogBlocking(base, token)
                if (rawJson != null) {
                    VoiceConfig.set(app, VoiceConfig.KEY_CATALOG_CACHE, rawJson)
                }
                val preset = presets.firstOrNull { it.id == presetId }
                    ?: error("服务端未提供预设：$presetId")
                val totalFiles = preset.files.size
                preset.files.forEachIndexed { idx, f ->
                    val dest = File(root, f.local)
                    dest.parentFile?.mkdirs()
                    val sizeOk = f.size <= 0L || dest.length() == f.size
                    val alreadyValid = dest.isFile && dest.length() > 0L && sizeOk && (
                        f.sha256.isEmpty() || sha256Of(dest).equals(f.sha256, ignoreCase = true)
                    )
                    if (alreadyValid) {
                        val tag = if (f.role == "punct") "已复用本地共享标点" else "已就绪（校验通过）"
                        onProgress("[${idx + 1}/$totalFiles] ${f.remote} $tag")
                        return@forEachIndexed
                    }
                    onProgress("[${idx + 1}/$totalFiles] 正在下载 ${f.remote} …")
                    val tmp = File(dest.parentFile, "${dest.name}.tmp")
                    val url = "$base/${f.remote.trimStart('/')}"
                    downloadFile(url, token, tmp, dest, f.sha256) { pct ->
                        onProgress("[${idx + 1}/$totalFiles] 正在下载 ${f.remote}（$pct%）")
                    }
                }
                busy = false
                onDone(true, "模型组合「${preset.name}」已下载并校验完成")
            } catch (e: Exception) {
                busy = false
                onDone(false, "下载失败：${e.message}")
            }
        }
    }

    private fun fetchCatalogBlocking(base: String, token: String): Pair<List<ModelPreset>, String?> {
        val conn = (URL("$base/catalog.json").openConnection() as HttpURLConnection).apply {
            connectTimeout = 10_000
            readTimeout = 15_000
            instanceFollowRedirects = true
            applyToken(this, token)
        }
        try {
            val code = conn.responseCode
            if (code == 401 || code == 403) error("下载口令错误或未填写（HTTP $code）")
            if (code in 200..299) {
                val raw = conn.inputStream.bufferedReader().use { it.readText() }
                val parsed = parseCatalogJson(raw)
                if (parsed.isNotEmpty()) return parsed to raw
            }
        } finally {
            conn.disconnect()
        }
        // 回退兼容旧版仅提供 manifest.json 的服务端
        val manifest = fetchLegacyManifest(base, token)
        val merged = BUILTIN_PRESETS.map { preset ->
            if (preset.id != "sensevoice-vad") preset else {
                val files = preset.files.map { f ->
                    val entry = manifest[f.remote]
                    if (entry != null) {
                        f.copy(
                            size = entry.first.takeIf { it > 0L } ?: f.size,
                            sha256 = entry.second.ifEmpty { f.sha256 },
                        )
                    } else {
                        f
                    }
                }
                preset.copy(totalBytes = files.sumOf { it.size }, files = files)
            }
        }
        return merged to null
    }

    private fun fetchLegacyManifest(base: String, token: String): Map<String, Pair<Long, String>> {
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
                val keys = filesObj.keys()
                while (keys.hasNext()) {
                    val k = keys.next()
                    val obj = filesObj.optJSONObject(k) ?: continue
                    put(k, obj.optLong("size", 0L) to obj.optString("sha256", "").lowercase())
                }
            }
        } finally {
            conn.disconnect()
        }
    }

    private fun parseCatalogJson(raw: String): List<ModelPreset> {
        val arr: JSONArray = JSONObject(raw).optJSONArray("presets") ?: return emptyList()
        val list = ArrayList<ModelPreset>(arr.length())
        for (i in 0 until arr.length()) {
            val obj = arr.optJSONObject(i) ?: continue
            val id = obj.optString("id", "").trim()
            val kind = obj.optString("kind", "").trim()
            if (id.isEmpty() || kind.isEmpty()) continue
            val filesArr = obj.optJSONArray("files") ?: continue
            val files = ArrayList<PresetFile>(filesArr.length())
            for (j in 0 until filesArr.length()) {
                val fo = filesArr.optJSONObject(j) ?: continue
                files.add(
                    PresetFile(
                        role = fo.optString("role", ""),
                        remote = fo.optString("remote", ""),
                        local = fo.optString("local", ""),
                        size = fo.optLong("size", 0L),
                        sha256 = fo.optString("sha256", "").lowercase(),
                    ),
                )
            }
            if (files.isEmpty()) continue
            list.add(
                ModelPreset(
                    id = id,
                    name = obj.optString("name", id),
                    kind = kind,
                    tag = obj.optString("tag", ""),
                    description = obj.optString("description", ""),
                    totalBytes = obj.optLong("total_bytes", files.sumOf { it.size }),
                    files = files,
                ),
            )
        }
        return list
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
                error("服务端提前中断传输（已收 $done / 预期 $total 字节，请检查服务端权限 chmod -R a+rX）")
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
