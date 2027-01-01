package app.qingjian.inputmethod.settings.page

import android.view.View
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.core.Native
import app.qingjian.inputmethod.settings.widget.Notice
import app.qingjian.inputmethod.voice.OfflineVoiceModel
import app.qingjian.inputmethod.voice.SherpaRecognizer
import app.qingjian.inputmethod.voice.VoiceConfig
import kotlin.concurrent.thread
import org.json.JSONObject

/** 语音识别二级页：支持离线多模型组合选择/下载/切换与火山引擎云端识别。 */
class VoiceSettingsActivity : PageActivity() {
    override val title = R.string.page_voice

    private var testing = false
    private var downloadStatus: String? = null
    private var lastDownloadError: String? = null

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

    private fun offlineRows(config: VoiceConfig): List<View> {
        val presets = OfflineVoiceModel.loadCatalog(this)
        val selectedIdx = presets.indexOfFirst { it.id == config.modelPreset }.coerceAtLeast(0)
        val selected = presets[selectedIdx]
        val installed = OfflineVoiceModel.isPresetInstalled(this, selected)
        val optionLabels = presets.map { p ->
            val mark = if (OfflineVoiceModel.isPresetInstalled(this, p)) "已下载" else "未下载"
            "${p.name}（$mark · ${OfflineVoiceModel.presetSizeText(this, p)}）"
        }
        val status = downloadStatus ?: lastDownloadError ?: buildString {
            append(if (installed) "已下载（${OfflineVoiceModel.presetSizeText(this@VoiceSettingsActivity, selected)}）" else "未下载（约 ${OfflineVoiceModel.presetSizeText(this@VoiceSettingsActivity, selected)}）")
            if (selected.tag.isNotEmpty()) append(" · ${selected.tag}")
            if (selected.description.isNotEmpty()) append("\n${selected.description}")
        }
        val busy = OfflineVoiceModel.busy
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
            ui.picker(
                R.string.voice_model_preset,
                selected.name,
                optionLabels,
                selectedIdx,
            ) { idx ->
                val picked = presets[idx]
                VoiceConfig.set(this, VoiceConfig.KEY_MODEL_PRESET, picked.id)
                SherpaRecognizer.unloadModels()
                lastDownloadError = null
                rebuild()
                val msg = if (OfflineVoiceModel.isPresetInstalled(this, picked)) {
                    "已切换至：${picked.name}"
                } else {
                    "已选中「${picked.name}」，点击下方下载后即可使用"
                }
                Notice.show(this, ui, msg, Notice.Kind.OK)
            },
            ui.row("组合详情", status),
            ui.toggle(
                R.string.voice_habit_synergy_title,
                R.string.voice_habit_synergy_note,
                config.habitSynergy,
            ) { on ->
                VoiceConfig.setBool(this, VoiceConfig.KEY_HABIT_SYNERGY, on)
                SherpaRecognizer.unloadModels()
            },
            ui.toggle(
                R.string.voice_post_correction_title,
                R.string.voice_post_correction_note,
                config.postCorrectionBar,
            ) { on ->
                VoiceConfig.setBool(this, VoiceConfig.KEY_POST_CORRECTION_BAR, on)
            },
            ui.pills(
                listOfNotNull(
                    if (busy) "处理中…" else if (installed) "校验 / 更新" else "下载此组合",
                    "刷新列表",
                    "删除此组合".takeIf { installed },
                ),
                listOfNotNull(
                    !busy,
                    !busy,
                    (!busy).takeIf { installed },
                ),
            ) { idx ->
                when (idx) {
                    0 -> {
                        lastDownloadError = null
                        downloadStatus = "准备下载「${selected.name}」…"
                        rebuild()
                        OfflineVoiceModel.downloadPreset(
                            this,
                            config.modelRepoUrl,
                            token = config.modelToken,
                            presetId = selected.id,
                            onProgress = { msg -> runOnUiThread { downloadStatus = msg; rebuild() } },
                            onDone = { ok, msg ->
                                runOnUiThread {
                                    downloadStatus = null
                                    lastDownloadError = if (ok) null else msg
                                    if (ok) SherpaRecognizer.unloadModels()
                                    rebuild()
                                    Notice.show(this, ui, msg, if (ok) Notice.Kind.OK else Notice.Kind.FAIL)
                                }
                            },
                        )
                    }
                    1 -> {
                        lastDownloadError = null
                        downloadStatus = "正在从仓库刷新可选模型组合…"
                        rebuild()
                        OfflineVoiceModel.refreshCatalog(
                            this,
                            config.modelRepoUrl,
                            token = config.modelToken,
                        ) { ok, msg, _ ->
                            runOnUiThread {
                                downloadStatus = null
                                lastDownloadError = if (ok) null else msg
                                rebuild()
                                Notice.show(this, ui, msg, if (ok) Notice.Kind.OK else Notice.Kind.FAIL)
                            }
                        }
                    }
                    else -> {
                        OfflineVoiceModel.deletePreset(this, selected)
                        SherpaRecognizer.unloadModels()
                        lastDownloadError = null
                        rebuild()
                        Notice.show(this, ui, "已删除「${selected.name}」", Notice.Kind.OK)
                    }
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
        return listOf(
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
    }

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
