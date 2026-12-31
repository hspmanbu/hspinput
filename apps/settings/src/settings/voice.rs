//! 「离线语音」页的仓库刷新、预设下载、切换与删除逻辑。

use super::Settings;
use crate::jobs::{voice_download, webdav_sync};
use crate::message::FieldId;

impl Settings {
    fn voice_repo_and_token(&mut self) -> (String, Option<String>) {
        let repo = self
            .fields
            .get(&FieldId::VoiceModelRepo)
            .map(|f| f.text().trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| self.config.voice.model_repo.clone());
        if repo != self.config.voice.model_repo && !repo.is_empty() {
            self.write("voice", "model_repo", repo.clone());
        }
        let typed_token = self
            .fields
            .get(&FieldId::VoiceToken)
            .map(|f| f.text().trim().to_owned())
            .filter(|s| !s.is_empty());
        if let Some(t) = &typed_token {
            let _ = webdav_sync::write_env_secret(&self.path, voice_download::ENV_VOICE_TOKEN, t);
        }
        let token = typed_token.or_else(|| {
            let saved = webdav_sync::read_env_secret(&self.path, voice_download::ENV_VOICE_TOKEN);
            (!saved.is_empty()).then_some(saved)
        });
        (repo, token)
    }

    pub(super) fn refresh_voice_catalog(&mut self) {
        let (repo, token) = self.voice_repo_and_token();
        match self
            .voice_job
            .refresh_catalog(repo, token, self.waker.clone())
        {
            Ok(()) => self.notice = Some(("voice", "正在从服务端拉取模型组合清单…".to_owned())),
            Err(err) => self.notice = Some(("voice", err)),
        }
    }

    pub(super) fn select_voice_preset(&mut self, preset_id: String) {
        self.write("voice", "model_preset", preset_id.clone());
        self.notice = Some(("voice", format!("已切换离线语音模型为：{preset_id}")));
    }

    pub(super) fn download_voice_preset(&mut self, preset_id: String) {
        let (repo, token) = self.voice_repo_and_token();
        match self
            .voice_job
            .start_preset(repo, token, preset_id.clone(), self.waker.clone())
        {
            Ok(()) => {
                self.notice = Some(("voice", format!("开始下载并校验 {preset_id} …")));
            }
            Err(err) => self.notice = Some(("voice", err)),
        }
    }

    pub(super) fn delete_voice_preset(&mut self, preset_id: String) {
        let Some(root) = voice_download::models_root() else {
            return;
        };
        let snap = self.voice_job.snapshot();
        let Some(preset) = snap.catalog.presets.iter().find(|p| p.id == preset_id) else {
            return;
        };
        match qingjian_download::voice::remove_preset(&root, preset, &snap.catalog.presets) {
            Ok(()) => {
                self.notice = Some(("voice", format!("已删除离线模型组合：{preset_id}")));
            }
            Err(err) => self.notice = Some(("voice", err)),
        }
    }

    pub(super) fn open_voice_model_dir(&self) {
        if let Some(dir) = voice_download::models_root() {
            let _ = std::fs::create_dir_all(&dir);
            let _ = crate::system::action::open(&dir.to_string_lossy());
        }
    }
}
