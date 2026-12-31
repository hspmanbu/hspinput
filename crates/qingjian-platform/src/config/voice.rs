use serde::{Deserialize, Serialize};

pub const DEFAULT_VOICE_MODEL_PRESET: &str = "sensevoice-vad";

/// `[voice]` 分节：桌面端离线语音识别配置（支持多套预设模型组合切换）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceConfig {
    /// 是否启用离线语音入口。
    pub enabled: bool,

    /// 自建或镜像模型仓库根地址（优先读取 `catalog.json` 多模型清单，兼容旧版 `manifest.json`）。
    pub model_repo: String,

    /// 当前选用的离线语音模型组合 ID（如 `sensevoice-vad`、`zipformer-zh-2025-punct` 等）。
    pub model_preset: String,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            model_repo: String::new(),
            model_preset: DEFAULT_VOICE_MODEL_PRESET.to_owned(),
        }
    }
}
