package app.qingjian.inputmethod.clipboard.sync

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.Settings as AndroidSettings
import app.qingjian.inputmethod.cloud.SecretStore
import app.qingjian.inputmethod.core.Native
import app.qingjian.inputmethod.core.store.ClipboardStore
import app.qingjian.inputmethod.settings.Settings
import kotlin.concurrent.thread
import org.json.JSONObject

/**
 * 加密 WebDAV 同步调度器（安卓端）：
 * - 手动点击「立即同步」；
 * - **每次开机后首次唤出键盘自动同步一次**（基于 `BOOT_COUNT` / 启动时间戳，不在每次弹出键盘时重复同步）；
 * - 其余时间按用户选择的定时间隔（30min / 1h / 2h / 4h / 6h / 12h / 24h）触发。
 */
object WebdavSync {
    const val KEY_ENABLED = "webdav_enabled"
    const val KEY_URL = "webdav_url"
    const val KEY_USER = "webdav_user"
    const val KEY_FOLDER = "webdav_folder"
    const val KEY_INTERVAL_MIN = "webdav_interval_min"
    const val KEY_SYNC_CONFIG = "webdav_sync_config"
    const val KEY_SYNC_HABITS = "webdav_sync_habits"
    const val KEY_SYNC_PHRASES = "webdav_sync_phrases"
    const val KEY_SYNC_DICTS = "webdav_sync_dicts"
    const val KEY_SYNC_API_KEYS = "webdav_sync_api_keys"

    private const val KEY_PASS_CIPHER = "webdav_password_cipher"
    private const val KEY_SYNC_PASS_CIPHER = "webdav_sync_password_cipher"
    private const val KEY_LAST_BOOT_ID = "webdav_last_boot_id"
    private const val KEY_LAST_SYNC_AT = "webdav_last_sync_at"
    private const val KEY_LAST_STATUS = "webdav_last_status"
    private const val KEY_LAST_ERROR = "webdav_last_error"

    val INTERVAL_OPTIONS = listOf(0, 30, 60, 120, 240, 360, 720, 1440)

    private val main = Handler(Looper.getMainLooper())

    @Volatile
    var running = false
        private set

    fun prefs(context: Context) = Settings.preferences(context)

    fun secretPrefs(context: Context) = SecretStore.prefs(context)

    fun enabled(context: Context) = prefs(context).getBoolean(KEY_ENABLED, false)
    fun url(context: Context) = prefs(context).getString(KEY_URL, "").orEmpty()
    fun username(context: Context) = prefs(context).getString(KEY_USER, "").orEmpty()
    fun folder(context: Context) = prefs(context).getString(KEY_FOLDER, "hspinput").orEmpty().ifBlank { "hspinput" }
    fun intervalMinutes(context: Context) = prefs(context).getInt(KEY_INTERVAL_MIN, 60)
    fun syncConfig(context: Context) = prefs(context).getBoolean(KEY_SYNC_CONFIG, true)
    fun syncHabits(context: Context) = prefs(context).getBoolean(KEY_SYNC_HABITS, true)
    fun syncPhrases(context: Context) = prefs(context).getBoolean(KEY_SYNC_PHRASES, true)
    fun syncDicts(context: Context) = prefs(context).getBoolean(KEY_SYNC_DICTS, true)
    fun syncApiKeys(context: Context) = prefs(context).getBoolean(KEY_SYNC_API_KEYS, false)
    fun lastStatus(context: Context) = prefs(context).getString(KEY_LAST_STATUS, "").orEmpty()
    fun lastError(context: Context) = prefs(context).getString(KEY_LAST_ERROR, "").orEmpty()

    fun password(context: Context): String =
        secretPrefs(context).getString(KEY_PASS_CIPHER, null)?.let(SecretStore::open).orEmpty()

    fun savePassword(context: Context, value: String) {
        secretPrefs(context).edit().putString(KEY_PASS_CIPHER, SecretStore.seal(value)).apply()
    }

    fun syncPassword(context: Context): String =
        secretPrefs(context).getString(KEY_SYNC_PASS_CIPHER, null)?.let(SecretStore::open).orEmpty()

    fun saveSyncPassword(context: Context, value: String) {
        secretPrefs(context).edit().putString(KEY_SYNC_PASS_CIPHER, SecretStore.seal(value)).apply()
    }

    /** 计算本次开机标识：优先系统 BOOT_COUNT，退回近似开机时刻（分钟级）。 */
    private fun currentBootId(context: Context): String {
        val count = runCatching {
            AndroidSettings.Global.getInt(context.contentResolver, AndroidSettings.Global.BOOT_COUNT)
        }.getOrNull()
        if (count != null) return "boot:$count"
        val approx = (System.currentTimeMillis() - SystemClock.elapsedRealtime()) / 60_000L
        return "epoch:$approx"
    }

    /** 唤出键盘时调用：仅在开机首次或距上次同步已超过定时间隔时触发。 */
    fun maybeAutoSync(context: Context) {
        if (!enabled(context) || running) return
        val bootId = currentBootId(context)
        val p = prefs(context)
        val firstAfterBoot = p.getString(KEY_LAST_BOOT_ID, null) != bootId
        val intervalMin = intervalMinutes(context)
        val lastAt = p.getLong(KEY_LAST_SYNC_AT, 0L)
        val dueByTimer = intervalMin > 0 && System.currentTimeMillis() - lastAt >= intervalMin * 60_000L
        if (!firstAfterBoot && !dueByTimer) return
        p.edit().putString(KEY_LAST_BOOT_ID, bootId).apply()
        syncNow(context) { _, _ -> }
    }

    fun isNonLanHttp(rawUrl: String): Boolean {
        val lower = rawUrl.trim().lowercase()
        if (!lower.startsWith("http://")) return false
        val host = lower.removePrefix("http://").substringBefore('/').substringAfterLast('@').substringBefore(':')
        return !(host == "localhost" || host == "127.0.0.1" || host.endsWith(".local") ||
            host.startsWith("192.168.") || host.startsWith("10.") || host.startsWith("172.16.") ||
            host.startsWith("172.17.") || host.startsWith("172.18.") || host.startsWith("172.19."))
    }

    fun syncNow(context: Context, onDone: (Boolean, String) -> Unit) {
        if (running) {
            onDone(false, "正在同步中…")
            return
        }
        val app = context.applicationContext
        val rawUrl = url(app)
        val syncPass = syncPassword(app)
        if (rawUrl.isBlank()) {
            onDone(false, "请先填写 WebDAV 地址")
            return
        }
        if (syncPass.isBlank()) {
            onDone(false, "请先设置独立同步密码")
            return
        }
        running = true
        val req = JSONObject().apply {
            put("url", rawUrl)
            put("username", username(app))
            put("password", password(app))
            put("sync_password", syncPass)
            put("folder", folder(app))
            put("sync_config", syncConfig(app))
            put("sync_habits", syncHabits(app))
            put("sync_phrases", syncPhrases(app))
            put("sync_dicts", syncDicts(app))
            put("sync_api_keys", syncApiKeys(app))
        }.toString()

        thread(name = "hspinput-webdav-sync", isDaemon = true) {
            val userDirPath = ClipboardStore.userDir(app)
            if (syncConfig(app)) {
                runCatching { exportSharedConfig(app, java.io.File(userDirPath, "config-shared.toml")) }
            }
            val raw = runCatching { Native.webdavSyncNow(userDirPath, req) }.getOrNull()
            val obj = raw?.let { runCatching { JSONObject(it) }.getOrNull() }
            val ok = obj?.optBoolean("ok", false) == true
            if (ok && obj!!.optInt("downloaded") > 0 && syncConfig(app)) {
                runCatching { importSharedConfig(app, java.io.File(userDirPath, "config-shared.toml")) }
            }
            val msg = if (ok) {
                val up = obj!!.optInt("uploaded")
                val dn = obj.optInt("downloaded")
                if (up == 0 && dn == 0) "已是最新" else "已同步 · 上传 $up / 下载 $dn"
            } else {
                obj?.optString("error")?.ifBlank { "同步失败" } ?: "同步失败"
            }
            prefs(app).edit()
                .putLong(KEY_LAST_SYNC_AT, System.currentTimeMillis())
                .putString(KEY_LAST_STATUS, if (ok) msg else "")
                .putString(KEY_LAST_ERROR, if (ok) "" else msg)
                .apply()
            running = false
            main.post { onDone(ok, msg) }
        }
    }

    /** 将安卓跨端通用子集写入 `config-shared.toml`（保留文件中其它平台字段不覆盖）。 */
    private fun exportSharedConfig(context: Context, file: java.io.File) {
        val settings = app.qingjian.inputmethod.settings.Settings.load(context)
        val voice = app.qingjian.inputmethod.voice.VoiceConfig.load(context)
        val lines = if (file.isFile) file.readLines().toMutableList() else mutableListOf()
        upsertTomlKey(lines, "general", "shuangpin", "\"${settings.shuangpinScheme}\"")
        upsertTomlKey(lines, "voice", "model_repo", "\"${voice.modelRepoUrl}\"")
        upsertTomlKey(lines, "voice", "habit_synergy", voice.habitSynergy.toString())
        upsertTomlKey(lines, "voice", "post_correction_bar", voice.postCorrectionBar.toString())
        upsertTomlKey(lines, "webdav", "interval_minutes", intervalMinutes(context).toString())
        file.parentFile?.mkdirs()
        file.writeText(lines.joinToString("\n") + "\n")
    }

    /** 从远端同步回来的 `config-shared.toml` 回填跨端通用子集（不认识的字段直接忽略）。 */
    private fun importSharedConfig(context: Context, file: java.io.File) {
        if (!file.isFile) return
        var section = ""
        val prefsEditor = app.qingjian.inputmethod.settings.Settings.preferences(context).edit()
        for (raw in file.readLines()) {
            val line = raw.substringBefore('#').trim()
            if (line.isEmpty()) continue
            if (line.startsWith("[") && line.endsWith("]")) {
                section = line.substring(1, line.length - 1).trim()
                continue
            }
            val eq = line.indexOf('=')
            if (eq <= 0) continue
            val key = line.substring(0, eq).trim()
            val value = line.substring(eq + 1).trim().trim('"')
            when ("$section.$key") {
                "general.shuangpin" -> if (value.isNotEmpty()) {
                    prefsEditor.putString(Settings.KEY_SHUANGPIN, value)
                }
                "voice.model_repo" -> if (value.startsWith("http://") || value.startsWith("https://")) {
                    app.qingjian.inputmethod.voice.VoiceConfig.set(
                        context,
                        app.qingjian.inputmethod.voice.VoiceConfig.KEY_MODEL_REPO,
                        value,
                    )
                }
                "voice.habit_synergy" -> value.toBooleanStrictOrNull()?.let { on ->
                    app.qingjian.inputmethod.voice.VoiceConfig.setBool(
                        context,
                        app.qingjian.inputmethod.voice.VoiceConfig.KEY_HABIT_SYNERGY,
                        on,
                    )
                }
                "voice.post_correction_bar" -> value.toBooleanStrictOrNull()?.let { on ->
                    app.qingjian.inputmethod.voice.VoiceConfig.setBool(
                        context,
                        app.qingjian.inputmethod.voice.VoiceConfig.KEY_POST_CORRECTION_BAR,
                        on,
                    )
                }
                "webdav.interval_minutes" -> value.toIntOrNull()?.let { mins ->
                    if (mins in INTERVAL_OPTIONS) prefsEditor.putInt(KEY_INTERVAL_MIN, mins)
                }
            }
        }
        prefsEditor.apply()
    }

    private fun upsertTomlKey(lines: MutableList<String>, section: String, key: String, rawValue: String) {
        val header = "[$section]"
        val secIdx = lines.indexOfFirst { it.trim() == header }
        if (secIdx < 0) {
            if (lines.isNotEmpty() && lines.last().isNotBlank()) lines.add("")
            lines.add(header)
            lines.add("$key = $rawValue")
            return
        }
        var end = lines.size
        for (i in secIdx + 1 until lines.size) {
            val t = lines[i].trim()
            if (t.startsWith("[") && t.endsWith("]")) {
                end = i
                break
            }
            if (t.startsWith("$key ") || t.startsWith("$key=")) {
                lines[i] = "$key = $rawValue"
                return
            }
        }
        lines.add(end, "$key = $rawValue")
    }
}
