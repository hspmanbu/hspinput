package app.qingjian.inputmethod.settings.page

import android.view.View
import android.widget.LinearLayout
import android.widget.TextView
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.clipboard.sync.WebdavSync
import app.qingjian.inputmethod.settings.widget.Notice

/** WebDAV 同步设置页。 */
class WebdavSettingsActivity : PageActivity() {
    override val title = R.string.page_webdav_sync

    private var statusNoteView: TextView? = null
    private var syncActionRow: View? = null

    private fun intervalLabel(minutes: Int): String = when (minutes) {
        0 -> "关闭"
        30 -> "30 分钟"
        60 -> "1 小时"
        120 -> "2 小时"
        240 -> "4 小时"
        360 -> "6 小时"
        720 -> "12 小时"
        1440 -> "24 小时"
        else -> "${minutes} 分钟"
    }

    private fun currentStatusText(): String = when {
        WebdavSync.running -> "同步中…"
        WebdavSync.lastError(this).isNotEmpty() -> "失败：${WebdavSync.lastError(this)}"
        WebdavSync.lastStatus(this).isNotEmpty() -> WebdavSync.lastStatus(this)
        else -> "未同步"
    }

    /** 仅原地刷新状态行与同步按钮，不重建整页，避免点击同步时闪屏。 */
    private fun refreshSyncStateInPlace() {
        statusNoteView?.text = currentStatusText()
        syncActionRow?.apply {
            isEnabled = !WebdavSync.running
            alpha = if (WebdavSync.running) 0.5f else 1f
        }
    }

    override fun content(): List<View> {
        val on = WebdavSync.enabled(this)
        val url = WebdavSync.url(this)
        val intervalLabels = WebdavSync.INTERVAL_OPTIONS.map(::intervalLabel)
        val currentIdx = WebdavSync.INTERVAL_OPTIONS.indexOf(WebdavSync.intervalMinutes(this)).coerceAtLeast(0)

        val rows = mutableListOf<View>()
        if (WebdavSync.isNonLanHttp(url)) {
            rows += ui.label("当前为公网 HTTP，建议设置较强的同步密码")
        }

        rows += ui.group(
            "服务器",
            listOf(
                ui.toggle("启用同步", null, on, trailing = null) {
                    prefs.edit().putBoolean(WebdavSync.KEY_ENABLED, it).apply()
                    rebuild()
                },
                ui.input(R.string.webdav_url, url.ifBlank { "未填写" }, url, false) {
                    prefs.edit().putString(WebdavSync.KEY_URL, it.trim()).apply()
                    rebuild()
                },
                ui.input(R.string.webdav_folder, WebdavSync.folder(this), WebdavSync.folder(this), false) {
                    prefs.edit().putString(WebdavSync.KEY_FOLDER, it.trim().ifBlank { "hspinput" }).apply()
                    rebuild()
                },
                ui.input(R.string.webdav_user, WebdavSync.username(this).ifBlank { "未填写" }, WebdavSync.username(this), false) {
                    prefs.edit().putString(WebdavSync.KEY_USER, it.trim()).apply()
                    rebuild()
                },
                ui.input(R.string.webdav_password, if (WebdavSync.password(this).isNotEmpty()) "已设置" else "未设置", "", true) {
                    if (it.isNotEmpty()) WebdavSync.savePassword(this, it)
                    rebuild()
                },
                ui.input(R.string.webdav_sync_password, if (WebdavSync.syncPassword(this).isNotEmpty()) "已设置" else "未设置", "", true) {
                    if (it.isNotEmpty()) WebdavSync.saveSyncPassword(this, it)
                    rebuild()
                },
            ),
        )

        rows += ui.group(
            "同步内容",
            listOf(
                ui.picker(
                    R.string.webdav_interval,
                    intervalLabels[currentIdx],
                    intervalLabels,
                    currentIdx,
                ) { idx ->
                    prefs.edit().putInt(WebdavSync.KEY_INTERVAL_MIN, WebdavSync.INTERVAL_OPTIONS[idx]).apply()
                    rebuild()
                },
                ui.toggle("通用配置", null, WebdavSync.syncConfig(this), trailing = null, enabled = on) {
                    prefs.edit().putBoolean(WebdavSync.KEY_SYNC_CONFIG, it).apply()
                },
                ui.toggle("输入习惯", null, WebdavSync.syncHabits(this), trailing = null, enabled = on) {
                    prefs.edit().putBoolean(WebdavSync.KEY_SYNC_HABITS, it).apply()
                },
                ui.toggle("短语与屏蔽词", null, WebdavSync.syncPhrases(this), trailing = null, enabled = on) {
                    prefs.edit().putBoolean(WebdavSync.KEY_SYNC_PHRASES, it).apply()
                },
                ui.toggle("词库", null, WebdavSync.syncDicts(this), trailing = null, enabled = on) {
                    prefs.edit().putBoolean(WebdavSync.KEY_SYNC_DICTS, it).apply()
                },
                ui.toggle("云服务密钥", null, WebdavSync.syncApiKeys(this), trailing = null, enabled = on) {
                    prefs.edit().putBoolean(WebdavSync.KEY_SYNC_API_KEYS, it).apply()
                },
            ),
        )

        val statusRow = ui.row("状态", currentStatusText()) as LinearLayout
        statusNoteView = statusRow.getChildAt(1) as? TextView

        val syncRow = ui.action(R.string.webdav_sync_now, null) {
            if (WebdavSync.running) return@action
            WebdavSync.syncNow(this@WebdavSettingsActivity) { ok, msg ->
                if (isFinishing || isDestroyed) return@syncNow
                refreshSyncStateInPlace()
                Notice.show(this@WebdavSettingsActivity, ui, msg, if (ok) Notice.Kind.OK else Notice.Kind.FAIL)
            }
            refreshSyncStateInPlace()
        }.apply {
            isEnabled = !WebdavSync.running
            alpha = if (WebdavSync.running) 0.5f else 1f
        }
        syncActionRow = syncRow

        rows += ui.group("同步", listOf(statusRow, syncRow))
        return rows
    }
}
