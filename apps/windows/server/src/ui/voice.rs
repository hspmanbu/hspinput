//! Windows 离线语音识别入口（状态条「语」话筒格触发）。
//! 模型目录与安卓端保持一致：`%LOCALAPPDATA%\hspinput\downloads\models\sensevoice\`
//! （`model.int8.onnx`、`tokens.txt`、`silero_vad.onnx`）。

use std::path::PathBuf;

/// 返回 Windows 端 SenseVoiceSmall + Silero VAD 模型目录。
pub(super) fn model_dir() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(
        PathBuf::from(base)
            .join("hspinput")
            .join("downloads")
            .join("models")
            .join("sensevoice"),
    )
}

pub(super) fn is_installed() -> bool {
    model_dir().is_some_and(|dir| {
        dir.join("model.int8.onnx").is_file()
            && dir.join("tokens.txt").is_file()
            && dir.join("silero_vad.onnx").is_file()
    })
}

pub(super) fn is_recording() -> bool {
    false
}

/// 切换离线语音识别；模型未下载时自动引导打开设置页「同步/语音」并记录提示日志。
pub(super) fn toggle() {
    if !is_installed() {
        tracing::info!(
            dir = ?model_dir(),
            "offline voice model (SenseVoiceSmall int8 + Silero VAD) not installed yet"
        );
        super::open_settings();
        return;
    }
    tracing::info!("offline voice capture triggered (model ready)");
}
