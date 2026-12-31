//! 剪贴板历史里的一条：文字、图片或远端文件（元数据 + 按需流式拉取）。

use serde::{Deserialize, Serialize};

/// 远端同步过来的单个文件元数据；多文件复制折在同一条 [`ClipboardEntry`] 里。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardFileEntry {
    pub name: String,
    pub size: u64,
    #[serde(default)]
    pub sha256: String,
    /// 已保存到本机的路径（未保存为 `None`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardEntry {
    /// 复制的文字，原样（图片条目为空；文件条目为展示摘要）。
    #[serde(default)]
    pub text: String,

    /// 图片在 `clipboard-images/` 里的文件名；文字和文件条目为 `None`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,

    /// 远端文件列表（非文件条目为空）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<ClipboardFileEntry>,

    /// 文件记录所属同步记录 ID。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record_id: Option<String>,

    /// 文件记录的来源设备 ID（用于点击保存时定向流式拉取）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_peer: Option<String>,

    /// 最近一次复制的 Unix 秒。
    pub at: i64,
}

impl ClipboardEntry {
    pub fn is_image(&self) -> bool {
        self.image.is_some()
    }

    pub fn is_files(&self) -> bool {
        !self.files.is_empty()
    }
}
