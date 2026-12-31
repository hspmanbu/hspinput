//! [`Record`]：线上传的一条内容，及只带 id 与时刻的 [`Stamp`]。id 由内容算出，各端各自复制的同样内容自然是同一条。

mod kind;
mod stamp;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::peers::hex;

pub use kind::RecordKind;
pub use stamp::Stamp;

/// 一条文件记录里的单个文件元数据；文件本体不随同步轮次传输，点击保存时按需流式拉取。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    /// 纯文件名（不含源机目录路径）。
    pub name: String,
    /// 文件字节数。
    pub size: u64,
    /// 文件内容 SHA-256（小写十六进制）；空串表示懒计算/未预填，拉取时跳过哈希预比对。
    #[serde(default)]
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub stamp: Stamp,

    pub kind: RecordKind,

    /// 文字原样；图片与文件为空。
    pub text: String,

    /// 图片文件内容；文字、文件和删除标记为空。
    pub image: Vec<u8>,

    /// 图片扩展名（`png`）；文字与文件为空。
    pub extension: String,

    /// 文件条目列表（多文件复制折在同一条记录内）；非文件为空。
    pub files: Vec<FileEntry>,
}

impl Record {
    pub fn text(text: String, at: i64) -> Self {
        Self {
            stamp: Stamp {
                id: content_id(RecordKind::Text, text.as_bytes()),
                at,
                deleted: false,
                forgotten: false,
            },
            kind: RecordKind::Text,
            text,
            image: Vec::new(),
            extension: String::new(),
            files: Vec::new(),
        }
    }

    pub fn image(image: Vec<u8>, extension: String, at: i64) -> Self {
        Self {
            stamp: Stamp {
                id: content_id(RecordKind::Image, &image),
                at,
                deleted: false,
                forgotten: false,
            },
            kind: RecordKind::Image,
            text: String::new(),
            image,
            extension,
            files: Vec::new(),
        }
    }

    pub fn files(files: Vec<FileEntry>, at: i64) -> Self {
        let meta = serde_json::to_vec(&files).unwrap_or_default();
        Self {
            stamp: Stamp {
                id: content_id(RecordKind::File, &meta),
                at,
                deleted: false,
                forgotten: false,
            },
            kind: RecordKind::File,
            text: String::new(),
            image: Vec::new(),
            extension: String::new(),
            files,
        }
    }

    /// 删除标记：只留 id 和时刻，内容不再传。
    pub fn tombstone(stamp: Stamp, kind: RecordKind) -> Self {
        Self {
            stamp: Stamp {
                deleted: true,
                ..stamp
            },
            kind,
            text: String::new(),
            image: Vec::new(),
            extension: String::new(),
            files: Vec::new(),
        }
    }

    /// 内容和 id 对得上，或者是删除标记。收到别人的内容时要查，id 是合并的依据。
    pub fn is_consistent(&self) -> bool {
        if self.stamp.deleted {
            return self.text.is_empty() && self.image.is_empty() && self.files.is_empty();
        }
        match self.kind {
            RecordKind::Text => self.stamp.id == content_id(self.kind, self.text.as_bytes()),
            RecordKind::Image => self.stamp.id == content_id(self.kind, self.image.as_slice()),
            RecordKind::File => {
                if self.files.is_empty() {
                    return false;
                }
                let meta = serde_json::to_vec(&self.files).unwrap_or_default();
                self.stamp.id == content_id(self.kind, &meta)
            }
        }
    }
}

/// 内容的 id。
pub fn content_id(kind: RecordKind, content: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(match kind {
        RecordKind::Text => b"text\0",
        RecordKind::Image => b"imag\0",
        RecordKind::File => b"file\0",
    });
    hasher.update(content);
    hex(&hasher.finalize()[..16])
}
