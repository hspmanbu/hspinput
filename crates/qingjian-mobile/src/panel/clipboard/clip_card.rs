//! 剪贴板页的一张卡片。

/// 剪贴板列表单条展示快照。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipCard {
    /// 文字内容（图片条目时为空或占位说明；文件条目时为文件摘要提示）。
    pub text: String,

    /// 若为图片条目则记录本地文件路径。
    pub image_path: Option<String>,

    /// 若为局域网同步来的文件条目则记录 `record_id`，点击卡片直接拉取保存至 `/Download/hspinput`。
    pub file_record_id: Option<String>,
}
