//! Windows 离线语音识别入口（状态条 / 打字小猫「语」话筒格触发）。
//!
//! - 支持多套离线语音模型预设（`%LOCALAPPDATA%\hspinput\downloads\models\`）：
//!   `sensevoice-vad`（改良伪流式）、`zipformer-zh-2025-punct`、`zipformer-bilingual-punct`、`paraformer-bilingual-punct`。
//! - 点击一次「语」开始 16kHz PCM 流式采集（按钮变红提示），停顿处即刻上屏，再点一次结束并冲刷尾段。

mod capture;
mod sherpa_ffi;
mod sherpa_types;

use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use qingjian_download::voice::{
    VoicePreset, default_catalog, find_preset, preset_installed_summary,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput,
    VIRTUAL_KEY,
};

static RECORDING: AtomicBool = AtomicBool::new(false);
static STOP_FLAG: std::sync::OnceLock<std::sync::Mutex<Option<Arc<AtomicBool>>>> =
    std::sync::OnceLock::new();

/// 当前是否正在录音（供经典状态条与 2D 打字小猫高亮「语」按钮）。
pub(super) fn is_recording() -> bool {
    RECORDING.load(Ordering::Acquire)
}

/// 返回 Windows 端离线语音模型根目录（`%LOCALAPPDATA%\hspinput\downloads\models`）。
pub(super) fn models_root() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(
        PathBuf::from(base)
            .join("hspinput")
            .join("downloads")
            .join("models"),
    )
}

/// 按用户配置挑选当前已安装的离线模型预设；若所选尚未下载则自动回退到任一已安装预设。
fn active_installed_preset(root: &Path) -> Option<VoicePreset> {
    let catalog = default_catalog();
    let configured_id = qingjian_platform::dirs::user_dirs()
        .and_then(|d| qingjian_platform::Config::load(&d.root().join("config.toml")).ok())
        .map(|c| c.voice.model_preset)
        .unwrap_or_else(|| qingjian_download::voice::DEFAULT_PRESET_ID.to_owned());

    if let Some(p) = find_preset(&catalog, &configured_id)
        && preset_installed_summary(root, p).0
    {
        return Some(p.clone());
    }
    catalog
        .presets
        .into_iter()
        .find(|p| preset_installed_summary(root, p).0)
}

/// 切换离线语音录音 / 结束识别上屏；未安装模型或缺少运行库时自动打开「离线语音」设置页。
pub(super) fn toggle() {
    if RECORDING.load(Ordering::Acquire) {
        if let Some(lock) = STOP_FLAG.get()
            && let Ok(mut guard) = lock.lock()
            && let Some(flag) = guard.take()
        {
            flag.store(false, Ordering::Release);
        }
        RECORDING.store(false, Ordering::Release);
        tracing::info!("offline voice recording stopped; flushing...");
        return;
    }

    let Some(root) = models_root() else {
        return;
    };
    let preset = active_installed_preset(&root);
    if preset.is_none() || !sherpa_ffi::runtime_available() {
        tracing::info!(
            dir = ?root,
            models_ok = preset.is_some(),
            dll_ok = sherpa_ffi::runtime_available(),
            "offline voice not ready; opening voice settings page"
        );
        super::launch_sibling("hspinput-settings.exe", &["--page", "voice"]);
        return;
    }
    let Some(preset) = preset else {
        return;
    };

    let flag = Arc::new(AtomicBool::new(true));
    let lock = STOP_FLAG.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(mut guard) = lock.lock() {
        *guard = Some(Arc::clone(&flag));
    }
    RECORDING.store(true, Ordering::Release);
    tracing::info!(preset = %preset.id, "offline voice streaming started");

    let _ = std::thread::Builder::new()
        .name("hspinput-win-voice".to_owned())
        .spawn(move || {
            let res = sherpa_ffi::run_streaming_session(&root, &preset, flag, |text| {
                if !text.is_empty() {
                    tracing::info!(
                        preset = %preset.id,
                        chars = text.chars().count(),
                        "offline voice segment committed"
                    );
                    commit_unicode(text);
                }
            });
            RECORDING.store(false, Ordering::Release);
            if let Err(err) = res {
                tracing::warn!(%err, preset = %preset.id, "offline voice session failed");
            }
        });
}

/// 将识别出的文本以 UTF-16 `KEYEVENTF_UNICODE` 注入当前焦点窗口，兼容全部桌面应用。
fn commit_unicode(text: &str) {
    let mut inputs = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }
    if !inputs.is_empty() {
        unsafe {
            SendInput(&inputs, size_of::<INPUT>() as i32);
        }
    }
}
