//! 后台 WebDAV 加密同步任务：从本机 `.env` 读取密码与独立同步密码，调 `qingjian_download::webdav::sync_now`。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

use bamboo_slip::Waker;
use qingjian_download::webdav::{self, SyncReport, WebdavConfig, WebdavPaths};
use qingjian_platform::WebdavConfig as SettingsWebdav;

pub const ENV_PASSWORD: &str = "HSPINPUT_WEBDAV_PASSWORD";
pub const ENV_SYNC_PASSWORD: &str = "HSPINPUT_WEBDAV_SYNC_PASSWORD";

#[derive(Debug, Clone, Default)]
pub struct WebdavState {
    pub running: bool,
    pub last_report: Option<SyncReport>,
    pub last_error: Option<String>,
    pub logs: Vec<String>,
}

#[derive(Default)]
pub struct WebdavJob {
    shared: Arc<Mutex<WebdavState>>,
}

impl WebdavJob {
    pub fn state(&self) -> WebdavState {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn running(&self) -> bool {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .running
    }

    pub fn start(
        &self,
        config_path: &Path,
        settings: &SettingsWebdav,
        waker: Option<Waker>,
    ) -> Result<(), String> {
        if self.running() {
            return Err("同步正在进行中".to_owned());
        }
        let password = read_env_secret(config_path, ENV_PASSWORD);
        let sync_password = read_env_secret(config_path, ENV_SYNC_PASSWORD);
        if settings.url.trim().is_empty() {
            return Err("请先填写 WebDAV 服务器地址".to_owned());
        }
        if sync_password.is_empty() {
            return Err("请先设置独立同步密码（用于端到端加密）".to_owned());
        }
        let cfg = WebdavConfig {
            url: settings.url.clone(),
            username: settings.username.clone(),
            password,
            sync_password,
            folder: settings.folder.clone(),
            sync_config: settings.sync_config,
            sync_habits: settings.sync_habits,
            sync_phrases: settings.sync_phrases,
            sync_dicts: settings.sync_dicts,
            sync_api_keys: settings.sync_api_keys,
        };
        let paths = build_paths(config_path);
        {
            let mut st = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            st.running = true;
            st.last_error = None;
        }
        let shared = Arc::clone(&self.shared);
        thread::Builder::new()
            .name("hspinput-webdav-sync".to_owned())
            .spawn(move || {
                if let Some(archive) = &paths.habits_archive
                    && let Some(ldir) = archive.parent()
                {
                    let user_tsv = ldir.join("user.tsv");
                    if user_tsv.is_file()
                        && let Ok(mut learner) =
                            qingjian_learning::FrequencyLearner::from_path(&user_tsv)
                    {
                        let _ = learner.export_qjz(archive);
                    }
                }
                let res = webdav::sync_now(&cfg, &paths);
                if let Ok(ref report) = res
                    && report.downloaded > 0
                    && let Some(archive) = &paths.habits_archive
                    && archive.is_file()
                    && let Some(ldir) = archive.parent()
                    && let Ok(mut learner) =
                        qingjian_learning::FrequencyLearner::from_path(ldir.join("user.tsv"))
                {
                    let _ = learner.import_qjz(archive);
                    qingjian_core::Learner::flush(&mut learner);
                }
                let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
                st.running = false;
                match res {
                    Ok(report) => {
                        st.logs.extend(report.logs.iter().cloned());
                        if st.logs.len() > 80 {
                            let drop_n = st.logs.len() - 80;
                            st.logs.drain(0..drop_n);
                        }
                        st.last_report = Some(report);
                        st.last_error = None;
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        st.logs.push(format!("同步失败：{msg}"));
                        st.last_error = Some(msg);
                    }
                }
                if let Some(w) = waker {
                    w.wake();
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn build_paths(config_path: &Path) -> WebdavPaths {
    let user_dirs = crate::system::paths::user_dirs();
    let config_dir = config_path.parent().map(Path::to_path_buf);
    WebdavPaths {
        config_shared: Some(config_path.to_path_buf()),
        habits_archive: user_dirs.as_ref().map(|d| d.learning().join("habits.qjz")),
        voice_corrections_tsv: user_dirs
            .as_ref()
            .map(|d| d.learning().join(qingjian_learning::VOICE_CORRECTIONS_FILE)),
        phrases_tsv: Some(qingjian_platform::phrases_path(config_path)),
        blocked_tsv: Some(qingjian_platform::blocked_words_path(config_path)),
        chinese_gloss_tsv: Some(qingjian_platform::chinese_gloss_path(config_path)),
        user_dicts_dir: user_dirs.as_ref().map(|d| d.custom_dicts()),
        downloaded_dicts_dir: user_dirs.as_ref().map(|d| d.downloaded_dicts()),
        secrets_json: config_dir.map(|d| d.join(".env")),
    }
}

/// 从配置同目录 `.env` 读取机密值（如不存在则回退到环境变量）。
pub fn read_env_secret(config_path: &Path, key: &str) -> String {
    let env_path = config_path.with_file_name(".env");
    if let Ok(text) = std::fs::read_to_string(&env_path) {
        let prefix = format!("{key}=");
        for line in text.lines() {
            if let Some(val) = line.strip_prefix(&prefix) {
                return val.trim().trim_matches('"').to_owned();
            }
        }
    }
    std::env::var(key).unwrap_or_default()
}

/// 把机密值原地写入配置同目录 `.env`（不写入 `config.toml`）。
pub fn write_env_secret(config_path: &Path, key: &str, value: &str) -> Result<(), String> {
    let env_path: PathBuf = config_path.with_file_name(".env");
    let existing = std::fs::read_to_string(&env_path).unwrap_or_default();
    let prefix = format!("{key}=");
    let mut lines: Vec<String> = existing
        .lines()
        .filter(|l| !l.starts_with(&prefix))
        .map(str::to_owned)
        .collect();
    if !value.is_empty() {
        lines.push(format!("{key}=\"{}\"", value.replace('"', "")));
    }
    let mut content = lines.join("\n");
    if !content.is_empty() {
        content.push('\n');
    }
    if let Some(parent) = env_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&env_path, content).map_err(|e| e.to_string())
}

pub fn has_secret(config_path: &Path, key: &str) -> bool {
    !read_env_secret(config_path, key).is_empty()
}
