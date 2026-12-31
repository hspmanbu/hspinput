//! [`RecordKind`]：一条内容是文字、图片还是文件（元数据 + 按需流式拉取）。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecordKind {
    Text,
    Image,
    File,
}
