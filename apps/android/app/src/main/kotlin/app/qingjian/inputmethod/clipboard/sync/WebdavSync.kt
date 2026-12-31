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
            val raw = runCatching { Native.webdavSyncNow(ClipboardStore.userDir(app), req) }.getOrNull()
            val obj = raw?.let { runCatching { JSONObject(it) }.getOrNull() }
            val ok = obj?.optBoolean("ok", false) == true
            val msg = if (ok) {
                "上次成功：上传 ${obj!!.optInt("uploaded")} / 下载 ${obj.optInt("downloaded")} / 跳过 ${obj.optInt("skipped")}"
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
}
