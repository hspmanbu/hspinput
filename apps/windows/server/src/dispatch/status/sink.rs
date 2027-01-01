use qingjian_platform::protocol::Frame;

use super::{IndicatorMenu, StatusView};

/// 状态条输出端。Router 在工人线程上调，窗口在 UI 线程上，故要 `Send`。
pub trait StatusSink: Send {
    fn show_status(&self, view: StatusView);

    fn hide_status(&self);

    /// 记录一次来自前台青简 DLL 的活跃信号（单调递增序号）；UI 线程据此判断切窗后新前台是否仍在用青简。
    fn note_ime_activity(&self, _seq: u64) {}

    /// 弹出任务栏「中 / 英」图标右键菜单（在 Server 进程的独立线程里跑，不阻塞工人线程与主 UI 线程）。
    fn show_indicator_menu(&self, _menu: IndicatorMenu) {}

    /// 起设置程序（任务栏图标右键菜单用；悬浮条上的齿轮在 UI 线程直接起）。
    fn open_settings(&self) {}

    /// 起旧版设置程序（右键菜单的「旧版设置」）。
    fn open_legacy_settings(&self) {}

    /// 触发离线语音识别（状态条话筒格 / 快捷键）。
    fn toggle_voice(&self) {}

    /// 将语音识别纠偏后的文本注入当前焦点应用。
    fn commit_voice_text(&self, _text: String) {}

    /// 回删刚上屏语音尾部 `delete_chars` 个字符并补回替换文本。
    fn replace_voice_tail(&self, _delete_chars: usize, _text: String) {}

    /// 在光标处弹出第 3 层语音同音纠错条（支持鼠标点击 + 数字键 1–5）。
    fn show_voice_corrections(&self, _frame: Frame, _count: usize) {}

    /// 收起第 3 层语音同音纠错条并解除数字键监听。
    fn hide_voice_corrections(&self) {}

    /// 通知 2D 打字小猫发生了一次真实按键（仅内存展示，不落盘不上传；私密框不传具体字符）。
    fn note_cat_key(&self, _key: Option<char>, _private: bool) {}

    /// 打开设置的「关于」页下载更新（右键菜单的「有新版本」）。
    fn open_download(&self) {}
}

/// 不画状态条的空实现。
pub struct NoopStatusSink;

impl StatusSink for NoopStatusSink {
    fn show_status(&self, _view: StatusView) {}

    fn hide_status(&self) {}
}
