package app.qingjian.inputmethod.settings.page

import android.view.View
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.core.Native
import app.qingjian.inputmethod.settings.widget.Notice
import app.qingjian.inputmethod.voice.OfflineVoiceModel
import app.qingjian.inputmethod.voice.VoiceConfig
import kotlin.concurrent.thread
import org.json.JSONObject

/** 语音识别二级页：识别服务、计费方式、API Key（Keystore 加密存），测试连接与清除密钥。与键盘设置里的「云端大模型」分开存。 */
class VoiceSettingsActivity : PageActivity() {
    override val title = R.string.page_voice

    /** 上次「测试连接」的结果；测试中是「测试中…」。 */
    /** 测试连接还在等结果；这时按钮显示「测试中…」、不响应。 */
    private var testing = false

    override fun content(): List<View> {
        val config = VoiceConfig.load(this)
        val providers = listOf(
            VoiceConfig.PROVIDER_NONE to getString(R.string.voice_provider_none),
            VoiceConfig.PROVIDER_OFFLINE to getString(R.string.voice_provider_offline),
            VoiceConfig.PROVIDER_VOLCENGINE to getString(R.string.voice_provider_volcengine),
        )
        val provider = providers.indexOfFirst { it.first == config.provider }.coerceAtLeast(0)
        val rows = mutableListOf<View>(
            ui.picker(R.string.voice_provider, providers[provider].second, providers.map { it.second }, provider) {
                VoiceConfig.set(this, VoiceConfig.KEY_PROVIDER, providers[it].first)
                rebuild()
            },
        )
        val offline = config.provider == VoiceConfig.PROVIDER_OFFLINE
        val volcengine = config.provider == VoiceConfig.PROVIDER_VOLCENGINE
        if (offline) rows += offlineRows(config)
        if (volcengine) rows += volcengineRows(config)
        return listOf(
            ui.group(
                null,
                rows,
                getString(
                    when {
                        offline -> R.string.voice_offline_note
                        volcengine -> R.string.voice_note
                        else -> R.string.voice_none_note
                    },
                ),
            ),
        )
    }

    private var downloadStatus: String? = null
    private var lastDownloadError: String? = null

    private fun offlineRows(config: VoiceConfig): List<View> {
        val installed = OfflineVoiceModel.isInstalled(this)
        val status = downloadStatus ?: lastDownloadError ?: if (installed) {
            "已下载（${OfflineVoiceModel.installedSizeText(this)}）· 空闲 60 秒自动释放内存"
        } else {
            "未下载（约 230 MB）"
        }
        return listOf(
            ui.input(R.string.voice_model_repo, config.modelRepoUrl, config.modelRepoUrl, secret = false) {
                if (it.isNotEmpty()) VoiceConfig.set(this, VoiceConfig.KEY_MODEL_REPO, it.trim())
                rebuild()
            },
            ui.input(
                R.string.voice_model_token,
                config.modelTokenHint ?: "未设置（公开源可留空）",
                "",
                secret = true,
            ) {
                VoiceConfig.saveModelToken(this, it)
                lastDownloadError = null
                rebuild()
                Notice.show(
                    this,
                    ui,
                    if (it.trim().isEmpty()) "已清除下载口令" else "下载口令已加密保存",
                    Notice.Kind.OK,
                )
            },
            ui.row("模型状态", status),
            ui.pills(
                listOfNotNull(
                    if (OfflineVoiceModel.downloading) "下载中…" else if (installed) "更新 / 校验模型" else "下载模型",
                    "删除模型".takeIf { installed },
                ),
                listOf(!OfflineVoiceModel.downloading, true),
            ) { idx ->
                if (idx == 0) {
                    lastDownloadError = null
                    downloadStatus = "准备下载…"
                    rebuild()
                    OfflineVoiceModel.download(
                        this,
                        config.modelRepoUrl,
                        token = config.modelToken,
                        onProgress = { msg -> runOnUiThread { downloadStatus = msg; rebuild() } },
                        onDone = { ok, msg ->
                            runOnUiThread {
                                downloadStatus = null
                                lastDownloadError = if (ok) null else msg
                                rebuild()
                                Notice.show(this, ui, msg, if (ok) Notice.Kind.OK else Notice.Kind.FAIL)
                            }
                        },
                    )
                } else {
                    OfflineVoiceModel.delete(this)
                    lastDownloadError = null
                    rebuild()
                    Notice.show(this, ui, "已删除离线语音模型", Notice.Kind.OK)
                }
            },
        )
    }

    private fun volcengineRows(config: VoiceConfig): List<View> {
        val resources = listOf(
            VoiceConfig.RESOURCE_HOURLY to getString(R.string.voice_resource_hourly),
            VoiceConfig.RESOURCE_CONCURRENT to getString(R.string.voice_resource_concurrent),
        )
        val resource = resources.indexOfFirst { it.first == config.resourceId }.coerceAtLeast(0)
        val rows = mutableListOf<View>(
            ui.picker(R.string.voice_resource, resources[resource].second, resources.map { it.second }, resource) {
                VoiceConfig.set(this, VoiceConfig.KEY_RESOURCE, resources[it].first)
                rebuild()
            },
            ui.input(R.string.voice_key, config.keyHint ?: getString(R.string.cloud_key_empty), "", secret = true) {
                if (it.isNotEmpty()) VoiceConfig.saveKey(this, it)
                rebuild()
            },
            pills(config),
        )
        return rows
    }

    /** 测试连接，填过密钥时多一个清除密钥。 */
    private fun pills(config: VoiceConfig): View {
        val labels = listOfNotNull(
            getString(if (testing) R.string.cloud_testing else R.string.cloud_test),
            getString(R.string.cloud_clear_key).takeIf { config.keyHint != null },
        )
        return ui.pills(labels, labels.indices.map { it != 0 || !testing }) {
            if (it == 0) {
                testConnection(config)
            } else {
                VoiceConfig.clearKey(this)
                Notice.show(this, ui, getString(R.string.key_cleared), Notice.Kind.OK)
                rebuild()
            }
        }
    }

    /** 测试连接要等网络（识别半秒静音），放后台线程；回来再重画这一页。 */
    private fun testConnection(config: VoiceConfig) {
        if (testing) return
        if (!config.ready) {
            Notice.show(this, ui, getString(R.string.voice_unavailable), Notice.Kind.FAIL)
            return
        }
        testing = true
        rebuild()
        val settings = config.toJson()
        thread(name = "qingjian-voice-test") {
            val outcome = runCatching { JSONObject(Native.voiceTest(settings) ?: "{}") }.getOrNull()
            val message = outcome?.optString("message")?.takeIf { it.isNotEmpty() } ?: getString(R.string.test_failed)
            val ok = outcome?.optBoolean("ok") == true
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                testing = false
                rebuild()
                Notice.show(this, ui, message, if (ok) Notice.Kind.OK else Notice.Kind.FAIL)
            }
        }
    }
}
