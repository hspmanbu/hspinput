use serde::{Deserialize, Serialize};

pub const DEFAULT_VOICE_MODEL_PRESET: &str = "paraformer-bilingual-punct";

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

    /// 第 1 + 2 层开关：联动个人词库与输入习惯（解码热词偏置 + 识别后同音习惯纠偏），默认开。
    pub habit_synergy: bool,

    /// 第 3 层开关：语音上屏后显示同音候选纠错条（支持一键纠正并反哺学习），默认开。
    pub post_correction_bar: bool,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            model_repo: String::new(),
            model_preset: DEFAULT_VOICE_MODEL_PRESET.to_owned(),
            habit_synergy: true,
            post_correction_bar: true,
        }
    }
}
