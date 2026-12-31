//! 按读音核对用户词（复用 `apps/cli/src/userwords.rs` 的判定口径），找出历史遗留的错读音用户词并支持一键清理（走撤销栈）。

use std::collections::{HashMap, HashSet};

use qingjian_learning::HabitKey;

use super::Settings;
use crate::i18n::{tr, tr_args};
use crate::library;
use crate::stats::group_digits;

/// 词库读音参照表：整词读音集合 + 单字读音集合。
#[derive(Default)]
struct DictReadings {
    words: HashMap<String, HashSet<String>>,
    chars: HashMap<char, HashSet<String>>,
}

impl DictReadings {
    fn from_dictionaries(dictionaries: &[qingjian_dictionary::Dictionary]) -> Self {
        let mut readings = Self::default();
        for dictionary in dictionaries {
            for entry in dictionary.entries() {
                readings
                    .words
                    .entry(entry.text.to_owned())
                    .or_default()
                    .insert(entry.pinyin.to_owned());
                let mut chars = entry.text.chars();
                if let (Some(ch), None) = (chars.next(), chars.next()) {
                    readings
                        .chars
                        .entry(ch)
                        .or_default()
                        .insert(entry.pinyin.to_owned());
                }
            }
        }
        readings
    }

    /// 判定用户词读音是否可疑：词库有该词但读音不在集合内，或词库不认识该词但某个已知字的音节对不上。
    fn is_misread(&self, text: &str, reading: &str) -> bool {
        if let Some(known) = self.words.get(text) {
            return !known.contains(reading);
        }
        let syllables: Vec<&str> = reading.split(' ').filter(|s| !s.is_empty()).collect();
        let chars: Vec<char> = text.chars().collect();
        if chars.len() != syllables.len() {
            return true;
        }
        for (ch, syllable) in chars.iter().zip(&syllables) {
            let Some(known) = self.chars.get(ch) else {
                continue;
            };
            if !known.contains(*syllable) {
                return true;
            }
        }
        false
    }
}

impl Settings {
    /// 核对当前 `learned_entries` 中所有拼音用户词的读音，结果存入 `misread_indices`。
    pub(super) fn check_user_words(&mut self) {
        self.refresh_learned();
        let dicts = library::reference_dictionaries();
        let readings = DictReadings::from_dictionaries(&dicts);
        let found: Vec<usize> = self
            .learned_entries
            .iter()
            .enumerate()
            .filter_map(|(idx, entry)| match &entry.key {
                HabitKey::UserWord(text) if !entry.keys.trim().is_empty() => {
                    readings.is_misread(text, entry.keys.trim()).then_some(idx)
                }
                _ => None,
            })
            .collect();
        let count = found.len();
        self.misread_indices = found;
        self.misread_checked = true;
        if count == 0 {
            self.learned_undo.set_notice(tr("learned.check_clean"));
        } else {
            self.learned_undo.set_notice(tr_args(
                "learned.check_found",
                &[("n", &group_digits(count as u64))],
            ));
        }
    }

    /// 清理核对出的错读音用户词（复用 `delete_learned`，支持 50 步撤销）。
    pub(super) fn purge_misread_user_words(&mut self) {
        let indices = std::mem::take(&mut self.misread_indices);
        self.misread_checked = false;
        if indices.is_empty() {
            return;
        }
        self.delete_learned(&indices);
    }
}
