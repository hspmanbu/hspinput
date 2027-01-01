//! Windows 离线语音三层词库联动分派：
//! - 第 1 层：录音启动前从实时 `Engine` 导出 `voice-hotwords.txt`；
//! - 第 2 层：对语音片段执行个人同音习惯纠偏并注入焦点窗口；
//! - 第 3 层：弹出光标处同音纠错条（鼠标点击 / 数字键 1–5 替换）并执行反向学习闭环。

use std::collections::HashSet;
use std::path::PathBuf;

use qingjian_core::{Candidate, CandidateKind, CandidateList, VoiceCorrection};
use qingjian_learning::{PhraseBook, VoiceCorrectionStore};
use qingjian_platform::protocol::Frame;
use qingjian_platform::{Config, LayoutMode};

use super::Router;

fn voice_models_root() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(
        PathBuf::from(base)
            .join("hspinput")
            .join("downloads")
            .join("models"),
    )
}

fn load_voice_config() -> qingjian_platform::VoiceConfig {
    qingjian_platform::dirs::user_dirs()
        .and_then(|d| Config::load(&d.root().join("config.toml")).ok())
        .map(|c| c.voice)
        .unwrap_or_default()
}

fn load_synergy_sources() -> (Vec<String>, Vec<(String, String, i32)>) {
    let Some(dirs) = qingjian_platform::dirs::user_dirs() else {
        return (Vec::new(), Vec::new());
    };
    let phrases: Vec<String> = PhraseBook::open(dirs.root())
        .phrases()
        .iter()
        .map(|p| p.text.clone())
        .filter(|s| (2..=6).contains(&s.chars().count()))
        .collect();
    let corrections = VoiceCorrectionStore::open(&dirs.learning()).entries();
    (phrases, corrections)
}

impl Router {
    /// 第 1 层：若开启个人习惯联动，则在开启录音前刷新 `%LOCALAPPDATA%\hspinput\downloads\models\voice-hotwords.txt`。
    pub(super) fn refresh_voice_hotwords(&self) {
        let cfg = load_voice_config();
        let Some(root) = voice_models_root() else {
            return;
        };
        let out_path = root.join("voice-hotwords.txt");
        if !cfg.habit_synergy {
            let _ = std::fs::remove_file(&out_path);
            return;
        }
        let catalog = qingjian_download::voice::default_catalog();
        let preset = qingjian_download::voice::find_preset(&catalog, &cfg.model_preset)
            .cloned()
            .or_else(|| {
                catalog
                    .presets
                    .into_iter()
                    .find(|p| qingjian_download::voice::preset_installed_summary(&root, p).0)
            });
        let allowed: Option<HashSet<String>> = preset
            .as_ref()
            .and_then(|p| p.files.iter().find(|f| f.role == "tokens"))
            .and_then(|f| std::fs::read_to_string(root.join(&f.local)).ok())
            .map(|text| {
                text.lines()
                    .filter_map(|line| line.split_whitespace().next())
                    .map(str::to_owned)
                    .collect()
            });
        let (extra_phrases, learned_corrections) = load_synergy_sources();
        let hotwords = self.engine.build_voice_hotwords(
            &extra_phrases,
            &learned_corrections,
            allowed.as_ref(),
            400,
        );
        if hotwords.is_empty() {
            let _ = std::fs::remove_file(&out_path);
        } else {
            let _ = std::fs::create_dir_all(&root);
            let _ = std::fs::write(&out_path, hotwords);
        }
    }

    /// 第 2 + 3 层：对语音片段执行习惯纠偏并注入焦点窗口，按独立开关决定是否弹出纠错条。
    pub(super) fn handle_voice_segment(&mut self, raw: &str) {
        if raw.trim().is_empty() {
            return;
        }
        self.dismiss_voice_corrections();
        let cfg = load_voice_config();
        let (extra_phrases, learned_corrections) = if cfg.habit_synergy || cfg.post_correction_bar {
            load_synergy_sources()
        } else {
            (Vec::new(), Vec::new())
        };
        let refined = self.engine.refine_and_commit_voice(
            raw,
            cfg.habit_synergy,
            cfg.post_correction_bar,
            &extra_phrases,
            &learned_corrections,
        );
        if !refined.text.is_empty() {
            self.status.commit_voice_text(refined.text);
        }
        if cfg.post_correction_bar && !refined.corrections.is_empty() {
            let count = refined.corrections.len();
            let frame = self.voice_correction_frame(&refined.corrections);
            self.voice_corrections = refined.corrections;
            self.status.show_voice_corrections(frame, count);
        }
    }

    /// 用户在语音纠错条上点击或按数字键 1–5 选中第 `index` 项：精准回删替换并写入反向学习闭环。
    pub(in crate::dispatch) fn pick_voice_correction(&mut self, index: usize) {
        let Some(vc) = self.voice_corrections.get(index).cloned() else {
            self.dismiss_voice_corrections();
            return;
        };
        self.voice_corrections.clear();
        self.status.hide_voice_corrections();
        self.status
            .replace_voice_tail(vc.delete_tail_chars, vc.commit_text);

        self.engine.apply_voice_correction(
            &vc.original,
            &vc.replacement_simplified,
            &vc.syllables,
            vc.is_revert,
        );
        if let Some(dirs) = qingjian_platform::dirs::user_dirs() {
            let mut store = VoiceCorrectionStore::open(&dirs.learning());
            if vc.is_revert {
                store.record(&vc.replacement_simplified, &vc.original, -3);
            } else {
                store.record(&vc.original, &vc.replacement_simplified, 2);
            }
        }
    }

    /// 收起语音同音纠错条（Esc、其他物理按键、切窗或正常打字）。
    pub(in crate::dispatch) fn dismiss_voice_corrections(&mut self) {
        if !self.voice_corrections.is_empty() {
            self.voice_corrections.clear();
            self.status.hide_voice_corrections();
        }
    }

    fn voice_correction_frame(&self, items: &[VoiceCorrection]) -> Frame {
        let candidates = items
            .iter()
            .map(|c| Candidate {
                text: c.label.clone(),
                kind: CandidateKind::Chinese,
                syllables: Vec::new(),
                reading: None,
                translation: None,
                aux_code: None,
                comment: None,
                misreading: Vec::new(),
            })
            .collect();
        Frame {
            preedit: Vec::new(),
            preedit_mode: self.config.preedit,
            cursor: 0,
            window_preedit: None,
            candidates: CandidateList { items: candidates },
            highlight: 0,
            page: 0,
            page_count: 1,
            layout: LayoutMode::Horizontal,
            columns: 0,
            column_ems: Vec::new(),
            appearance: self.config.appearance,
            aux_code_show: false,
            translation_pos: false,
            english_reading_ipa: false,
            sentence: None,
            notice: Some("语音同音纠错（点击或按 1–5 替换，Esc 关闭）".to_owned()),
            symbol_panel: false,
            panel_text_box: false,
            syllable_jump_mask: 0,
            differs: Vec::new(),
        }
    }
}
