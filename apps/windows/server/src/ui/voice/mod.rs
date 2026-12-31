//! Windows 离线语音识别入口（状态条 / 打字小猫「语」话筒格触发）。
//!
//! - 模型目录：`%LOCALAPPDATA%\hspinput\downloads\models\sensevoice\`
//!   （`model.int8.onnx`、`tokens.txt`、`silero_vad.onnx`）。
//! - 点击一次「语」开始 16kHz PCM 录音（按钮变红提示），再点一次结束并后台调用 `sherpa-onnx-c-api.dll`
//!   （Silero VAD + SenseVoiceSmall int8）解码，完成后通过 `SendInput` Unicode 事件上屏至当前焦点应用。

mod capture;
mod sherpa_ffi;

use std::mem::size_of;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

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
        tracing::info!("offline voice recording stopped; decoding...");
        return;
    }

    if !is_installed() || !sherpa_ffi::runtime_available() {
        tracing::info!(
            dir = ?model_dir(),
            models_ok = is_installed(),
            dll_ok = sherpa_ffi::runtime_available(),
            "offline voice not ready; opening voice settings page"
        );
        super::launch_sibling("hspinput-settings.exe", &["--page", "voice"]);
        return;
    }

    let Some(dir) = model_dir() else {
        return;
    };
    let flag = Arc::new(AtomicBool::new(true));
    let lock = STOP_FLAG.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(mut guard) = lock.lock() {
        *guard = Some(Arc::clone(&flag));
    }
    RECORDING.store(true, Ordering::Release);
    tracing::info!("offline voice recording started");

    let _ = std::thread::Builder::new()
        .name("hspinput-win-voice".to_owned())
        .spawn(move || {
            let pcm = match capture::record_until_stopped(flag) {
                Ok(pcm) => pcm,
                Err(err) => {
                    RECORDING.store(false, Ordering::Release);
                    tracing::warn!(%err, "offline voice capture failed");
                    return;
                }
            };
            RECORDING.store(false, Ordering::Release);
            match sherpa_ffi::decode(&dir, &pcm) {
                Ok(text) if !text.is_empty() => {
                    tracing::info!(chars = text.chars().count(), "offline voice recognized");
                    commit_unicode(&text);
                }
                Ok(_) => tracing::info!("offline voice produced empty result"),
                Err(err) => tracing::warn!(%err, "offline voice decode failed"),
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
