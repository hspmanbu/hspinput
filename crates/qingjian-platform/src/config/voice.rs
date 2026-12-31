use serde::{Deserialize, Serialize};

/// `[voice]` 分节：桌面端离线语音识别配置（SenseVoiceSmall int8 + Silero VAD）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceConfig {
    /// 是否启用离线语音入口。
    pub enabled: bool,

    /// 自建或镜像模型仓库根地址（需提供 `model.int8.onnx`、`tokens.txt`、`silero_vad.onnx`，可选 `manifest.json`）。
    pub model_repo: String,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            model_repo: String::new(),
        }
    }
}
