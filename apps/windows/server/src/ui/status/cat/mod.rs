//! KuroCat 风格 2D 桌面打字小猫状态条（`[status_bar] style = "cat"`，默认开启）。
//!
//! - 支持 7 种猫咪品种（黑猫 / 布偶 / 暹罗 / 蓝猫 / 蓝白 / 美短 / 大橘）与 50%–200% 缩放。
//! - 实时按键触发左右区精准落爪、迷你 65% 键盘键帽下沉与青绿灯效、尾巴弹性摆动、连打加速脸红/开心眯眼、
//!   密码框闭眼捂脸隐私保护，以及空闲自动趴睡并停掉定时器（零后台 CPU）。
//! - 实时展示的按键字符**仅驻留内存**，绝不写日志、不落盘、不上传；私密框不显示字符。
//! - 底部集成 5 个紧凑可点击快捷按钮：`[中/英/注] [。/.] [符] [语] [⚙]`。

mod breeds;
mod draw;
mod face;
mod sdf;

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{SetBkMode, TRANSPARENT};
use windows::core::Result;

use qingjian_render::StatusMode;

use self::breeds::BreedPalette;
use self::draw::{draw_scene, key_target};
use self::face::Expression;
use self::sdf::{fill_rrect, fill_stroke_rrect};
use super::placement::StatusAction;
use crate::dispatch::StatusView;
use crate::ui::candidates::theme::Theme;
use crate::ui::candidates::view;
use crate::ui::layered::canvas::Canvas;

/// 打字小猫动画与休眠定时器 ID。
pub(super) const TIMER_ID: usize = 0xCA71;

/// 拍爪回弹间隔（毫秒）。
const PAW_RESET_MS: u32 = 135;

/// 气泡字符停留间隔（毫秒）。
const BUBBLE_CLEAR_MS: u32 = 650;

/// 呼吸/摆尾过渡帧间隔（毫秒），几秒无输入后进入打盹并停掉定时器。
const IDLE_TICK_MS: u32 = 220;

/// 逻辑画布尺寸（96 DPI、100% 大小）。
const BASE_W: f32 = 180.0;
const BASE_H: f32 = 124.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Paw {
    #[default]
    Idle,
    Left,
    Right,
}

/// 纯内存状态，随进程销毁。
#[derive(Debug)]
pub(super) struct CatState {
    pub(super) paw: Paw,
    next_left: bool,
    /// 最近按下的字符（私密框恒为 `None`），定时器到点即清空。
    pub(super) key: Option<char>,
    /// 对应迷你键盘的 `(row, col)` 与目标落爪坐标 `(x, y)`。
    pub(super) key_slot: Option<(u8, u8)>,
    pub(super) target_pos: Option<(f32, f32)>,
    /// 当前是否处于密码/私密输入态（闭眼捂脸）。
    pub(super) private_mode: bool,
    /// 连续高速打字计数（>= 4 触发加速脸红与开心表情）。
    streak: u8,
    last_key_at: Option<Instant>,
    /// 动画阶段：0=刚落爪，1=气泡停留，2..=尾巴舒缓与眨眼，到达上限即入睡停表。
    phase: u8,
    pub(super) sleeping: bool,
}

impl Default for CatState {
    fn default() -> Self {
        Self {
            paw: Paw::Idle,
            next_left: true,
            key: None,
            key_slot: None,
            target_pos: None,
            private_mode: false,
            streak: 0,
            last_key_at: None,
            phase: 0,
            sleeping: false,
        }
    }
}

impl CatState {
    /// 收到一次按键：按真实键位区落爪并更新连打加速表情；私密框不记录字符并触发捂脸。
    pub(super) fn on_key(&mut self, key: Option<char>, private: bool) -> u32 {
        let now = Instant::now();
        if let Some(prev) = self.last_key_at
            && now.duration_since(prev) <= Duration::from_millis(480)
        {
            self.streak = self.streak.saturating_add(1).min(12);
        } else {
            self.streak = 1;
        }
        self.last_key_at = Some(now);
        self.sleeping = false;
        self.private_mode = private;

        if private {
            self.paw = if self.next_left {
                Paw::Left
            } else {
                Paw::Right
            };
            self.next_left = !self.next_left;
            self.key = None;
            self.key_slot = None;
            self.target_pos = None;
        } else if let Some(ch) = key {
            let (is_left, slot, pos) = key_target(ch);
            self.paw = if is_left { Paw::Left } else { Paw::Right };
            self.next_left = !is_left;
            self.key = Some(if ch == ' ' {
                '␣'
            } else {
                ch.to_ascii_uppercase()
            });
            self.key_slot = Some(slot);
            self.target_pos = Some(pos);
        } else {
            self.paw = if self.next_left {
                Paw::Left
            } else {
                Paw::Right
            };
            self.next_left = !self.next_left;
            self.key = None;
            self.key_slot = None;
            self.target_pos = None;
        }
        self.phase = 0;
        PAW_RESET_MS
    }

    /// 定时器推进：先抬爪 → 清气泡 → 舒缓摆尾/眨眼 → 空闲打盹并返回 `None` 彻底停表。
    pub(super) fn on_timer(&mut self) -> Option<u32> {
        match self.phase {
            0 => {
                self.paw = Paw::Idle;
                self.key_slot = None;
                self.target_pos = None;
                if self.key.is_some() {
                    self.phase = 1;
                    Some(BUBBLE_CLEAR_MS.saturating_sub(PAW_RESET_MS))
                } else {
                    self.private_mode = false;
                    self.phase = 2;
                    Some(IDLE_TICK_MS)
                }
            }
            1 => {
                self.key = None;
                self.private_mode = false;
                self.streak = self.streak.saturating_sub(2);
                self.phase = 2;
                Some(IDLE_TICK_MS)
            }
            2..=14 => {
                self.streak = self.streak.saturating_sub(1);
                self.phase += 1;
                Some(IDLE_TICK_MS)
            }
            _ => {
                self.streak = 0;
                self.sleeping = true;
                None
            }
        }
    }

    #[cfg(test)]
    pub(super) fn is_idle(&self) -> bool {
        self.paw == Paw::Idle && self.key.is_none()
    }
}

/// 渲染结果：可直接贴图的预乘 BGRA 画布与内容区内 5 个徽章的点击矩形。
pub(super) struct CatFrame {
    pub(super) canvas: Canvas,
    pub(super) content: (i32, i32),
    pub(super) regions: Vec<(RECT, StatusAction)>,
}

/// 合成一帧 KuroCat 风格 2D 桌面打字小猫。
pub(super) fn render(
    view_data: &StatusView,
    state: &CatState,
    theme: &Theme,
    dpi: u32,
    dark: bool,
) -> Result<CatFrame> {
    let scale =
        (dpi.max(96) as f32 / 96.0) * (f32::from(view_data.cat_size.clamp(50, 200)) / 100.0);
    let w = (BASE_W * scale).ceil() as i32;
    let h = (BASE_H * scale).ceil() as i32;
    let mut canvas = Canvas::new(w, h)?;

    let pal = BreedPalette::for_breed(view_data.cat_breed);
    let s = |v: f32| v * scale;

    let expr = if state.private_mode {
        Expression::Privacy
    } else if state.sleeping {
        Expression::Sleep
    } else if state.streak >= 4 {
        Expression::Happy
    } else if state.phase == 8 {
        Expression::Blink
    } else {
        Expression::Normal
    };

    let blush = if state.streak >= 3 {
        ((f32::from(state.streak) - 2.0) / 6.0).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let gaze_x = match state.paw {
        Paw::Left => -1.0,
        Paw::Right => 1.0,
        Paw::Idle => 0.0,
    };
    let bob_y = if state.sleeping {
        3.2
    } else if state.paw != Paw::Idle {
        1.1
    } else if state.phase % 4 >= 2 {
        -0.8
    } else {
        0.0
    };
    let tail_swing = if state.sleeping {
        -0.4
    } else {
        let angle = f32::from(state.phase) * 0.9 + f32::from(state.streak) * 0.65;
        angle.sin() * (0.65 + blush * 0.45)
    };

    let left_rest = (56.0, 69.0);
    let right_rest = (120.0, 69.0);
    let (left_paw, right_paw) = match state.paw {
        Paw::Idle => (
            (left_rest.0, left_rest.1, false),
            (right_rest.0, right_rest.1, false),
        ),
        Paw::Left => {
            let (tx, ty) = state.target_pos.unwrap_or((64.0, 76.0));
            ((tx, ty, true), (right_rest.0, right_rest.1 - 3.5, false))
        }
        Paw::Right => {
            let (tx, ty) = state.target_pos.unwrap_or((114.0, 76.0));
            ((left_rest.0, left_rest.1 - 3.5, false), (tx, ty, true))
        }
    };

    let pixels = canvas.pixels();
    pixels.fill(0);

    draw_scene(
        pixels,
        w,
        h,
        scale,
        &pal,
        dark,
        expr,
        blush,
        gaze_x,
        bob_y,
        tail_swing,
        left_paw,
        right_paw,
        state.key_slot,
        state.private_mode,
    );

    // 底部 5 个紧凑可点击快捷按钮 `[中/英/注] [。/.] [符] [语] [⚙]`
    let badge_bg = if dark { [32, 46, 54] } else { [255, 255, 255] };
    let badge_border = if dark { [58, 84, 92] } else { [196, 216, 214] };
    let badge_active_bg = [15, 168, 152];
    let badge_recording_bg = [225, 62, 72];
    let bubble_bg = if dark { [28, 38, 46] } else { [255, 255, 255] };
    let bubble_rim = [20, 184, 166];

    let mode_text = match view_data.status {
        StatusMode::Zhuyin => "注".to_owned(),
        _ => view_data.mode.input.clone(),
    };
    let punct_text = if view_data.full_width { "。" } else { "." };
    let voice_active = crate::ui::voice::is_recording();
    let labels: [(String, bool, bool, StatusAction); 5] = [
        (mode_text, true, false, StatusAction::ToggleMode),
        (
            punct_text.to_owned(),
            view_data.full_width,
            false,
            StatusAction::TogglePunctuation,
        ),
        ("符".to_owned(), false, false, StatusAction::OpenSymbolPanel),
        (
            "语".to_owned(),
            false,
            voice_active,
            StatusAction::ToggleVoice,
        ),
        (
            "\u{2699}".to_owned(),
            false,
            false,
            StatusAction::OpenSettings,
        ),
    ];

    let mut regions = Vec::with_capacity(5);
    let badge_w = s(27.0);
    let badge_h = s(19.0);
    let badge_gap = s(5.0);
    let start_x = s(12.5);
    let badge_y = s(96.0);
    for (idx, (_, active, recording, action)) in labels.iter().enumerate() {
        let bx = start_x + idx as f32 * (badge_w + badge_gap);
        let fill = if *recording {
            badge_recording_bg
        } else if *active {
            badge_active_bg
        } else {
            badge_bg
        };
        let border = if *recording || *active {
            fill
        } else {
            badge_border
        };
        fill_stroke_rrect(
            pixels,
            w,
            h,
            bx,
            badge_y,
            badge_w,
            badge_h,
            s(5.5),
            fill,
            border,
            s(0.9),
        );
        regions.push((
            RECT {
                left: bx.floor() as i32,
                top: badge_y.floor() as i32,
                right: (bx + badge_w).ceil() as i32,
                bottom: (badge_y + badge_h).ceil() as i32,
            },
            *action,
        ));
    }

    // 右上角精致按键字母浮泡（非私密且非空时显示）
    let bubble_rect = state.key.map(|_| {
        let bx = s(142.0);
        let by = s(6.0);
        let bw = s(28.0);
        let bh = s(24.0);
        fill_stroke_rrect(
            pixels,
            w,
            h,
            bx,
            by,
            bw,
            bh,
            s(7.0),
            bubble_bg,
            bubble_rim,
            s(1.4),
        );
        RECT {
            left: bx.floor() as i32,
            top: by.floor() as i32,
            right: (bx + bw).ceil() as i32,
            bottom: (by + bh).ceil() as i32,
        }
    });

    // 打盹提示小胶囊
    let sleep_rect = if state.sleeping && bubble_rect.is_none() {
        let sx = s(138.0);
        let sy = s(10.0);
        let sw = s(28.0);
        let sh = s(18.0);
        fill_rrect(pixels, w, h, sx, sy, sw, sh, s(6.0), bubble_bg);
        Some(RECT {
            left: sx.floor() as i32,
            top: sy.floor() as i32,
            right: (sx + sw).ceil() as i32,
            bottom: (sy + sh).ceil() as i32,
        })
    } else {
        None
    };

    // GDI 叠加清晰文字前快照 alpha，写字后再恢复，避免 GDI 清零目标像素 alpha
    let alpha_snapshot: Vec<u8> = pixels.iter().skip(3).step_by(4).copied().collect();
    let dc = canvas.dc();
    unsafe {
        SetBkMode(dc, TRANSPARENT);
    }
    let active_ink = COLORREF(0x00FF_FFFF);
    let normal_ink = if dark {
        COLORREF(0x00E4_F0F2)
    } else {
        COLORREF(0x0024_3634)
    };
    for (idx, (text, active, recording, action)) in labels.iter().enumerate() {
        let rect = regions[idx].0;
        let font = if *action == StatusAction::OpenSettings {
            theme.symbol_font
        } else {
            theme.text_font
        };
        let sz = view::measure(dc, font, text);
        let tx = rect.left + (rect.right - rect.left - sz.cx) / 2;
        let ty = rect.top + (rect.bottom - rect.top - sz.cy) / 2;
        let color = if *active || *recording {
            active_ink
        } else {
            normal_ink
        };
        view::draw_text(dc, font, color, tx, ty, text);
    }
    if let (Some(ch), Some(rect)) = (state.key, bubble_rect) {
        let text = ch.to_string();
        let font = theme.text_font;
        let sz = view::measure(dc, font, &text);
        let tx = rect.left + (rect.right - rect.left - sz.cx) / 2;
        let ty = rect.top + (rect.bottom - rect.top - sz.cy) / 2;
        view::draw_text(dc, font, COLORREF(0x0098_A80F), tx, ty, &text);
    } else if let Some(rect) = sleep_rect {
        let text = "zZ";
        let font = theme.text_font;
        let sz = view::measure(dc, font, text);
        let tx = rect.left + (rect.right - rect.left - sz.cx) / 2;
        let ty = rect.top + (rect.bottom - rect.top - sz.cy) / 2;
        view::draw_text(dc, font, normal_ink, tx, ty, text);
    }

    let pixels = canvas.pixels();
    for (i, a) in alpha_snapshot.into_iter().enumerate() {
        let off = i * 4;
        if pixels[off + 3] == 0 && a > 0 {
            pixels[off + 3] = a;
        }
    }

    Ok(CatFrame {
        canvas,
        content: (w, h),
        regions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_zones_drive_left_right_paws_and_privacy_suppresses_char() {
        let mut state = CatState::default();
        assert!(state.is_idle());
        assert_eq!(state.on_key(Some('a'), false), PAW_RESET_MS);
        assert_eq!(state.paw, Paw::Left);
        assert_eq!(state.key, Some('A'));
        assert_eq!(state.key_slot, Some((1, 0)));

        assert_eq!(state.on_key(Some('p'), false), PAW_RESET_MS);
        assert_eq!(state.paw, Paw::Right);
        assert_eq!(state.key, Some('P'));
        assert_eq!(state.key_slot, Some((0, 9)));

        assert_eq!(state.on_key(Some('x'), true), PAW_RESET_MS);
        assert!(state.private_mode);
        assert_eq!(state.key, None);
        assert_eq!(state.key_slot, None);
    }

    #[test]
    fn idle_timer_eventually_sleeps_and_stops() {
        let mut state = CatState::default();
        state.on_key(Some('h'), false);
        assert!(!state.sleeping);
        let mut ticks = 0;
        while state.on_timer().is_some() {
            ticks += 1;
            assert!(ticks < 30, "timer must terminate to save CPU");
        }
        assert!(state.sleeping);
        assert!(state.is_idle());
    }
}
