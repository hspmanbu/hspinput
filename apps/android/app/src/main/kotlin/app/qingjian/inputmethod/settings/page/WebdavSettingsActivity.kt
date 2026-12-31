package app.qingjian.inputmethod.settings.page

import android.view.View
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.clipboard.sync.WebdavSync
import app.qingjian.inputmethod.settings.widget.Notice

/** 加密 WebDAV 同步设置页：支持 HTTP、独立同步密码端到端加密、多档定时与 API 密钥独立开关。 */
class WebdavSettingsActivity : PageActivity() {
    override val title = R.string.page_webdav_sync

    override fun content(): List<View> {
        val on = WebdavSync.enabled(this)
        val url = WebdavSync.url(this)
        val intervalLabels = WebdavSync.INTERVAL_OPTIONS.map { m ->
            when (m) {
                0 -> "关闭"
                30 -> "30m"
                60 -> "1h"
                120 -> "2h"
                240 -> "4h"
                360 -> "6h"
                720 -> "12h"
                1440 -> "24h"
                else -> "${m}m"
            }
        }
        val currentIdx = WebdavSync.INTERVAL_OPTIONS.indexOf(WebdavSync.intervalMinutes(this)).coerceAtLeast(0)
        val statusText = when {
            WebdavSync.running -> "正在加密同步…"
            WebdavSync.lastError(this).isNotEmpty() -> "上次失败：${WebdavSync.lastError(this)}"
            WebdavSync.lastStatus(this).isNotEmpty() -> WebdavSync.lastStatus(this)
            else -> "尚未同步（开机首次唤出键盘自动同步一次）"
        }
        val rows = mutableListOf<View>()
        rows += ui.intro(R.string.webdav_intro)
        if (WebdavSync.isNonLanHttp(url)) {
            rows += ui.label("⚠ 当前为非局域网明文 HTTP 传输，请务必设置强独立同步密码")
        }
        rows += ui.group(
            "WebDAV 加密同步",
            listOf(
                ui.toggle("启用 WebDAV 同步", "独立密码加密配置、短语、习惯与词库", on, trailing = null) {
                    prefs.edit().putBoolean(WebdavSync.KEY_ENABLED, it).apply()
                    rebuild()
                },
                ui.input(R.string.webdav_url, url.ifBlank { "https://dav.example.com/dav" }, url, false) {
                    prefs.edit().putString(WebdavSync.KEY_URL, it.trim()).apply()
                    rebuild()
                },
                ui.input(R.string.webdav_folder, WebdavSync.folder(this), WebdavSync.folder(this), false) {
                    prefs.edit().putString(WebdavSync.KEY_FOLDER, it.trim().ifBlank { "hspinput" }).apply()
                },
                ui.input(R.string.webdav_user, WebdavSync.username(this), WebdavSync.username(this), false) {
                    prefs.edit().putString(WebdavSync.KEY_USER, it.trim()).apply()
                },
                ui.input(R.string.webdav_password, if (WebdavSync.password(this).isNotEmpty()) "已设置" else "未设置", "", true) {
                    if (it.isNotEmpty()) WebdavSync.savePassword(this, it)
                    rebuild()
                },
                ui.input(R.string.webdav_sync_password, if (WebdavSync.syncPassword(this).isNotEmpty()) "已设置" else "必填，两端一致", "", true) {
                    if (it.isNotEmpty()) WebdavSync.saveSyncPassword(this, it)
                    rebuild()
                },
            ),
        )
        rows += ui.group(
            "定时与同步内容",
            listOf(
                ui.segmentedRow(R.string.webdav_interval, intervalLabels, currentIdx) { idx ->
                    prefs.edit().putInt(WebdavSync.KEY_INTERVAL_MIN, WebdavSync.INTERVAL_OPTIONS[idx]).apply()
                },
                ui.toggle("同步通用配置", null, WebdavSync.syncConfig(this), trailing = null, enabled = on) {
                    prefs.edit().putBoolean(WebdavSync.KEY_SYNC_CONFIG, it).apply()
                },
                ui.toggle("同步输入习惯（.qjz）", null, WebdavSync.syncHabits(this), trailing = null, enabled = on) {
                    prefs.edit().putBoolean(WebdavSync.KEY_SYNC_HABITS, it).apply()
                },
                ui.toggle("同步短语、屏蔽词与释义", null, WebdavSync.syncPhrases(this), trailing = null, enabled = on) {
                    prefs.edit().putBoolean(WebdavSync.KEY_SYNC_PHRASES, it).apply()
                },
                ui.toggle("同步用户词库与下载词库", null, WebdavSync.syncDicts(this), trailing = null, enabled = on) {
                    prefs.edit().putBoolean(WebdavSync.KEY_SYNC_DICTS, it).apply()
                },
                ui.toggle("同步云服务 API 密钥", "独立开关，默认关闭", WebdavSync.syncApiKeys(this), trailing = null, enabled = on) {
                    prefs.edit().putBoolean(WebdavSync.KEY_SYNC_API_KEYS, it).apply()
                },
            ),
        )
        rows += ui.group(
            "状态与操作",
            listOf(
                ui.row("同步状态", statusText),
                ui.row("立即同步", "手动触发一次双向加密同步").apply {
                    background = ui.pressable()
                    setOnClickListener {
                        WebdavSync.syncNow(this@WebdavSettingsActivity) { ok, msg ->
                            Notice.show(this@WebdavSettingsActivity, ui, msg, if (ok) Notice.Kind.OK else Notice.Kind.FAIL)
                            rebuild()
                        }
                        rebuild()
                    }
                },
            ),
        )
        return rows
    }
}
