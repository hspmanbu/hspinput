/// 用户在状态条或任务栏右键菜单上做的事，UI 线程 / 菜单线程发回 Router。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusEvent {
    /// 点了「中 / 英」格：翻转模式。
    ToggleMode,

    /// 菜单里显式选择了中文或英文模式。
    SetMode { english: bool },

    /// 点了「，。」格或菜单里的「全角标点」：翻转当前模式的全角标点（中英各记一份）。
    TogglePunctuation,

    /// 菜单里点了「悬浮状态条」：翻转显示开关。
    ToggleStatusBar,

    /// 点了「符」格或菜单里的「符号面板…」：打开/收起符号面板。
    OpenSymbolPanel,

    /// 点了「语」话筒格：触发离线语音识别。
    ToggleVoice,

    /// 离线语音识别产出一个完整片段，交由 Router 执行第 2 层习惯纠偏、上屏并按开关弹出第 3 层纠错条。
    VoiceSegment(String),

    /// 用户在 Windows 语音同音纠错条上点击或按数字键 1–5 选中第 `index` 项。
    VoicePickCorrection(usize),

    /// 收起 Windows 语音同音纠错条（Esc、其他物理按键或点击外部）。
    VoiceDismissCorrections,

    /// 菜单里点了「设置…」。
    OpenSettings,

    /// 菜单里点了「旧版设置…」。
    OpenLegacySettings,

    /// 菜单里点了「有新版本，前往下载…」。
    OpenDownload,

    /// 拖动结束，内容左上角的新位置（物理像素）。
    Moved(i32, i32),

    /// 前台窗口切换后宽限期内未收到任何青简 DLL 活跃信号，携带观察到的活跃序号防竞态。
    ForegroundInactive { observed_activity: u64 },
}
