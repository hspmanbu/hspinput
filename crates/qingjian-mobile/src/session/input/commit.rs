//! 上屏：选候选与译词、上屏符号与原样文字、语音结果、落定与回车，候选的释义与遗忘。

use qingjian_core::shortcut::expression_char;
use qingjian_core::{CandidateKind, PairEdit};

use crate::layout::KeyboardMode;
use crate::session::ShellCommand;
use crate::session::input::InputSession;

impl InputSession {
    /// 直接插入文字或标点（组句中先将首选上屏再附加文本；算式/码点模式下直接推入表达式，成对符号自动补右半边）。
    pub fn commit_symbol(&mut self, text: &str) -> Vec<ShellCommand> {
        let mut commands = Vec::new();
        if self.kana.is_none()
            && self.is_composing()
            && (self.engine.expression_mode() || self.engine.unicode_entry())
        {
            let mut chars = text.chars();
            if let (Some(ch), None) = (chars.next(), chars.next())
                && let Some(expr) = expression_char(ch)
            {
                self.engine.push(expr);
                self.refresh();
                return commands;
            }
        }
        if let Some(kana) = &mut self.kana {
            if !kana.is_empty() {
                let committed = kana.hiragana();
                kana.clear();
                if !committed.is_empty() {
                    commands.push(ShellCommand::CommitText(committed));
                }
                self.refresh();
            }
        } else if !self.english_live_prefix.is_empty() {
            // 英文直出补全态下字母已上屏，输入标点/符号时只需收起候选并直接输出符号
            self.english_live_prefix.clear();
            self.engine.clear();
            self.refresh();
        } else if self.is_composing() {
            let prefer_raw = self.plain_punctuation
                || (!self.chinese_mode() && self.kana.is_none())
                || (text == "@"
                    && !matches!(
                        self.active_mode,
                        KeyboardMode::Zhuyin | KeyboardMode::Stroke
                    ));
            let committed = if prefer_raw {
                self.engine.take_raw()
            } else if self.typing_strokes() {
                self.commit_every_segment()
            } else if let Some(first) = self.raw_candidates.items.first().cloned() {
                self.engine.commit(&first)
            } else {
                self.engine.take_raw()
            };
            if !committed.is_empty() {
                commands.push(ShellCommand::CommitText(committed));
            }
            self.refresh();
        } else if !self.follow_up_words.is_empty() || !self.offer_items.is_empty() {
            self.dismiss_offers();
        }
        if !text.is_empty() {
            let pairable = !self.direct_input && !self.plain_punctuation;
            let english = !self.chinese_mode() && self.kana.is_none();
            if pairable && let Some(edit) = self.engine.pair_punctuation(text, english) {
                match edit {
                    PairEdit::Insert { text: pair, back } => {
                        commands.push(ShellCommand::CommitPair {
                            text: pair,
                            back: back as u32,
                        });
                    }
                    PairEdit::Skip { closer } => {
                        commands.push(ShellCommand::SkipCloser(closer.to_string()));
                    }
                }
            } else {
                commands.push(ShellCommand::CommitText(text.to_owned()));
            }
        }
        commands
    }

    /// 面板纯文本上屏（剪贴板 / 常用语 / Emoji / 颜文字 / 拆词）：组句中先顶首选，不触发算式与成对标点自动补全。
    pub fn commit_text_raw(&mut self, text: &str) -> Vec<ShellCommand> {
        let mut commands = if self.is_composing() {
            self.select_first_or_raw()
        } else {
            if !self.follow_up_words.is_empty() || !self.offer_items.is_empty() {
                self.dismiss_offers();
            }
            Vec::new()
        };
        if !text.is_empty() {
            commands.push(ShellCommand::CommitText(text.to_owned()));
        }
        commands
    }

    /// 选中第 `index` 个候选词（或补全 / 联系人详情 / 清空撤销 / 上屏后下一词联想）。
    pub fn select_candidate(&mut self, index: usize) -> Vec<ShellCommand> {
        let mut commands = Vec::new();
        if let Some(kana) = &mut self.kana {
            let Some(committed) = kana.candidates().get(index).cloned() else {
                return commands;
            };
            kana.clear();
            self.refresh();
            if !committed.is_empty() {
                commands.push(ShellCommand::CommitText(committed));
            }
            return commands;
        }
        if self.raw_candidates.items.is_empty() && !self.offer_items.is_empty() {
            let Some((replace, item)) = self.offer_items.get(index).cloned() else {
                return commands;
            };
            let voice_item = self.voice_corrections.get(index).cloned();
            self.dismiss_offers();
            if let Some(vc) = voice_item {
                self.engine.apply_voice_correction(
                    &vc.original,
                    &vc.replacement_simplified,
                    &vc.syllables,
                    vc.is_revert,
                );
                if let Some(dir) = &self.user_dir {
                    let mut store = qingjian_learning::VoiceCorrectionStore::open(dir);
                    if vc.is_revert {
                        store.record(&vc.replacement_simplified, &vc.original, -3);
                    } else {
                        store.record(&vc.original, &vc.replacement_simplified, 2);
                    }
                }
            }
            if replace > 0 {
                commands.push(ShellCommand::DeleteBackward(replace as u32));
            }
            if !item.is_empty() {
                commands.push(ShellCommand::CommitText(item));
            }
            return commands;
        }
        if self.raw_candidates.items.is_empty() && !self.follow_up_words.is_empty() {
            let Some(word) = self.follow_up_words.get(index).cloned() else {
                return commands;
            };
            // 问号不是词：与按键盘上的问号走同一条路，不记词频与接续
            if matches!(word.as_str(), "？" | "?") {
                let mark = self.punctuate('?');
                return self.commit_symbol(&mark);
            }
            let committed = self.engine.commit_follow_up(&word);
            self.refresh();
            self.offer_follow_ups(&committed);
            if !committed.is_empty() {
                commands.push(ShellCommand::CommitText(committed));
            }
            return commands;
        }
        if self.sentence_at == Some(self.raw_index(index))
            && let Some(candidate) = self.shown_candidate(index)
        {
            let text = candidate.text.clone();
            self.sentence_at = None;
            let committed = self.engine.accept_prediction(&text);
            self.refresh();
            if !self.offer_contact_details(&committed) {
                self.offer_follow_ups(&committed);
            }
            if !committed.is_empty() {
                commands.push(ShellCommand::CommitText(committed));
            }
            return commands;
        }
        let Some(candidate) = self.shown_candidate(index).cloned() else {
            return commands;
        };
        if !self.english_live_prefix.is_empty() {
            let typed = std::mem::take(&mut self.english_live_prefix);
            let committed = self.engine.commit(&candidate);
            self.refresh();
            if !committed.is_empty() {
                // 尽量零退格增量补全（如 comp → company 仅补发 "any"）；大小写或纠错变化时仅替换不同尾段
                let common_bytes: usize = typed
                    .chars()
                    .zip(committed.chars())
                    .take_while(|(a, b)| a == b)
                    .map(|(a, _)| a.len_utf8())
                    .sum();
                let del_utf16 = typed[common_bytes..].encode_utf16().count();
                if del_utf16 > 0 {
                    commands.push(ShellCommand::DeleteBackward(del_utf16 as u32));
                }
                let tail = &committed[common_bytes..];
                if !tail.is_empty() {
                    commands.push(ShellCommand::CommitText(tail.to_owned()));
                }
            }
            return commands;
        }
        let committed = self.engine.commit(&candidate);
        self.refresh();
        if !self.offer_contact_details(&committed) {
            self.offer_follow_ups(&committed);
        }
        if !committed.is_empty() {
            commands.push(ShellCommand::CommitText(committed));
        }
        commands
    }

    /// 上屏第 `index` 个候选的第 `sense` 条译文。
    pub fn select_translation(&mut self, index: usize, sense: usize) -> Option<ShellCommand> {
        if self.sentence_at == Some(self.raw_index(index))
            && let Some(candidate) = self.shown_candidate(index)
        {
            let text = candidate.text.clone();
            self.sentence_at = None;
            let committed = self.engine.accept_prediction(&text);
            self.refresh();
            if !self.offer_contact_details(&committed) {
                self.offer_follow_ups(&committed);
            }
            return (!committed.is_empty()).then_some(ShellCommand::CommitText(committed));
        }
        let candidate = self.shown_candidate(index)?.clone();
        let committed = self.engine.commit_translation(&candidate, sense)?;
        self.refresh();
        (!committed.is_empty()).then_some(ShellCommand::CommitText(committed))
    }

    /// 语音识别结果经引擎上屏（自动按当前设置转繁体并记入输入统计与历史）。
    pub fn commit_voice(&mut self, text: &str) -> String {
        self.commit_voice_with_synergy(text, true, true)
    }

    /// 带三层联动开关的语音上屏：执行第 2 层同音习惯纠偏，并按开关决定是否在候选栏挂出第 3 层纠错芯片。
    pub fn commit_voice_with_synergy(
        &mut self,
        text: &str,
        habit_synergy: bool,
        offer_corrections: bool,
    ) -> String {
        let mut commit = match self.settle() {
            Some(ShellCommand::CommitText(settled)) => settled,
            _ => String::new(),
        };
        let (extra_phrases, learned_corrections) = self.load_voice_synergy_sources();
        let refined = self.engine.refine_and_commit_voice(
            text,
            habit_synergy,
            offer_corrections,
            &extra_phrases,
            &learned_corrections,
        );
        commit.push_str(&refined.text);
        self.refresh();
        if offer_corrections && !refined.corrections.is_empty() && !refined.text.is_empty() {
            let committed_chars: Vec<char> = refined.text.chars().collect();
            let mut displays = Vec::with_capacity(refined.corrections.len());
            let mut offers = Vec::with_capacity(refined.corrections.len());
            let mut metas = Vec::with_capacity(refined.corrections.len());
            for corr in refined.corrections {
                let start = committed_chars.len().saturating_sub(corr.delete_tail_chars);
                let tail = &committed_chars[start..];
                let replace_utf16: usize = tail.iter().map(|c| c.len_utf16()).sum();
                if replace_utf16 == 0 {
                    continue;
                }
                displays.push(crate::session::DisplayCandidate::plain(corr.label.clone()));
                offers.push((replace_utf16, corr.commit_text.clone()));
                metas.push(corr);
            }
            if !offers.is_empty() {
                self.dismiss_offers();
                self.display_candidates = displays;
                self.offer_items = offers;
                self.voice_corrections = metas;
                let tail = crate::session::input::tail_chars(&refined.text, 64);
                self.after_voice_commit = Some(tail.to_owned());
            }
        }
        commit
    }

    /// 第 1 层：导出个人高频词、自造词、短常用语与历史语音纠错词为 `sherpa-onnx` 热词文件。
    pub fn export_voice_hotwords(
        &self,
        tokens_path: Option<&std::path::Path>,
        out_path: &std::path::Path,
    ) -> bool {
        let allowed: Option<std::collections::HashSet<String>> = tokens_path.and_then(|p| {
            let content = std::fs::read_to_string(p).ok()?;
            let set = content
                .lines()
                .filter_map(|line| line.split_whitespace().next())
                .map(str::to_owned)
                .collect();
            Some(set)
        });
        let (extra_phrases, learned_corrections) = self.load_voice_synergy_sources();
        let text = self.engine.build_voice_hotwords(
            &extra_phrases,
            &learned_corrections,
            allowed.as_ref(),
            400,
        );
        if text.is_empty() {
            let _ = std::fs::remove_file(out_path);
            return false;
        }
        if let Some(parent) = out_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(out_path, text).is_ok()
    }

    fn load_voice_synergy_sources(&self) -> (Vec<String>, Vec<(String, String, i32)>) {
        let Some(dir) = &self.user_dir else {
            return (Vec::new(), Vec::new());
        };
        let phrases: Vec<String> = qingjian_learning::PhraseBook::open(dir)
            .phrases()
            .iter()
            .map(|p| p.text.clone())
            .filter(|s| (2..=6).contains(&s.chars().count()))
            .collect();
        let corrections = qingjian_learning::VoiceCorrectionStore::open(dir).entries();
        (phrases, corrections)
    }

    /// 正在用笔画打中文（切到英文后仍记着笔画键盘，那时敲的是字母）。
    pub(in crate::session::input) fn typing_strokes(&self) -> bool {
        self.active_mode == KeyboardMode::Stroke && self.chinese_mode() && self.kana.is_none()
    }

    /// 笔画分隔连打没有整词时首候选只管第一个字：逐段上首候选直到打完，哪段没有候选就从那里原样收尾。
    pub(in crate::session::input) fn commit_every_segment(&mut self) -> String {
        let mut committed = String::new();
        while self.is_composing() {
            let before = self.engine.composition().text().len();
            if let Some(first) = self.raw_candidates.items.first().cloned() {
                committed.push_str(&self.engine.commit(&first));
            }
            if self.engine.composition().text().len() >= before {
                committed.push_str(&self.engine.take_raw());
            }
            self.refresh();
        }
        committed
    }

    /// 收尾当前组句：日语提交平假名，笔画逐段提交首候选，注音提交首候选（避免上屏大千 ASCII），其余提交原始字母串。
    pub fn settle(&mut self) -> Option<ShellCommand> {
        if let Some(kana) = &mut self.kana {
            if !kana.is_empty() {
                let hiragana = kana.hiragana();
                kana.clear();
                self.refresh();
                return (!hiragana.is_empty()).then_some(ShellCommand::CommitText(hiragana));
            }
            return None;
        }
        if !self.is_composing() {
            return None;
        }
        if !self.english_live_prefix.is_empty() {
            // 英文直出态下已实时上屏，落定时只需清空候选，绝不重复提交
            self.english_live_prefix.clear();
            self.engine.clear();
            self.refresh();
            return None;
        }
        let committed = if self.typing_strokes() {
            self.commit_every_segment()
        } else if self.active_mode == KeyboardMode::Zhuyin && self.chinese_mode() {
            if let Some(first) = self.raw_candidates.items.first().cloned() {
                let text = self.engine.commit(&first);
                if text.is_empty() {
                    self.engine.take_raw()
                } else {
                    text
                }
            } else {
                self.engine.take_raw()
            }
        } else {
            self.engine.take_raw()
        };
        self.refresh();
        (!committed.is_empty()).then_some(ShellCommand::CommitText(committed))
    }

    /// 回车键：英文直出补全态自动取消候选并直接回车；其余组句收尾上屏；非组句发送换行。
    pub fn return_key(&mut self) -> Option<ShellCommand> {
        if !self.english_live_prefix.is_empty() {
            self.english_live_prefix.clear();
            self.engine.clear();
            self.refresh();
            return Some(ShellCommand::InsertNewline);
        }
        if self.is_composing() {
            return self.settle();
        }
        self.dismiss_offers();
        Some(ShellCommand::InsertNewline)
    }

    /// 第 `index` 个候选词的释义列表 `(译文, 词性缩写, 是否生词)`（供长按译词气泡使用）。
    pub fn candidate_senses(&self, index: usize) -> Vec<(String, String, bool)> {
        let Some(candidate) = self.shown_candidate(index) else {
            return Vec::new();
        };
        let Some(translation) = &candidate.translation else {
            return Vec::new();
        };
        translation
            .senses()
            .iter()
            .map(|sense| {
                let mut note_parts: Vec<&str> = Vec::new();
                if let Some(pos) = sense.part_of_speech {
                    note_parts.push(pos.abbreviation());
                }
                if let Some(reading) = sense.reading.as_deref().filter(|r| !r.is_empty()) {
                    note_parts.push(reading);
                }
                (sense.text.clone(), note_parts.join(" "), sense.fresh)
            })
            .collect()
    }

    /// 第 `index` 个候选长按气泡末尾的操作按钮文案 `(主文案, 副说明)`：
    /// - 云联想词/整句：删除（不再推荐），写入本地云端屏蔽表（issue #1331）
    /// - 已有用户词/学习记录：删除（不再优先），忘掉学习
    /// - 未学过的系统词库词：降权（往后挪），写入本地降权表（issue #1018）
    pub fn candidate_action_label(&self, index: usize) -> Option<(&'static str, &'static str)> {
        if self.kana.is_some() {
            return None;
        }
        let candidate = self.shown_candidate(index)?;
        if candidate.kind == CandidateKind::Cloud || self.sentence_at == Some(self.raw_index(index))
        {
            Some(("删除", "不再推荐"))
        } else if candidate.kind.forgettable() && self.engine.has_learning_record(candidate) {
            Some(("删除", "不再优先"))
        } else if self.engine.demotable(candidate) {
            Some(("降权", "往后挪"))
        } else {
            None
        }
    }

    /// 第 `index` 个候选是否支持长按删除或降权。
    pub fn candidate_forgettable(&self, index: usize) -> bool {
        self.candidate_action_label(index).is_some()
    }

    /// 遗忘/删除或降权第 `index` 个候选，返回可展示给用户的提示文案并立即落盘。
    pub fn forget_candidate(&mut self, index: usize) -> Option<String> {
        let candidate = self.shown_candidate(index)?.clone();
        if candidate.kind == CandidateKind::Cloud || self.sentence_at == Some(self.raw_index(index))
        {
            let forgotten = self.engine.forget(&candidate);
            let notice = forgotten.describe(&candidate.text);
            self.engine.flush_learning();
            let index = self.raw_index(index);
            self.raw_candidates.items.remove(index);
            self.annotated = self.annotated.saturating_sub(1);
            self.sentence_at = match self.sentence_at {
                Some(at) if at == index => None,
                Some(at) if at > index => Some(at - 1),
                other => other,
            };
            self.cloud_inserted = None;
            self.rebuild_display_candidates();
            return (!notice.is_empty()).then_some(notice);
        }
        let forgotten = self.engine.forget(&candidate);
        if !forgotten.is_nothing() {
            let notice = forgotten.describe(&candidate.text);
            self.engine.flush_learning();
            self.refresh();
            return (!notice.is_empty()).then_some(notice);
        }
        if self.engine.demotable(&candidate) {
            self.engine.demote(&candidate);
            self.engine.flush_learning();
            self.refresh();
            return Some(format!("已降低「{}」的优先级", candidate.text));
        }
        let notice = forgotten.describe(&candidate.text);
        self.refresh();
        (!notice.is_empty()).then_some(notice)
    }
}
