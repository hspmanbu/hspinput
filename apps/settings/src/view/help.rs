//! 自用分支不展示底部官网「相关支持 / 获取帮助」卡片。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{RenderError, Ui};

use super::Page;
use crate::message::Message;

pub fn help(_ui: &mut Ui<Message>, _page: &Page) -> Result<Vec<NodeId>, RenderError> {
    Ok(Vec::new())
}
