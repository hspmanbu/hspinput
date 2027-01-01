//! 语音上屏与三层词库习惯联动：
//! - 第 1 层：导出个人高频词、自造词、短常用语与历史纠错词为 `sherpa-onnx` 解码期热词表；
//! - 第 2 层：识别后同音习惯纠偏（`refine_and_commit_voice`，全 4 套离线模型通用）；
//! - 第 3 层：生成 0–5 条高价值同音纠错建议（支持精准回删替换整句局部并反哺学习闭环）。

use std::collections::{HashMap, HashSet};

use qingjian_dictionary::SyllablePattern;
use serde::{Deserialize, Serialize};

use super::commit::LastCommit;
use super::input_log::InputSource;
use super::{Engine, Learner};
use crate::candidate::{Candidate, CandidateKind};
use crate::ranking;
use crate::zhuyin::tone;

/// 第 3 层纠错条最多展示几条高价值同音建议。
const MAX_VOICE_CORRECTIONS: usize = 5;

/// 第 2 层自动替换时，当原识别词本身也是主词库常见词时要求的最小得分优势（防误改）。
const AUTO_REPLACE_KNOWN_MARGIN: f64 = 2.2;

/// 第 2 层自动替换时，当原识别词不在主词库常见词中时要求的最小得分优势。
const AUTO_REPLACE_OOV_MARGIN: f64 = 0.5;

/// 主词库中认为「原识别词本身很常见」的词频门槛。
const COMMON_ORIG_FREQ: u32 = 200;

/// 单条语音同音纠错建议（供 Android 候选栏与 Windows 光标处轻量纠错条共用）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceCorrection {
    /// 展示在纠错条上的文案（目标替换词；撤销自动纠偏时附 `（原）`）。
    pub label: String,
    /// 目标替换词（已按当前繁简转换）。
    pub replacement: String,
    /// 目标替换词的简体原文（用于写入 `voice-corrections.tsv` 与学习器）。
    pub replacement_simplified: String,
    /// 被替换片段在当前上屏结果中的简体原文（用于写入 `voice-corrections.tsv`）。
    pub original: String,
    /// 从当前上屏句子末尾往前需删除的字符数。
    pub delete_tail_chars: usize,
    /// 删除尾段后应补回的文本（目标词 + 原句剩余后缀，已按繁简转换）。
    pub commit_text: String,
    /// 目标词对应的拼音音节（供反向学习）。
    pub syllables: Vec<String>,
    /// 是否属于「撤销第 2 层自动纠偏、恢复原识别词」。
    pub is_revert: bool,
}

/// 语音后处理结果：第 2 层纠偏后的最终上屏文本 + 第 3 层候选纠错列表。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceRefinement {
    /// 最终应上屏的文本（已按当前繁简转换）。
    pub text: String,
    /// 0–5 条高价值同音纠错项（无歧义或未开启纠错条时为空）。
    pub corrections: Vec<VoiceCorrection>,
}

struct PendingCorrection {
    final_start: usize,
    final_end: usize,
    original: String,
    replacement: String,
    syllables: Vec<String>,
    is_revert: bool,
    priority: i32,
}

struct HabitCandidate {
    word: String,
    syllables: Vec<String>,
    bonus: f64,
    weight: u32,
}

fn is_han(ch: char) -> bool {
    matches!(ch, '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}')
}

/// 为纯汉字词推导最常用无调拼音音节序列；任一字查不到读音返回 `None`。
pub fn word_primary_syllables(word: &str) -> Option<Vec<String>> {
    let mut out = Vec::with_capacity(word.chars().count());
    for ch in word.chars() {
        let first = tone::readings(ch).into_iter().next()?;
        out.push(first.to_owned());
    }
    (!out.is_empty()).then_some(out)
}

/// 为纯汉字词生成空格分隔的拼音键（如 `"qing jian"`）。
fn pinyin_key(syllables: &[String]) -> String {
    syllables.join(" ")
}

impl Engine {
    /// 语音识别出的一段文字上屏，返回交给应用的文字（繁体输出开着时转成繁体）。
    ///
    /// 记进输入历史（云联想的上文）、例句、输入日志与输入统计（词数按语言模型切，不算选词）；
    /// 不记词频：识别结果不是从候选里挑的。组句要由调用方先落下，这里不碰缓冲区。
    pub fn commit_voice(&mut self, text: &str) -> String {
        if text.trim().is_empty() {
            return String::new();
        }
        // 上一段组句的查询快照与这段话无关，别让输入日志把它记成这条的作用域
        *self.last_query.borrow_mut() = None;
        self.log_commit("", text, InputSource::Voice);
        self.meter_commit(text, InputSource::Voice, false);
        self.remember_commit(LastCommit::plain(text));
        self.punctuation.note_committed(text);
        self.note_text(text);
        self.chain.reset();
        self.traditional.convert(text)
    }

    /// 第 1 层：自动汇聚个人习惯词、自造词、短常用语/通讯录与历史语音纠错词，
    /// 导出为 `sherpa-onnx` Transducer 解码热词文本（每行 `字 字 :加分`）。
    pub fn build_voice_hotwords(
        &self,
        extra_phrases: &[String],
        learned_corrections: &[(String, String, i32)],
        allowed_tokens: Option<&HashSet<String>>,
        limit: usize,
    ) -> String {
        if limit == 0 {
            return String::new();
        }
        let mut scores: HashMap<String, f32> = HashMap::new();
        let mut insert = |word: &str, score: f32| {
            let trimmed = word.trim();
            let len = trimmed.chars().count();
            if !(2..=6).contains(&len) || !trimmed.chars().all(is_han) {
                return;
            }
            if let Some(tokens) = allowed_tokens
                && !trimmed.chars().all(|c| tokens.contains(&c.to_string()))
            {
                return;
            }
            scores
                .entry(trimmed.to_owned())
                .and_modify(|s| *s = s.max(score))
                .or_insert(score);
        };

        for (_, repl, net) in learned_corrections {
            if *net > 0 {
                insert(repl, (2.2 + (*net as f32 * 0.15)).min(3.0));
            }
        }
        for (word, weight) in self.learner.top_habit_words(limit) {
            let manual_user =
                self.learner.has_user_word(&word) && !self.learner.is_auto_user_word(&word);
            if weight >= 2 || manual_user {
                let bonus = (1.35 + (weight.max(1) as f32).ln() * 0.35).min(2.4);
                insert(&word, bonus);
            }
        }
        for phrase in extra_phrases {
            insert(phrase, 2.0);
        }

        let mut ranked: Vec<(String, f32)> = scores.into_iter().collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ranked.truncate(limit);

        let mut out = String::new();
        for (word, score) in ranked {
            for (idx, ch) in word.chars().enumerate() {
                if idx > 0 {
                    out.push(' ');
                }
                out.push(ch);
            }
            out.push_str(&format!(" :{score:.2}\n"));
        }
        out
    }

    /// 第 2 层 + 第 3 层：对语音识别结果执行个人同音习惯纠偏并生成 0–5 条纠错候选，同时上屏记账。
    pub fn refine_and_commit_voice(
        &mut self,
        raw: &str,
        habit_synergy: bool,
        offer_corrections: bool,
        extra_phrases: &[String],
        learned_corrections: &[(String, String, i32)],
    ) -> VoiceRefinement {
        if raw.trim().is_empty() {
            return VoiceRefinement::default();
        }
        if !habit_synergy && !offer_corrections {
            return VoiceRefinement {
                text: self.commit_voice(raw),
                corrections: Vec::new(),
            };
        }

        let direct_map: HashMap<&str, (&str, i32)> = {
            let mut map: HashMap<&str, (&str, i32)> = HashMap::new();
            for (orig, repl, score) in learned_corrections {
                if *score > 0 {
                    map.entry(orig.as_str())
                        .and_modify(|cur| {
                            if *score > cur.1 {
                                *cur = (repl.as_str(), *score);
                            }
                        })
                        .or_insert((repl.as_str(), *score));
                }
            }
            map
        };
        let blocked_pairs: HashSet<(&str, &str)> = learned_corrections
            .iter()
            .filter(|(_, _, score)| *score < 0)
            .map(|(orig, repl, _)| (orig.as_str(), repl.as_str()))
            .collect();

        let habit_by_pinyin = self.build_habit_homophone_index(extra_phrases, learned_corrections);

        let raw_chars: Vec<char> = raw.chars().collect();
        let mut final_chars: Vec<char> = Vec::with_capacity(raw_chars.len());
        let mut pending: Vec<PendingCorrection> = Vec::new();

        let mut pos = 0usize;
        while pos < raw_chars.len() {
            if !is_han(raw_chars[pos]) {
                final_chars.push(raw_chars[pos]);
                pos += 1;
                continue;
            }
            let run_start = pos;
            while pos < raw_chars.len() && is_han(raw_chars[pos]) {
                pos += 1;
            }
            let run = &raw_chars[run_start..pos];
            self.refine_han_run(
                run,
                habit_synergy,
                offer_corrections,
                &direct_map,
                &blocked_pairs,
                &habit_by_pinyin,
                &mut final_chars,
                &mut pending,
            );
        }

        let final_simplified: String = final_chars.iter().collect();
        let committed_text = self.commit_voice(&final_simplified);

        let mut corrections = Vec::new();
        if offer_corrections && !pending.is_empty() {
            pending.sort_by(|a, b| {
                b.priority
                    .cmp(&a.priority)
                    .then_with(|| a.final_start.cmp(&b.final_start))
            });
            let mut seen: HashSet<(String, String)> = HashSet::new();
            let total_len = final_chars.len();
            for item in pending {
                if corrections.len() >= MAX_VOICE_CORRECTIONS {
                    break;
                }
                if !seen.insert((item.original.clone(), item.replacement.clone())) {
                    continue;
                }
                let delete_tail_chars = total_len.saturating_sub(item.final_start);
                if delete_tail_chars == 0 {
                    continue;
                }
                let tail_after: String = final_chars[item.final_end..].iter().collect();
                let commit_simplified = format!("{}{}", item.replacement, tail_after);
                let replacement_conv = self.traditional.convert(&item.replacement);
                let commit_text = self.traditional.convert(&commit_simplified);
                let label = if item.is_revert {
                    format!("{replacement_conv}（原）")
                } else {
                    replacement_conv.clone()
                };
                corrections.push(VoiceCorrection {
                    label,
                    replacement: replacement_conv,
                    replacement_simplified: item.replacement,
                    original: item.original,
                    delete_tail_chars,
                    commit_text,
                    syllables: item.syllables,
                    is_revert: item.is_revert,
                });
            }
        }

        VoiceRefinement {
            text: committed_text,
            corrections,
        }
    }

    /// 第 3 层反向学习闭环：用户点选语音纠错项后更新个人词库、词频与上下文。
    pub fn apply_voice_correction(
        &mut self,
        original: &str,
        replacement: &str,
        syllables: &[String],
        is_revert: bool,
    ) {
        if replacement.trim().is_empty() {
            return;
        }
        if !is_revert {
            let char_count = replacement.chars().count();
            let resolved_syls = if !syllables.is_empty() && syllables.len() == char_count {
                syllables.to_vec()
            } else {
                word_primary_syllables(replacement).unwrap_or_default()
            };
            if resolved_syls.len() == char_count && !resolved_syls.is_empty() {
                let patterns: Vec<SyllablePattern<'_>> = resolved_syls
                    .iter()
                    .map(|s| SyllablePattern::complete(s))
                    .collect();
                let in_base = self
                    .dictionary
                    .lookup_exact(&patterns)
                    .iter()
                    .any(|m| m.text == replacement);
                if !in_base {
                    self.learner.learn_word(replacement, &resolved_syls);
                }
                let reading = resolved_syls.concat();
                self.learner.record_choice(&reading, &reading, replacement);
            }
            let cand = Candidate {
                text: replacement.to_owned(),
                kind: CandidateKind::Chinese,
                syllables: resolved_syls,
                reading: None,
                translation: None,
                aux_code: None,
                comment: None,
                misreading: Vec::new(),
            };
            self.learner.record(&cand);
            self.learner.record(&cand);
            self.note_text(replacement);
        } else if !original.is_empty() {
            self.note_text(replacement);
        }
    }

    fn build_habit_homophone_index(
        &self,
        extra_phrases: &[String],
        learned_corrections: &[(String, String, i32)],
    ) -> HashMap<String, Vec<HabitCandidate>> {
        let mut by_word: HashMap<String, (f64, u32)> = HashMap::new();
        let mut push_word = |word: &str, bonus: f64, weight: u32| {
            let trimmed = word.trim();
            let len = trimmed.chars().count();
            if !(2..=4).contains(&len) || !trimmed.chars().all(is_han) {
                return;
            }
            by_word
                .entry(trimmed.to_owned())
                .and_modify(|(b, w)| {
                    *b = b.max(bonus);
                    *w = (*w).max(weight);
                })
                .or_insert((bonus, weight));
        };

        for (word, weight) in self.learner.top_habit_words(320) {
            let is_manual_user =
                self.learner.has_user_word(&word) && !self.learner.is_auto_user_word(&word);
            if is_manual_user {
                push_word(&word, 2.6, weight.max(6));
            } else if weight >= 3 {
                let bonus = (1.2 + (weight as f64).ln() * 0.55).min(2.8);
                push_word(&word, bonus, weight);
            }
        }
        for phrase in extra_phrases {
            push_word(phrase, 2.0, 5);
        }
        for (_, repl, score) in learned_corrections {
            if *score > 0 {
                push_word(repl, 2.6, (*score as u32).saturating_mul(3).max(5));
            }
        }

        let mut index: HashMap<String, Vec<HabitCandidate>> = HashMap::new();
        for (word, (bonus, weight)) in by_word {
            let Some(syllables) = word_primary_syllables(&word) else {
                continue;
            };
            let key = pinyin_key(&syllables);
            index.entry(key).or_default().push(HabitCandidate {
                word,
                syllables,
                bonus,
                weight,
            });
        }
        for list in index.values_mut() {
            list.sort_by(|a, b| {
                b.bonus
                    .total_cmp(&a.bonus)
                    .then_with(|| a.word.cmp(&b.word))
            });
        }
        index
    }

    #[allow(clippy::too_many_arguments)]
    fn refine_han_run(
        &self,
        run: &[char],
        habit_synergy: bool,
        offer_corrections: bool,
        direct_map: &HashMap<&str, (&str, i32)>,
        blocked_pairs: &HashSet<(&str, &str)>,
        habit_by_pinyin: &HashMap<String, Vec<HabitCandidate>>,
        final_chars: &mut Vec<char>,
        pending: &mut Vec<PendingCorrection>,
    ) {
        let mut i = 0usize;
        let n = run.len();
        while i < n {
            let mut matched_len = 0usize;
            for len in (2..=4.min(n - i)).rev() {
                let orig: String = run[i..i + len].iter().collect();
                // 1) 历史语音纠错表直接命中（用户亲手改过）
                if habit_synergy
                    && let Some(&(repl, _)) = direct_map.get(orig.as_str())
                    && repl != orig
                    && !blocked_pairs.contains(&(orig.as_str(), repl))
                {
                    let start = final_chars.len();
                    final_chars.extend(repl.chars());
                    let end = final_chars.len();
                    if offer_corrections {
                        pending.push(PendingCorrection {
                            final_start: start,
                            final_end: end,
                            original: repl.to_owned(),
                            replacement: orig.clone(),
                            syllables: word_primary_syllables(&orig).unwrap_or_default(),
                            is_revert: true,
                            priority: 900,
                        });
                    }
                    matched_len = len;
                    break;
                }

                // 跳过原词本身已是用户高意图习惯词的窗口
                let orig_weight = self.learner.weight(&orig);
                if orig_weight >= 3 || self.learner.has_user_word(&orig) {
                    continue;
                }

                let Some(orig_syls) = word_primary_syllables(&orig) else {
                    continue;
                };
                let py_key = pinyin_key(&orig_syls);
                let prev_word: Option<String> = if i >= 2 {
                    Some(run[i - 2..i].iter().collect())
                } else if i == 1 {
                    Some(run[0..1].iter().collect())
                } else {
                    None
                };
                let prev_ref = prev_word.as_deref();
                let (orig_in_dict, orig_score) = self.voice_word_score(&orig, &orig_syls, prev_ref);

                // 2) 个人习惯同音词比对
                if let Some(candidates) = habit_by_pinyin.get(&py_key)
                    && let Some(best) = candidates.iter().find(|c| {
                        c.word != orig && !blocked_pairs.contains(&(orig.as_str(), c.word.as_str()))
                    })
                {
                    let (_, base_cand_score) =
                        self.voice_word_score(&best.word, &best.syllables, prev_ref);
                    let cand_score = base_cand_score + best.bonus;
                    let margin = if orig_in_dict {
                        AUTO_REPLACE_KNOWN_MARGIN
                    } else {
                        AUTO_REPLACE_OOV_MARGIN
                    };
                    if habit_synergy && cand_score >= orig_score + margin {
                        let start = final_chars.len();
                        final_chars.extend(best.word.chars());
                        let end = final_chars.len();
                        if offer_corrections {
                            pending.push(PendingCorrection {
                                final_start: start,
                                final_end: end,
                                original: best.word.clone(),
                                replacement: orig.clone(),
                                syllables: orig_syls,
                                is_revert: true,
                                priority: 850,
                            });
                        }
                        matched_len = len;
                        break;
                    } else if offer_corrections {
                        let start = final_chars.len();
                        final_chars.extend(orig.chars());
                        let end = final_chars.len();
                        pending.push(PendingCorrection {
                            final_start: start,
                            final_end: end,
                            original: orig,
                            replacement: best.word.clone(),
                            syllables: best.syllables.clone(),
                            is_revert: false,
                            priority: 700 + best.weight.min(100) as i32,
                        });
                        matched_len = len;
                        break;
                    }
                }

                // 3) 若原片段是词库里不存在的 2–3 字可疑生僻组合，为第 3 层找主词库高频同音词
                if offer_corrections && len <= 3 && !orig_in_dict {
                    let patterns: Vec<SyllablePattern<'_>> = orig_syls
                        .iter()
                        .map(|s| SyllablePattern::complete(s))
                        .collect();
                    let mut best_dict: Option<(String, f64)> = None;
                    for dict in self.all_dictionaries() {
                        for hit in dict.lookup_exact(&patterns) {
                            if hit.text == orig
                                || hit.frequency < 1000
                                || blocked_pairs.contains(&(orig.as_str(), hit.text))
                            {
                                continue;
                            }
                            let (_, score) = self.voice_word_score(hit.text, &orig_syls, prev_ref);
                            if score >= orig_score + 1.5
                                && best_dict.as_ref().is_none_or(|(_, s)| score > *s)
                            {
                                best_dict = Some((hit.text.to_owned(), score));
                            }
                        }
                    }
                    if let Some((dict_word, _)) = best_dict {
                        let start = final_chars.len();
                        final_chars.extend(orig.chars());
                        let end = final_chars.len();
                        pending.push(PendingCorrection {
                            final_start: start,
                            final_end: end,
                            original: orig,
                            replacement: dict_word,
                            syllables: orig_syls,
                            is_revert: false,
                            priority: 400,
                        });
                        matched_len = len;
                        break;
                    }
                }
            }
            if matched_len > 0 {
                i += matched_len;
            } else {
                final_chars.push(run[i]);
                i += 1;
            }
        }
    }

    fn voice_word_score(
        &self,
        word: &str,
        syllables: &[String],
        prev: Option<&str>,
    ) -> (bool, f64) {
        let patterns: Vec<SyllablePattern<'_>> = syllables
            .iter()
            .map(|s| SyllablePattern::complete(s))
            .collect();
        let mut dict_freq = 0u32;
        for hit in self.dictionary.lookup_exact(&patterns) {
            if hit.text == word {
                dict_freq = dict_freq.max(hit.frequency);
            }
        }
        let in_common_dict = dict_freq >= COMMON_ORIG_FREQ;
        let lm_score = self
            .language_model
            .log_prob(prev, word)
            .or_else(|| self.language_model.log_prob(None, word))
            .unwrap_or_else(|| {
                if dict_freq > 0 {
                    -10.5 + (dict_freq as f64).ln() * 0.45
                } else {
                    -12.5
                }
            });
        let habit = ranking::weight_bonus(self.learner.weight(word));
        (in_common_dict, lm_score + habit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Learner;
    use qingjian_dictionary::Dictionary;

    struct DummyLearner {
        words: Vec<(String, u32)>,
        user_set: HashSet<String>,
    }

    impl Learner for DummyLearner {
        fn record(&mut self, candidate: &Candidate) {
            if let Some(entry) = self.words.iter_mut().find(|(w, _)| w == &candidate.text) {
                entry.1 += 1;
            } else {
                self.words.push((candidate.text.clone(), 1));
            }
        }

        fn weight(&self, text: &str) -> u32 {
            self.words
                .iter()
                .find(|(w, _)| w == text)
                .map_or(0, |(_, w)| *w)
        }

        fn top_habit_words(&self, limit: usize) -> Vec<(String, u32)> {
            self.words.iter().take(limit).cloned().collect()
        }

        fn has_user_word(&self, text: &str) -> bool {
            self.user_set.contains(text)
        }
    }

    #[test]
    fn voice_synergy_auto_replaces_oov_homophone_and_offers_revert() {
        let dict = Dictionary::parse("青简\tqing jian\t5000\n打字\tda zi\t8000\n").unwrap();
        let learner = DummyLearner {
            words: vec![("青简".to_owned(), 8)],
            user_set: HashSet::from(["青简".to_owned()]),
        };
        let mut engine = Engine::new(dict).with_learner(Box::new(learner));
        let res = engine.refine_and_commit_voice("我用清简打字。", true, true, &[], &[]);
        assert_eq!(res.text, "我用青简打字。");
        assert_eq!(res.corrections.len(), 1);
        assert!(res.corrections[0].is_revert);
        assert_eq!(res.corrections[0].replacement, "清简");
        assert_eq!(res.corrections[0].delete_tail_chars, 5);
        assert_eq!(res.corrections[0].commit_text, "清简打字。");
    }

    #[test]
    fn voice_hotwords_formats_and_filters_by_tokens() {
        let dict = Dictionary::parse("青简\tqing jian\t5000\n").unwrap();
        let learner = DummyLearner {
            words: vec![("青简".to_owned(), 10)],
            user_set: HashSet::from(["青简".to_owned()]),
        };
        let engine = Engine::new(dict).with_learner(Box::new(learner));
        let tokens = HashSet::from(["青".to_owned(), "简".to_owned()]);
        let hw = engine.build_voice_hotwords(&["未收录词".to_owned()], &[], Some(&tokens), 50);
        assert!(hw.contains("青 简 :"), "hw = {hw}");
        assert!(!hw.contains("未 收 录 词"));
    }
}
