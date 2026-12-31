use serde::{Deserialize, Serialize};

/// 悬浮状态条样式：`classic` 经典胶囊条，`cat` 2D 桌面打字小猫（默认）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StatusBarStyle {
    Classic,
    #[default]
    Cat,
}

impl StatusBarStyle {
    pub const ALL: [Self; 2] = [Self::Classic, Self::Cat];

    pub fn key(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Cat => "cat",
        }
    }
}

/// 2D 打字小猫品种：支持 7 种常见猫咪外观切换。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatBreed {
    /// 黑猫（KuroCat 经典款，默认）
    #[default]
    Black,
    /// 布偶
    Ragdoll,
    /// 暹罗
    Siamese,
    /// 蓝猫
    BritishBlue,
    /// 蓝白
    BlueWhite,
    /// 美短
    AmericanShorthair,
    /// 大橘
    Orange,
}

impl CatBreed {
    pub const ALL: [Self; 7] = [
        Self::Black,
        Self::Ragdoll,
        Self::Siamese,
        Self::BritishBlue,
        Self::BlueWhite,
        Self::AmericanShorthair,
        Self::Orange,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Black => "black",
            Self::Ragdoll => "ragdoll",
            Self::Siamese => "siamese",
            Self::BritishBlue => "british_blue",
            Self::BlueWhite => "blue_white",
            Self::AmericanShorthair => "american_shorthair",
            Self::Orange => "orange",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Black => "黑猫",
            Self::Ragdoll => "布偶",
            Self::Siamese => "暹罗",
            Self::BritishBlue => "蓝猫",
            Self::BlueWhite => "蓝白",
            Self::AmericanShorthair => "美短",
            Self::Orange => "大橘",
        }
    }
}

/// `[status_bar]` 分节：桌面上常驻、可拖动的悬浮状态条（显示当前中 / 英）。
/// 与任务栏的中 / 英指示器（语言栏按钮）并存，各是一条。位置记在这里，重启后回到原处。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StatusBarConfig {
    /// 是否显示悬浮状态条。缺省开。
    pub enabled: bool,

    /// 记住的屏幕横坐标（内容左上角物理像素）；没拖动过为 `None`，首次按屏幕右下角摆放。
    pub x: Option<i32>,

    /// 记住的屏幕纵坐标（内容左上角物理像素）。
    pub y: Option<i32>,

    /// 经典状态条大小（百分比，60–150），见 [`Self::size`]。与候选字号无关。
    pub size: u8,

    /// 状态条样式（`classic` 经典 / `cat` 2D 桌面打字小猫，默认 `cat`）。
    pub style: StatusBarStyle,

    /// 打字小猫整体显示大小（百分比，50–200），默认 100。
    pub cat_size: u8,

    /// 打字小猫品种（黑猫 / 布偶 / 暹罗 / 蓝猫 / 蓝白 / 美短 / 大橘）。
    pub cat_breed: CatBreed,
}

impl Default for StatusBarConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            x: None,
            y: None,
            size: 100,
            style: StatusBarStyle::Cat,
            cat_size: 100,
            cat_breed: CatBreed::Black,
        }
    }
}

impl StatusBarConfig {
    /// 经典状态条缩放倍数，写出范围的收到 60%–150%。
    pub fn size(&self) -> f32 {
        f32::from(self.size.clamp(60, 150)) / 100.0
    }

    /// 打字小猫缩放倍数，写出范围的收到 50%–200%。
    pub fn cat_scale(&self) -> f32 {
        f32::from(self.cat_size.clamp(50, 200)) / 100.0
    }
}
