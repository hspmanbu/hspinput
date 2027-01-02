package app.qingjian.inputmethod.voice

import android.content.Context
import app.qingjian.inputmethod.cloud.SecretStore
import org.json.JSONObject

/**
 * 「语音识别」设置页的配置，与云端大模型（翻译、联想）那份分开存（`voice` 那份 prefs）：识别服务、计费方式、密钥。
 * 密钥与云端那份一样经 [SecretStore] 加密，只存密文；[toJson] 是交给 Rust 的那份（含解好的密钥），只在调 JNI 时临时拼。
 */
class VoiceConfig(
    val provider: String,
    val resourceId: String,
    private val apiKey: String?,
    val modelRepoUrl: String = DEFAULT_MODEL_REPO,
    val modelToken: String = "",
    val modelPreset: String = DEFAULT_MODEL_PRESET,
    val habitSynergy: Boolean = true,
    val postCorrectionBar: Boolean = true,
) {
    /** 选了服务且填了密钥（或离线模型已就绪）才算配好。 */
    val ready get() = when (provider) {
        PROVIDER_VOLCENGINE -> !apiKey.isNullOrBlank()
        PROVIDER_OFFLINE -> true
        else -> false
    }

    /** 设置页显示用：只露末尾 4 位。 */
    val keyHint: String? get() = apiKey?.takeIf { it.length > 4 }?.let { "····${it.takeLast(4)}" }

    /** 模型下载口令掩码提示（已保存时只露末尾 4 位）。 */
    val modelTokenHint: String?
        get() = modelToken.takeIf { it.isNotEmpty() }?.let {
            if (it.length > 4) "····${it.takeLast(4)}" else "已设置"
        }

    fun toJson(): String = JSONObject()
        .put("provider", provider)
        .put("api_key", apiKey.orEmpty())
        .put("resource_id", resourceId)
        .toString()

    companion object {
        const val PROVIDER_NONE = "none"
        const val PROVIDER_VOLCENGINE = "volcengine"
        const val PROVIDER_OFFLINE = "offline"

        /** 默认离线语音模型仓库根地址，支持用户改为自建加速仓库。 */
        const val DEFAULT_MODEL_REPO = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models"

        /** 默认离线模型预设 ID（实测 Paraformer 中英真流式综合准确率最高）。 */
        const val DEFAULT_MODEL_PRESET = "paraformer-bilingual-punct"

        /** 豆包流式语音识别模型 2.0 的两种计费方式（与 Rust 侧 `VolcengineConfig` 的常数一致）。 */
        const val RESOURCE_HOURLY = "volc.seedasr.sauc.duration"
        const val RESOURCE_CONCURRENT = "volc.seedasr.sauc.concurrent"

        const val KEY_PROVIDER = "provider"
        const val KEY_RESOURCE = "resource_id"
        const val KEY_MODEL_REPO = "model_repo_url"
        const val KEY_MODEL_PRESET = "model_preset"
        const val KEY_CATALOG_CACHE = "model_catalog_cache"
        const val KEY_HABIT_SYNERGY = "habit_synergy"
        const val KEY_POST_CORRECTION_BAR = "post_correction_bar"
        private const val KEY_CIPHER = "api_key_cipher"
        private const val KEY_MODEL_TOKEN_CIPHER = "model_token_cipher"

        fun load(context: Context): VoiceConfig {
            val prefs = prefs(context)
            return VoiceConfig(
                prefs.getString(KEY_PROVIDER, null) ?: PROVIDER_NONE,
                prefs.getString(KEY_RESOURCE, null) ?: RESOURCE_HOURLY,
                prefs.getString(KEY_CIPHER, null)?.let(SecretStore::open),
                prefs.getString(KEY_MODEL_REPO, null)?.takeIf { it.isNotBlank() } ?: DEFAULT_MODEL_REPO,
                prefs.getString(KEY_MODEL_TOKEN_CIPHER, null)?.let(SecretStore::open).orEmpty(),
                prefs.getString(KEY_MODEL_PRESET, null)?.takeIf { it.isNotBlank() } ?: DEFAULT_MODEL_PRESET,
                prefs.getBoolean(KEY_HABIT_SYNERGY, true),
                prefs.getBoolean(KEY_POST_CORRECTION_BAR, true),
            )
        }

        fun set(context: Context, key: String, value: String) {
            prefs(context).edit().putString(key, value).apply()
        }

        fun setBool(context: Context, key: String, value: Boolean) {
            prefs(context).edit().putBoolean(key, value).apply()
        }

        fun saveKey(context: Context, secret: String) {
            prefs(context).edit().putString(KEY_CIPHER, SecretStore.seal(secret.trim())).apply()
        }

        fun clearKey(context: Context) {
            prefs(context).edit().remove(KEY_CIPHER).apply()
        }

        fun saveModelToken(context: Context, token: String) {
            val clean = token.trim()
            if (clean.isEmpty()) {
                clearModelToken(context)
            } else {
                prefs(context).edit().putString(KEY_MODEL_TOKEN_CIPHER, SecretStore.seal(clean)).apply()
            }
        }

        fun clearModelToken(context: Context) {
            prefs(context).edit().remove(KEY_MODEL_TOKEN_CIPHER).apply()
        }

        fun prefs(context: Context) = context.getSharedPreferences("voice", Context.MODE_PRIVATE)
    }
}
