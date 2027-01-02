//! 九宫格流式查词的收集器：边遍历词库边把命中分成常规词与首音节单字两桶，各自按预选键压到有界大小。

use crate::engine::MAX_CANDIDATES;
use crate::ranking::{
    COMPLETIONS_BEFORE_PREFIXES, EXACT_WHOLE_WORDS_BEFORE_SINGLE_CHARS, PreselectKey,
    SINGLE_CHARS_BEFORE_SPLIT, Scored, WORDS_BEFORE_SINGLE_CHARS,
};

/// 九宫格流式查词单桶压缩阈值：达到该条数即原地按 `PreselectKey` 压回目标容量，
/// 避免单键大前缀（如 `9` 覆盖 `w/x/y/z` 数十万词条）分配数十 MB 临时堆触发 iOS `.appex` Jetsam。
const NINE_KEY_COMPACT_AT: usize = 4096;

/// 九宫格流式查词收集器：按多音节规则边遍历边分流常规词与首音节单字，
/// 并复用同一 `scratch` 缓冲原地预选，扩大常规词保留容量避免中频两字精确词在预选阶段被大量长词挤出。
pub(super) struct NineKeyCollector<'a> {
    scored: Vec<Scored<'a>>,
    singles: Vec<Scored<'a>>,
    scratch: Vec<(PreselectKey, Scored<'a>)>,
    multi_syllable: bool,
    lattice_end: usize,
    scored_keep: usize,
    single_keep: usize,
}

impl<'a> NineKeyCollector<'a> {
    pub(super) fn new(multi_syllable: bool, lattice_end: usize, single_limit: usize) -> Self {
        Self {
            scored: Vec::new(),
            singles: Vec::new(),
            scratch: Vec::new(),
            multi_syllable,
            lattice_end,
            scored_keep: MAX_CANDIDATES.saturating_mul(6),
            single_keep: single_limit.saturating_mul(2),
        }
    }

    pub(super) fn push(&mut self, item: Scored<'a>) {
        if self.multi_syllable
            && item.coverage < self.lattice_end
            && item.hit.text.chars().count() == 1
        {
            self.singles.push(item);
            if self.singles.len() >= NINE_KEY_COMPACT_AT {
                compact_bucket(&mut self.singles, &mut self.scratch, self.single_keep);
            }
        } else {
            self.scored.push(item);
            if self.scored.len() >= NINE_KEY_COMPACT_AT {
                compact_bucket(&mut self.scored, &mut self.scratch, self.scored_keep);
            }
        }
    }

    pub(super) fn finish(mut self) -> (Vec<Scored<'a>>, Vec<Scored<'a>>) {
        if self.scored.len() > self.scored_keep.saturating_mul(2) {
            compact_bucket(&mut self.scored, &mut self.scratch, self.scored_keep);
        }
        if self.singles.len() > self.single_keep.saturating_mul(2) {
            compact_bucket(&mut self.singles, &mut self.scratch, self.single_keep);
        }
        (self.scored, self.singles)
    }
}

fn compact_bucket<'a>(
    items: &mut Vec<Scored<'a>>,
    scratch: &mut Vec<(PreselectKey, Scored<'a>)>,
    keep: usize,
) {
    if items.len() <= keep {
        return;
    }
    scratch.clear();
    scratch.extend(items.drain(..).map(|item| (item.preselect_key(), item)));
    scratch.select_nth_unstable_by(keep, |a, b| b.0.cmp(&a.0));
    scratch.truncate(keep);
    items.extend(scratch.drain(..).map(|(_, item)| item));
}

/// 九宫格多音节候选取舍排布：
/// 1. 精确整词（2–3 字正常全拼词）稳居最前，前缀补全长词（4–5 字预测词）最多前排留 3 条，碎切长词延后；
/// 2. 前 7–8 个词后紧跟首音节常用单字（9 个），确保词库未收录的生僻词首屏就能挑首字组出来；
/// 3. 其余整词、前缀词、剩余单字、碎切词与多余补全长词顺延在后。
pub(super) fn arrange_nine_key<'a>(
    scored: &mut Vec<Scored<'a>>,
    singles: &mut Vec<Scored<'a>>,
    end: usize,
    chosen: impl Fn(&Scored<'_>) -> bool,
) {
    let mut exact_whole = Vec::new();
    let mut guesses = Vec::new();
    let mut prefixes = Vec::new();
    let mut splits = Vec::new();
    for item in scored.drain(..) {
        if item.split {
            splits.push(item);
        } else if item.coverage < end {
            prefixes.push(item);
        } else if item.hit.exact {
            exact_whole.push(item);
        } else {
            guesses.push(item);
        }
    }
    let late_guesses = guesses.split_off(guesses.len().min(COMPLETIONS_BEFORE_PREFIXES));
    let mut words = Vec::with_capacity(exact_whole.len() + guesses.len() + prefixes.len());
    words.extend(exact_whole);
    words.extend(guesses);
    words.extend(prefixes);

    let mut budget = WORDS_BEFORE_SINGLE_CHARS;
    let mut placed = 0usize;
    let (mut front, rest): (Vec<_>, Vec<_>) = words.into_iter().partition(|item| {
        let kept = chosen(item);
        let exact_homophone = !item.split
            && !item.is_demoted_secondary()
            && !item.altered()
            && item.coverage >= end
            && item.hit.exact
            && item.full_last;
        let fits = kept
            || budget > 0
            || (placed < EXACT_WHOLE_WORDS_BEFORE_SINGLE_CHARS && exact_homophone);
        if !kept {
            budget = budget.saturating_sub(1);
        }
        placed += usize::from(fits);
        fits
    });

    let more_singles = singles.split_off(singles.len().min(SINGLE_CHARS_BEFORE_SPLIT));
    scored.append(&mut front);
    scored.append(singles);
    scored.extend(rest);
    scored.extend(more_singles);
    scored.extend(splits);
    scored.extend(late_guesses);
}
