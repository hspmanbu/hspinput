//! 桌面端离线语音模型后台下载任务（SenseVoiceSmall int8 + Silero VAD）。

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bamboo_slip::Waker;

pub const ENV_VOICE_TOKEN: &str = "HSPINPUT_VOICE_TOKEN";

#[derive(Debug, Default, Clone)]
pub struct VoiceDownloadState {
    pub running: bool,
    pub progress: String,
    pub last_message: Option<String>,
    pub dirty: bool,
}

#[derive(Default)]
pub struct VoiceDownloadJob {
    state: Arc<Mutex<VoiceDownloadState>>,
}

impl VoiceDownloadJob {
    pub fn snapshot(&self) -> VoiceDownloadState {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn take_dirty(&self) -> bool {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let d = s.dirty;
        s.dirty = false;
        d
    }

    pub fn start(
        &self,
        repo_url: String,
        token: Option<String>,
        waker: Option<Waker>,
    ) -> Result<(), String> {
        let dest = model_dir().ok_or_else(|| "无法定位本地模型目录".to_owned())?;
        {
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if s.running {
                return Err("正在下载离线语音模型，请稍候…".to_owned());
            }
            s.running = true;
            s.progress = "正在连接模型仓库…".to_owned();
            s.last_message = None;
            s.dirty = true;
        }
        let state = Arc::clone(&self.state);
        std::thread::Builder::new()
            .name("hspinput-voice-dl".to_owned())
            .spawn(move || {
                let res = qingjian_download::voice::download_sensevoice_models(
                    &repo_url,
                    token.as_deref(),
                    &dest,
                    |msg| {
                        if let Ok(mut s) = state.lock() {
                            s.progress = msg.to_owned();
                            s.dirty = true;
                        }
                        if let Some(w) = &waker {
                            w.wake();
                        }
                    },
                );
                if let Ok(mut s) = state.lock() {
                    s.running = false;
                    s.progress.clear();
                    s.last_message = Some(match res {
                        Ok(()) => "离线语音模型下载并校验完成".to_owned(),
                        Err(err) => err,
                    });
                    s.dirty = true;
                }
                if let Some(w) = &waker {
                    w.wake();
                }
            })
            .map_err(|e| format!("启动下载线程失败：{e}"))?;
        Ok(())
    }
}

/// 返回本机离线语音模型目录（与 `hspinput-server.exe` 一致）。
pub fn model_dir() -> Option<PathBuf> {
    crate::system::paths::user_dirs().map(|d| d.models().join("sensevoice"))
}

/// 检查安装目录下是否存在 `sherpa-onnx\sherpa-onnx-c-api.dll`（或同级目录）运行库。
pub fn runtime_present() -> bool {
    #[cfg(windows)]
    {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(std::path::Path::to_path_buf))
            .is_some_and(|d| {
                d.join("sherpa-onnx")
                    .join("sherpa-onnx-c-api.dll")
                    .is_file()
                    || d.join("sherpa-onnx-c-api.dll").is_file()
            })
    }
    #[cfg(not(windows))]
    {
        false
    }
}
