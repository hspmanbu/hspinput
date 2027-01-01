//! 交给 UI 线程执行的命令。

use qingjian_platform::protocol::{Frame, ScreenRect};
use qingjian_render::Mode;

use crate::dispatch::{CandidateMenu, KeyHintView, PanelFrame, RenderSettings, StatusView};

/// 交给 UI 线程执行的命令。`Frame` 较大，装箱免得枚举过胖。
pub(super) enum UiCommand {
    /// 把候选窗口摆到组句矩形下方并按帧重绘；带着键位提示就在旁边贴上键盘。
    Show(Box<(Frame, Mode, ScreenRect, Option<KeyHintView>)>),

    /// 收起候选窗口。
    Hide,

    /// 显示 / 更新符号面板；没有光标矩形时摆在鼠标旁。
    PanelShow(Box<(PanelFrame, Option<ScreenRect>)>),

    /// 收起符号面板。
    PanelHide,

    /// 显示 / 更新悬浮状态条。
    StatusShow(Box<StatusView>),

    /// 收起悬浮状态条。
    StatusHide,

    /// 2D 打字小猫按键反馈（仅内存状态；私密框不传字符）。
    CatKey { key: Option<char>, private: bool },

    /// 切换离线语音录音状态并立即刷新状态条/小猫「语」格高亮。
    ToggleVoice,

    /// 将第 2 层纠偏后的语音文本以 Unicode 注入当前焦点窗口。
    CommitVoiceText(String),

    /// 回删刚上屏语音尾部字符并补回替换文本（先卸载数字键钩子防自触发）。
    ReplaceVoiceTail { delete_chars: usize, text: String },

    /// 在光标附近弹出第 3 层语音同音纠错条（方案 B：支持鼠标点击 + 数字键 1–5 选词，Esc/他键自动收起）。
    ShowVoiceCorrections { frame: Box<Frame>, count: usize },

    /// 收起第 3 层语音同音纠错条并卸载键盘钩子。
    HideVoiceCorrections,

    /// 换画法（渲染器 / 字体）。
    Configure(RenderSettings),

    /// 在候选窗口上弹右键菜单。
    Menu(CandidateMenu),

    /// 弹出候选文本编辑框。
    TranslationEditor { offset: usize, current: String },

    /// 收起右键菜单。
    MenuClose,
}
