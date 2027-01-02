//! 候选流式续载：引擎给的候选整份留着，界面初始只画前 [`MAX_CANDIDATES`] 条，
//! 顶部横滑或展开网格纵滑接近尾部时自动无缝续载下一批，不再需要手动点击「上一批 / 下一批」翻页。

use qingjian_core::{Candidate, CandidateList};

use crate::session::CandidateBatch;
use crate::session::input::{InputSession, MAX_CANDIDATES};

impl InputSession {
    /// 当前展示列表中第 `index` 个候选在整份候选里的下标（流式追加模式下始终一一对应）。
    pub(in crate::session::input) fn raw_index(&self, index: usize) -> usize {
        index
    }

    /// 第 `index` 个候选。
    pub(in crate::session::input) fn shown_candidate(&self, index: usize) -> Option<&Candidate> {
        self.raw_candidates.items.get(self.raw_index(index))
    }

    /// 是否还有尚未展示给界面的后续候选。
    pub fn has_more_candidates(&self) -> bool {
        self.shown_limit < self.raw_candidates.items.len()
    }

    /// 无缝续载下一批 [`MAX_CANDIDATES`] 条候选并按需补齐译文标注；已全部加载时返回 `false`。
    pub fn load_more_candidates(&mut self) -> bool {
        let total = self.raw_candidates.items.len();
        if self.shown_limit >= total {
            return false;
        }
        let next = self.shown_limit.saturating_add(MAX_CANDIDATES).min(total);
        self.show_up_to(next);
        true
    }

    /// 展开网格不再展示底部分批翻页栏（改为无限顺滑续载）。
    pub fn candidate_batch(&self) -> Option<CandidateBatch> {
        None
    }

    /// 兼容调用入口：向前即流式续载下一批。
    pub fn turn_candidate_batch(&mut self, forward: bool) -> bool {
        if forward {
            self.load_more_candidates()
        } else {
            false
        }
    }

    /// 收起候选网格时收缩展示窗口回首批 [`MAX_CANDIDATES`] 条，保持下次渲染轻量。
    pub fn reset_candidate_batch(&mut self) -> bool {
        if self.shown_limit > MAX_CANDIDATES {
            self.show_up_to(MAX_CANDIDATES);
            true
        } else {
            false
        }
    }

    /// 展示前 `limit` 条候选：对新露出的区间补标一次译文并重建展示列表。
    pub(in crate::session::input) fn show_up_to(&mut self, limit: usize) {
        let items = &mut self.raw_candidates.items;
        let end = items.len().min(limit.max(MAX_CANDIDATES));
        self.shown_limit = end;
        self.last_noted_indices.clear();
        // 每条只标一次：再标会把已转成繁体的注释再转一遍
        if end > self.annotated {
            let rest = items.split_off(end);
            let mut fresh = CandidateList {
                items: items.split_off(self.annotated),
            };
            self.engine.annotate(&mut fresh);
            items.append(&mut fresh.items);
            items.extend(rest);
            self.annotated = end;
        }
        self.rebuild_display_candidates();
    }
}

#[cfg(test)]
mod tests {
    use qingjian_core::Engine;
    use qingjian_dictionary::Dictionary;

    use super::*;

    #[test]
    fn streaming_load_more_keeps_first_candidate_metadata_intact() {
        let lines: String = (0..130u32)
            .map(|i| {
                let ch = char::from_u32(0x4E00 + i).unwrap();
                format!("{ch}\tbi\t{}\n", 200 - i)
            })
            .collect();
        let mut session = InputSession::new(Engine::new(Dictionary::parse(&lines).unwrap()));
        let _ = session.push_letter('b', false);
        let _ = session.push_letter('i', false);
        session.sentence_at = Some(1);
        let cloud = Some(("删除", "不再推荐"));
        assert_eq!(session.candidate_action_label(1), cloud);
        assert!(session.load_more_candidates());
        assert_eq!(session.candidate_action_label(1), cloud);
        assert_eq!(session.candidates().len(), 120);
    }
}
