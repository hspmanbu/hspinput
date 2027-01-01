//! 语音纠错偏好持久化（`voice-corrections.tsv`）：
//! 记录用户通过第 3 层语音同音候选纠错条手动确认（正分）或撤销自动纠偏（负分）的映射，
//! 同步纳入 WebDAV 习惯备份，实现「纠正一次、双端语音持续记住」。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use qingjian_core::storage::{read_text_lossy, write_atomic_str};

/// 用户目录下的语音纠错偏好文件名。
pub const VOICE_CORRECTIONS_FILE: &str = "voice-corrections.tsv";

/// 单条记录的分数封顶，防止长时间累积溢出或难以逆转。
const MAX_ABS_SCORE: i32 = 20;

/// 最多保存的纠错条目数。
const MAX_ENTRIES: usize = 2000;

/// 语音纠错偏好表：`(原识别词, 目标替换词) -> 净偏好分`。
#[derive(Debug, Clone, Default)]
pub struct VoiceCorrectionStore {
    path: PathBuf,
    scores: BTreeMap<(String, String), i32>,
}

impl VoiceCorrectionStore {
    /// 从目录加载 `voice-corrections.tsv`（文件不存在时返回空表）。
    pub fn open(dir: &Path) -> Self {
        Self::from_path(dir.join(VOICE_CORRECTIONS_FILE))
    }

    /// 从指定文件路径加载。
    pub fn from_path(path: PathBuf) -> Self {
        let mut scores = BTreeMap::new();
        if let Ok(Some(text)) = read_text_lossy(&path) {
            for line in text.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    continue;
                }
                let mut parts = trimmed.split('\t');
                let (Some(orig), Some(repl), Some(raw_score)) =
                    (parts.next(), parts.next(), parts.next())
                else {
                    continue;
                };
                if orig.is_empty() || repl.is_empty() || orig == repl {
                    continue;
                }
                if let Ok(score) = raw_score.trim().parse::<i32>()
                    && score != 0
                {
                    scores.insert(
                        (orig.to_owned(), repl.to_owned()),
                        score.clamp(-MAX_ABS_SCORE, MAX_ABS_SCORE),
                    );
                }
            }
        }
        Self { path, scores }
    }

    /// 导出当前全部 `(original, replacement, score)` 条目，供 `Engine` 语音联动查询。
    pub fn entries(&self) -> Vec<(String, String, i32)> {
        self.scores
            .iter()
            .map(|((orig, repl), &score)| (orig.clone(), repl.clone(), score))
            .collect()
    }

    /// 记录一次语音纠错反馈（用户手动改选 `+2`；撤销自动纠偏 `-3`）并立即原子写盘。
    pub fn record(&mut self, original: &str, replacement: &str, delta: i32) {
        let orig = original.trim();
        let repl = replacement.trim();
        if orig.is_empty() || repl.is_empty() || orig == repl || delta == 0 {
            return;
        }
        let key = (orig.to_owned(), repl.to_owned());
        let next = self
            .scores
            .get(&key)
            .copied()
            .unwrap_or(0)
            .saturating_add(delta)
            .clamp(-MAX_ABS_SCORE, MAX_ABS_SCORE);
        if next == 0 {
            self.scores.remove(&key);
        } else {
            self.scores.insert(key, next);
        }
        if self.scores.len() > MAX_ENTRIES {
            // 超限时裁掉绝对分最小的旧项
            let mut items: Vec<_> = self.scores.iter().map(|(k, &v)| (k.clone(), v)).collect();
            items.sort_by(|a, b| b.1.abs().cmp(&a.1.abs()).then_with(|| a.0.cmp(&b.0)));
            items.truncate(MAX_ENTRIES);
            self.scores = items.into_iter().collect();
        }
        let _ = self.save();
    }

    /// 原子落盘到 TSV 文件。
    pub fn save(&self) -> std::io::Result<()> {
        let mut out = String::from("# original\treplacement\tscore\n");
        for ((orig, repl), score) in &self.scores {
            out.push_str(orig);
            out.push('\t');
            out.push_str(repl);
            out.push('\t');
            out.push_str(&score.to_string());
            out.push('\n');
        }
        write_atomic_str(&self.path, &out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_reverts_and_persists_voice_corrections() {
        let dir = std::env::temp_dir().join(format!("hspinput-vc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut store = VoiceCorrectionStore::open(&dir);
        store.record("清简", "青简", 2);
        store.record("危调", "微调", 2);
        store.record("危调", "微调", -3);

        let reloaded = VoiceCorrectionStore::open(&dir);
        let entries = reloaded.entries();
        assert!(entries.contains(&("清简".to_owned(), "青简".to_owned(), 2)));
        assert!(entries.contains(&("危调".to_owned(), "微调".to_owned(), -1)));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
