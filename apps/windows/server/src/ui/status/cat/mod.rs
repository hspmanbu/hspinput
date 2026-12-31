//! KuroCat 风格 2D 桌面打字小猫状态条（`[status_bar] style = "cat"`，默认开启）。
//!
//! - 支持 7 种猫咪品种（黑猫 / 布偶 / 暹罗 / 蓝猫 / 蓝白 / 美短 / 大橘）与 50%–200% 缩放。
//! - 30 FPS 丝滑时间插值：左右区弹性弧线落爪、耳尖轻抖与微微偏头、迷你 65% 机械键盘键帽下沉与青绿涟漪光环、
//!   **多颗按键字母气泡从键帽平滑上升并逐渐淡出消失**、连续打字脸红眯眼、密码框闭眼捂脸。
//! - 静置约 **25 秒** 无输入后才会柔和入睡并停掉定时器（既不过早犯困，又在长时待机时保持零后台 CPU）。
//! - 底部集成 5 个紧凑可点击快捷按钮：`[中/英/注] [。/.] [符] [语] [⚙]`。

mod breeds;
mod draw;
mod face;
mod glyph;
mod key_hook;
mod sdf;

pub(in crate::ui) use self::key_hook::WM_CAT_VK;
pub(super) use self::key_hook::{CatKeyHook, vk_to_label};

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{SetBkMode, TRANSPARENT};
use windows::core::Result;

use qingjian_render::StatusMode;

use self::breeds::BreedPalette;
use self::draw::{ScenePose, draw_scene, key_target};
use self::face::Expression;
use self::glyph::{draw_floating_key, draw_sleep_zzz};
use self::sdf::fill_stroke_rrect;
use super::placement::StatusAction;
use crate::dispatch::StatusView;
use crate::ui::candidates::theme::Theme;
use crate::ui::candidates::view;
use crate::ui::layered::canvas::Canvas;

/// 打字小猫动画与休眠定时器 ID。
pub(super) const TIMER_ID: usize = 0xCA71;

/// 活跃动效帧间隔（~30 FPS，驱动落爪弹性曲线、字母上升渐隐与键盘涟漪）。
const ACTIVE_TICK_MS: u32 = 33;

/// 清醒待机呼吸/眨眼帧间隔（低功耗，缓慢呼吸与自然眨眼）。
const AWAKE_IDLE_TICK_MS: u32 = 250;

/// 单次落爪弹跳总时长（毫秒）。
const PAW_ANIM_MS: u64 = 190;

/// 按键涟漪扩散总时长（毫秒）。
const RIPPLE_MS: u64 = 240;

/// 字母气泡从按键位置上升并完全渐隐消失的总时长（毫秒）。
const FLOAT_LIFE_MS: u64 = 860;

/// 空闲多久无输入后才进入睡眠状态并停掉定时器（25 秒）。
const SLEEP_AFTER_MS: u64 = 25_000;

/// 最多同时漂浮的字母气泡数量。
const MAX_FLOATING_KEYS: usize = 6;

/// 逻辑画布尺寸（96 DPI、100% 大小；顶部多留 8pt 给上升渐隐字母）。
const BASE_W: f32 = 180.0;
const BASE_H: f32 = 132.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Paw {
    #[default]
    Idle,
    Left,
    Right,
}

/// 一颗正在从键盘上方飘升并逐渐淡出的按键气泡粒子（纯内存，不落盘）。
#[derive(Debug, Clone)]
pub(super) struct FloatingKey {
    pub(super) label: String,
    pub(super) origin_x: f32,
    pub(super) origin_y: f32,
    pub(super) drift_x: f32,
    pub(super) spawned_at: Instant,
}

/// 纯内存状态，随进程销毁。
#[derive(Debug)]
pub(super) struct CatState {
    pub(super) paw: Paw,
    next_left: bool,
    /// 最近按下的按键标签（私密框恒为 `None`）。
    pub(super) key: Option<String>,
    /// 对应迷你键盘的 `(row, col)` 与目标落爪坐标 `(x, y)`。
    pub(super) key_slot: Option<(u8, u8)>,
    pub(super) target_pos: Option<(f32, f32)>,
    /// 正在上升渐隐的字母粒子队列。
    pub(super) floats: Vec<FloatingKey>,
    float_seq: u32,
    /// 当前是否处于密码/私密输入态（闭眼捂脸）。
    pub(super) private_mode: bool,
    /// 连续高速打字计数（>= 4 触发加速脸红与开心表情）。
    streak: u8,
    last_key_at: Option<Instant>,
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
            floats: Vec::new(),
            float_seq: 0,
            private_mode: false,
            streak: 0,
            last_key_at: None,
            sleeping: false,
        }
    }
}

impl CatState {
    /// 收到一次按键：按真实键位区落爪、生成上升渐隐按键气泡并更新连打加速表情；私密框不记录字符并捂脸。
    pub(super) fn on_key(&mut self, key: Option<char>, private: bool) -> u32 {
        let label = key.map(|ch| {
            if ch == ' ' {
                "␣".to_owned()
            } else {
                ch.to_ascii_uppercase().to_string()
            }
        });
        self.on_key_label_at(label.as_deref(), private, Instant::now())
    }

    /// 收到一次全局钩子按键标签（中/英/空格/功能键全覆盖）。
    pub(super) fn on_key_label(&mut self, label: Option<&str>, private: bool) -> u32 {
        self.on_key_label_at(label, private, Instant::now())
    }

    fn on_key_label_at(&mut self, label: Option<&str>, private: bool, now: Instant) -> u32 {
        if let Some(prev) = self.last_key_at
            && now.duration_since(prev) <= Duration::from_millis(520)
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
            self.floats.clear();
        } else if let Some(lbl) = label {
            let (is_left, slot, pos) = key_target(lbl, self.next_left);
            self.paw = if is_left { Paw::Left } else { Paw::Right };
            self.next_left = !is_left;
            self.key = Some(lbl.to_owned());
            self.key_slot = Some(slot);
            self.target_pos = Some(pos);
            self.spawn_float(lbl, pos, now);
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
        ACTIVE_TICK_MS
    }

    fn spawn_float(&mut self, label: &str, pos: (f32, f32), now: Instant) {
        self.floats
            .retain(|f| now.duration_since(f.spawned_at).as_millis() < u128::from(FLOAT_LIFE_MS));
        if self.floats.len() >= MAX_FLOATING_KEYS {
            self.floats.remove(0);
        }
        self.float_seq = self.float_seq.wrapping_add(1);
        let sway = match self.float_seq % 4 {
            0 => -7.5,
            1 => 6.5,
            2 => -3.5,
            _ => 9.0,
        };
        // 气泡在键盘上方偏左右两侧错落升起，避免遮挡猫咪眼睛
        let origin_x = if pos.0 < 88.0 {
            (pos.0 - 10.0).clamp(24.0, 56.0)
        } else {
            (pos.0 + 10.0).clamp(124.0, 156.0)
        };
        self.floats.push(FloatingKey {
            label: label.to_owned(),
            origin_x,
            origin_y: 66.0,
            drift_x: sway,
            spawned_at: now,
        });
    }

    /// 定时器推进：活跃期 30 FPS 丝滑推进落爪/涟漪/上升渐隐字母，之后转为低频清醒呼吸，满 25 秒才入睡停表。
    pub(super) fn on_timer(&mut self) -> Option<u32> {
        self.on_timer_at(Instant::now())
    }

    fn on_timer_at(&mut self, now: Instant) -> Option<u32> {
        let Some(last) = self.last_key_at else {
            self.sleeping = true;
            return None;
        };
        let elapsed_ms = now.duration_since(last).as_millis() as u64;

        self.floats
            .retain(|f| now.duration_since(f.spawned_at).as_millis() < u128::from(FLOAT_LIFE_MS));

        if elapsed_ms >= PAW_ANIM_MS {
            self.paw = Paw::Idle;
            self.key_slot = None;
        }
        if elapsed_ms >= RIPPLE_MS {
            self.target_pos = None;
        }
        if elapsed_ms >= FLOAT_LIFE_MS {
            self.key = None;
        }
        if elapsed_ms >= 900 {
            self.private_mode = false;
        }
        if elapsed_ms >= 1_500 {
            self.streak = self.streak.saturating_sub(1);
        }

        if elapsed_ms >= SLEEP_AFTER_MS {
            self.streak = 0;
            self.floats.clear();
            self.sleeping = true;
            return None;
        }

        let animating = self.paw != Paw::Idle
            || !self.floats.is_empty()
            || self.target_pos.is_some()
            || self.private_mode;
        if animating {
            Some(ACTIVE_TICK_MS)
        } else {
            Some(AWAKE_IDLE_TICK_MS)
        }
    }

    #[cfg(test)]
    pub(super) fn is_idle(&self) -> bool {
        self.paw == Paw::Idle && self.key.is_none() && self.floats.is_empty()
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
    let now = Instant::now();
    let scale =
        (dpi.max(96) as f32 / 96.0) * (f32::from(view_data.cat_size.clamp(50, 200)) / 100.0);
    let w = (BASE_W * scale).ceil() as i32;
    let h = (BASE_H * scale).ceil() as i32;
    let mut canvas = Canvas::new(w, h)?;

    let pal = BreedPalette::for_breed(view_data.cat_breed);
    let s = |v: f32| v * scale;

    let elapsed_ms = state
        .last_key_at
        .map_or(SLEEP_AFTER_MS, |t| now.duration_since(t).as_millis() as u64);
    let elapsed_s = elapsed_ms as f32 / 1000.0;

    // 落爪弹性曲线：0..0.32 快速下砸，0.32..1.0 柔和回弹
    let paw_k = if state.paw != Paw::Idle && elapsed_ms < PAW_ANIM_MS {
        let u = elapsed_ms as f32 / PAW_ANIM_MS as f32;
        if u < 0.32 {
            let t = u / 0.32;
            1.0 - (1.0 - t) * (1.0 - t)
        } else {
            let t = (u - 0.32) / 0.68;
            (1.0 - t * t * (3.0 - 2.0 * t)).max(0.0)
        }
    } else {
        0.0
    };

    // 每 ~4.2 秒自然眨眼一次（持续 150ms）
    let blink_cycle = elapsed_ms % 4_200;
    let blinking = !state.sleeping && elapsed_ms > 900 && blink_cycle < 150;

    let expr = if state.private_mode {
        Expression::Privacy
    } else if state.sleeping {
        Expression::Sleep
    } else if state.streak >= 4 {
        Expression::Happy
    } else if blinking {
        Expression::Blink
    } else {
        Expression::Normal
    };

    let blush = if state.streak >= 3 {
        ((f32::from(state.streak) - 2.0) / 6.0).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let side_dir = match state.paw {
        Paw::Left => -1.0_f32,
        Paw::Right => 1.0_f32,
        Paw::Idle => 0.0_f32,
    };
    let gaze_x = side_dir * (0.4 + 0.6 * paw_k);
    let head_dx = side_dir * 2.3 * paw_k;
    let ear_l_twitch = if state.paw == Paw::Left { paw_k } else { 0.0 };
    let ear_r_twitch = if state.paw == Paw::Right { paw_k } else { 0.0 };

    // 连续呼吸 + 拍击轻点点头
    let breath = (elapsed_s * 2.2).sin();
    let bob_y = if state.sleeping {
        3.2
    } else {
        breath * 1.1 + paw_k * 1.7
    };
    let tail_swing = if state.sleeping {
        -0.45
    } else {
        let freq = 2.6 + blush * 2.4;
        (elapsed_s * freq).sin() * (0.68 + blush * 0.42)
    };

    let left_rest = (56.0, 69.0);
    let right_rest = (120.0, 69.0);
    let lerp_paw = |rest: (f32, f32), target: (f32, f32), k: f32| -> (f32, f32, f32) {
        let x = rest.0 + (target.0 - rest.0) * k;
        // 加一点抛物线抬弧，让落爪更有敲击弹性
        let arc = (k * std::f32::consts::PI).sin() * -3.0;
        let y = rest.1 + (target.1 - rest.1) * k + arc;
        (x, y, k)
    };
    let (left_paw, right_paw) = match state.paw {
        Paw::Left => {
            let t = state.target_pos.unwrap_or((64.0, 77.0));
            (
                lerp_paw(left_rest, t, paw_k),
                (right_rest.0, right_rest.1, 0.0),
            )
        }
        Paw::Right => {
            let t = state.target_pos.unwrap_or((114.0, 77.0));
            (
                (left_rest.0, left_rest.1, 0.0),
                lerp_paw(right_rest, t, paw_k),
            )
        }
        Paw::Idle => (
            (left_rest.0, left_rest.1 + breath * 0.35, 0.0),
            (right_rest.0, right_rest.1 + breath * 0.35, 0.0),
        ),
    };

    let key_ripple = state.target_pos.and_then(|pos| {
        if elapsed_ms < RIPPLE_MS {
            Some((pos, elapsed_ms as f32 / RIPPLE_MS as f32))
        } else {
            None
        }
    });

    let pose = ScenePose {
        expr,
        blush_strength: blush,
        gaze_x,
        head_dx,
        bob_y,
        ear_l_twitch,
        ear_r_twitch,
        tail_swing,
        left_paw,
        right_paw,
        active_key: if paw_k > 0.25 { state.key_slot } else { None },
        key_ripple,
        privacy_cover: state.private_mode,
    };

    let pixels = canvas.pixels();
    draw_scene(pixels, w, h, scale, &pal, dark, &pose);

    // 绘制正在平滑上升并逐渐淡出消失的字母气泡
    for fl in &state.floats {
        let age = now.duration_since(fl.spawned_at).as_millis() as f32;
        let t = (age / FLOAT_LIFE_MS as f32).clamp(0.0, 1.0);
        if t >= 1.0 {
            continue;
        }
        // ease-out-cubic 平滑上升 40pt
        let ease = 1.0 - (1.0 - t).powi(3);
        let cx = fl.origin_x + fl.drift_x * ease;
        let cy = fl.origin_y - 40.0 * ease;
        // 前 14% 快速弹入（0.72 -> 1.06 -> 1.0），后 70% 缓慢透明消失
        let pop_scale = if t < 0.14 {
            let u = t / 0.14;
            0.72 + 0.34 * u
        } else if t < 0.28 {
            let u = (t - 0.14) / 0.14;
            1.06 - 0.06 * u
        } else {
            1.0 - (t - 0.28) * 0.14
        };
        let alpha = if t < 0.12 {
            t / 0.12
        } else {
            ((1.0 - t) / 0.88).powf(1.35)
        };
        draw_floating_key(
            pixels, w, h, scale, cx, cy, &fl.label, pop_scale, alpha, dark,
        );
    }

    if state.sleeping && state.floats.is_empty() {
        draw_sleep_zzz(pixels, w, h, scale, dark);
    }

    // 底部 5 个紧凑可点击徽章（保留全部现有中英文/全半角/符号/语音/设置快捷操作）
    let mode_text = match view_data.status {
        StatusMode::Zhuyin => "注".to_owned(),
        _ => view_data.mode.input.clone(),
    };
    let punct_text = if view_data.full_width { "。" } else { "." };
    let voice_recording = crate::ui::voice::is_recording();
    let voice_text = if voice_recording { "录" } else { "语" };
    let badge_bg = if dark { [32, 52, 58] } else { [255, 255, 255] };
    let badge_active = [15, 168, 152];
    let badge_rec = [228, 76, 76];
    let badge_rim = if dark { [58, 96, 94] } else { [186, 214, 210] };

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
            voice_text.to_owned(),
            false,
            voice_recording,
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
    let badge_y = s(106.5);
    let badge_h = s(18.5);
    let total_w = s(156.0);
    let gap = s(3.5);
    let badge_w = (total_w - gap * 4.0) / 5.0;
    let start_x = s(12.0);
    for (idx, (_, active, recording, action)) in labels.iter().enumerate() {
        let bx = start_x + idx as f32 * (badge_w + gap);
        let fill = if *recording {
            badge_rec
        } else if *active {
            badge_active
        } else {
            badge_bg
        };
        let border = if *recording {
            badge_rec
        } else if *active {
            badge_active
        } else {
            badge_rim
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

    // GDI 叠加底部 5 枚按钮清晰文字前快照 alpha，写字后再恢复，避免 GDI 清零目标像素 alpha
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
    fn key_zones_drive_paws_and_spawn_floating_keys_with_privacy_guard() {
        let t0 = Instant::now();
        let mut state = CatState::default();
        assert!(state.is_idle());
        assert_eq!(state.on_key_label_at(Some("A"), false, t0), ACTIVE_TICK_MS);
        assert_eq!(state.paw, Paw::Left);
        assert_eq!(state.key.as_deref(), Some("A"));
        assert_eq!(state.key_slot, Some((1, 0)));
        assert_eq!(state.floats.len(), 1);

        assert_eq!(
            state.on_key_label_at(Some("P"), false, t0 + Duration::from_millis(80)),
            ACTIVE_TICK_MS
        );
        assert_eq!(state.paw, Paw::Right);
        assert_eq!(state.key.as_deref(), Some("P"));
        assert_eq!(state.key_slot, Some((0, 9)));
        assert_eq!(state.floats.len(), 2);

        // 连续多次空格每次都能触发交替拍爪与气泡
        assert_eq!(
            state.on_key_label_at(Some("␣"), false, t0 + Duration::from_millis(120)),
            ACTIVE_TICK_MS
        );
        let paw1 = state.paw;
        assert_eq!(
            state.on_key_label_at(Some("␣"), false, t0 + Duration::from_millis(160)),
            ACTIVE_TICK_MS
        );
        assert_ne!(state.paw, paw1);
        assert_eq!(state.floats.len(), 4);

        assert_eq!(
            state.on_key_label_at(Some("X"), true, t0 + Duration::from_millis(200)),
            ACTIVE_TICK_MS
        );
        assert!(state.private_mode);
        assert_eq!(state.key, None);
        assert_eq!(state.key_slot, None);
        assert!(state.floats.is_empty());
    }

    #[test]
    fn stays_awake_for_long_idle_then_sleeps_after_25_seconds() {
        let t0 = Instant::now();
        let mut state = CatState::default();
        state.on_key_label_at(Some("H"), false, t0);
        // 300ms 时漂浮字母仍在上升淡出，保持 30 FPS
        assert_eq!(
            state.on_timer_at(t0 + Duration::from_millis(300)),
            Some(ACTIVE_TICK_MS)
        );
        assert_eq!(state.paw, Paw::Idle);
        assert_eq!(state.floats.len(), 1);
        assert!(!state.sleeping);

        // 5 秒后字母已淡出消失，但小猫仍保持清醒呼吸（不提前打盹）
        assert_eq!(
            state.on_timer_at(t0 + Duration::from_secs(5)),
            Some(AWAKE_IDLE_TICK_MS)
        );
        assert!(state.is_idle());
        assert!(!state.sleeping);

        // 20 秒仍清醒
        assert_eq!(
            state.on_timer_at(t0 + Duration::from_secs(20)),
            Some(AWAKE_IDLE_TICK_MS)
        );
        assert!(!state.sleeping);

        // 满 25 秒才柔和入睡并停掉定时器（零 CPU）
        assert_eq!(state.on_timer_at(t0 + Duration::from_secs(25)), None);
        assert!(state.sleeping);
    }
}
