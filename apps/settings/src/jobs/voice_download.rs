//! 桌面端离线语音多模型目录刷新与后台下载任务。

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bamboo_slip::Waker;
use qingjian_download::voice::{VoiceCatalog, default_catalog};

pub const ENV_VOICE_TOKEN: &str = "HSPINPUT_VOICE_TOKEN";

#[derive(Debug, Clone)]
pub struct VoiceDownloadState {
    pub running: bool,
    pub active_preset_id: Option<String>,
    pub progress: String,
    pub last_message: Option<String>,
    pub catalog: VoiceCatalog,
    pub dirty: bool,
}

impl Default for VoiceDownloadState {
    fn default() -> Self {
        Self {
            running: false,
            active_preset_id: None,
            progress: String::new(),
            last_message: None,
            catalog: default_catalog(),
            dirty: false,
        }
    }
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

    pub fn refresh_catalog(
        &self,
        repo_url: String,
        token: Option<String>,
        waker: Option<Waker>,
    ) -> Result<(), String> {
        {
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if s.running {
                return Err("正在执行离线语音模型任务，请稍候…".to_owned());
            }
            s.running = true;
            s.active_preset_id = None;
            s.progress = "正在拉取服务端模型组合列表…".to_owned();
            s.last_message = None;
            s.dirty = true;
        }
        let state = Arc::clone(&self.state);
        std::thread::Builder::new()
            .name("hspinput-voice-cat".to_owned())
            .spawn(move || {
                let res = qingjian_download::voice::fetch_catalog(&repo_url, token.as_deref());
                if let Ok(mut s) = state.lock() {
                    s.running = false;
                    s.progress.clear();
                    match res {
                        Ok(cat) => {
                            let count = cat.presets.len();
                            s.catalog = cat;
                            s.last_message =
                                Some(format!("已从服务端刷新 {count} 套可选离线模型组合"));
                        }
                        Err(err) => {
                            s.last_message = Some(err);
                        }
                    }
                    s.dirty = true;
                }
                if let Some(w) = &waker {
                    w.wake();
                }
            })
            .map_err(|e| format!("启动刷新线程失败：{e}"))?;
        Ok(())
    }

    pub fn start_preset(
        &self,
        repo_url: String,
        token: Option<String>,
        preset_id: String,
        waker: Option<Waker>,
    ) -> Result<(), String> {
        let root = models_root().ok_or_else(|| "无法定位本地模型目录".to_owned())?;
        {
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if s.running {
                return Err("正在下载离线语音模型，请稍候…".to_owned());
            }
            s.running = true;
            s.active_preset_id = Some(preset_id.clone());
            s.progress = "正在连接模型仓库…".to_owned();
            s.last_message = None;
            s.dirty = true;
        }
        let state = Arc::clone(&self.state);
        std::thread::Builder::new()
            .name("hspinput-voice-dl".to_owned())
            .spawn(move || {
                let res = qingjian_download::voice::download_preset(
                    &repo_url,
                    token.as_deref(),
                    &root,
                    &preset_id,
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
                    s.active_preset_id = None;
                    s.progress.clear();
                    match res {
                        Ok(cat) => {
                            s.catalog = cat;
                            s.last_message = Some(format!("模型组合 {preset_id} 下载并校验完成"));
                        }
                        Err(err) => {
                            s.last_message = Some(err);
                        }
                    }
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

/// 返回本机离线语音模型根目录（`%LOCALAPPDATA%\hspinput\downloads\models`）。
pub fn models_root() -> Option<PathBuf> {
    crate::system::paths::user_dirs().map(|d| d.models())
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
