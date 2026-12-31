//! 2D 桌面打字小猫状态条（`[status_bar] style = "cat"`）。
//!
//! - 空闲时零定时器、零 CPU 占用；仅在按键触发时启动一次性 `SetTimer`，拍爪 160 ms 回弹、字母气泡 650 ms 自动消失。
//! - 实时展示按下的 ASCII 字符**仅驻留内存**，绝不写日志、不落盘、不上传；私密框 / 密码框只拍爪不展示字符。
//! - 底部集成 5 个紧凑可点击徽章：`[中/英/注] [。/.] [符] [语] [⚙]`，整只小猫可拖动并记忆位置。

use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{SetBkMode, TRANSPARENT};
use windows::core::Result;

use qingjian_render::StatusMode;

use super::placement::StatusAction;
use crate::dispatch::StatusView;
use crate::ui::candidates::theme::Theme;
use crate::ui::candidates::view;
use crate::ui::layered::canvas::Canvas;

/// 打字小猫动画与气泡自动收起定时器 ID。
pub(super) const TIMER_ID: usize = 0xCA71;

/// 拍爪回弹间隔（毫秒）。
const PAW_RESET_MS: u32 = 160;

/// 气泡字符停留间隔（毫秒）。
const BUBBLE_CLEAR_MS: u32 = 650;

/// 逻辑画布尺寸（96 DPI、100% 大小）。
const BASE_W: f32 = 148.0;
const BASE_H: f32 = 96.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Paw {
    #[default]
    Idle,
    Left,
    Right,
}

/// 纯内存状态，随进程销毁。
#[derive(Debug, Default)]
pub(super) struct CatState {
    pub(super) paw: Paw,
    next_left: bool,
    /// 最近按下的字符（私密框恒为 `None`），定时器到点即清空。
    pub(super) key: Option<char>,
    pub(super) phase_bubble_only: bool,
}

impl CatState {
    /// 收到一次按键：交替拍爪；非私密框且有可见 ASCII 字符时更新气泡。
    /// 返回本次需要设置的定时器间隔（毫秒）。
    pub(super) fn on_key(&mut self, key: Option<char>, private: bool) -> u32 {
        self.paw = if self.next_left {
            Paw::Left
        } else {
            Paw::Right
        };
        self.next_left = !self.next_left;
        self.key = if private {
            None
        } else {
            key.map(|c| {
                if c == ' ' {
                    '␣'
                } else {
                    c.to_ascii_uppercase()
                }
            })
        };
        self.phase_bubble_only = false;
        PAW_RESET_MS
    }

    /// 定时器回调：先抬起猫爪；若气泡还在显示则续订一次定时器等待清空。
    /// 返回 `Some(ms)` 表示还要继续定时，`None` 表示已完全回到空闲态（可 KillTimer）。
    pub(super) fn on_timer(&mut self) -> Option<u32> {
        if !self.phase_bubble_only {
            self.paw = Paw::Idle;
            if self.key.is_some() {
                self.phase_bubble_only = true;
                return Some(BUBBLE_CLEAR_MS.saturating_sub(PAW_RESET_MS));
            }
            return None;
        }
        self.key = None;
        self.phase_bubble_only = false;
        None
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

/// 合成一帧 2D 桌面打字小猫。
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

    // 配色：浅色奶白猫 + 青绿桌面（呼应 H输入 品牌色），深色柔和暖灰猫 + 深青桌面。
    let fur = if dark {
        [218, 224, 228]
    } else {
        [255, 252, 246]
    };
    let outline = if dark { [22, 32, 38] } else { [40, 56, 54] };
    let ear_inner = [244, 168, 178];
    let cheek = [248, 176, 186];
    let desk_top = if dark { [15, 72, 68] } else { [20, 148, 136] };
    let desk_edge = if dark { [10, 48, 46] } else { [12, 102, 95] };
    let kb_bg = if dark { [30, 42, 46] } else { [238, 244, 243] };
    let kb_key = if dark { [58, 74, 78] } else { [204, 219, 217] };
    let bubble_bg = if dark { [32, 44, 48] } else { [255, 255, 255] };
    let badge_bg = if dark { [20, 56, 54] } else { [255, 255, 255] };
    let badge_active_bg = [20, 184, 166];

    let pixels = canvas.pixels();
    pixels.fill(0);

    let s = |v: f32| v * scale;

    // 1. 耳朵（先画后被头轮廓自然盖住底座）
    draw_ear(
        pixels,
        w,
        h,
        s(42.0),
        s(34.0),
        s(26.0),
        s(10.0),
        s(56.0),
        s(28.0),
        fur,
        outline,
        ear_inner,
        s(1.8),
    );
    draw_ear(
        pixels,
        w,
        h,
        s(76.0),
        s(28.0),
        s(106.0),
        s(10.0),
        s(102.0),
        s(38.0),
        fur,
        outline,
        ear_inner,
        s(1.8),
    );

    // 2. 猫头与上身（圆润胶囊）
    fill_stroke_ellipse(
        pixels,
        w,
        h,
        s(72.0),
        s(44.0),
        s(34.0),
        s(25.0),
        fur,
        outline,
        s(1.8),
    );

    // 3. 腮红
    fill_ellipse_alpha(pixels, w, h, s(52.0), s(46.0), s(6.5), s(3.8), cheek, 0.72);
    fill_ellipse_alpha(pixels, w, h, s(92.0), s(46.0), s(6.5), s(3.8), cheek, 0.72);

    // 4. 眼睛与鼻子/猫嘴
    let eye_y = s(40.0);
    fill_circle(pixels, w, h, s(60.0), eye_y, s(3.1), outline);
    fill_circle(pixels, w, h, s(84.0), eye_y, s(3.1), outline);
    fill_circle(
        pixels,
        w,
        h,
        s(59.0),
        eye_y - s(1.0),
        s(1.0),
        [255, 255, 255],
    );
    fill_circle(
        pixels,
        w,
        h,
        s(83.0),
        eye_y - s(1.0),
        s(1.0),
        [255, 255, 255],
    );
    // 微笑猫嘴（两条小圆弧用短线段逼近）
    draw_segment(
        pixels,
        w,
        h,
        s(68.0),
        s(46.5),
        s(72.0),
        s(49.0),
        s(1.2),
        outline,
    );
    draw_segment(
        pixels,
        w,
        h,
        s(72.0),
        s(49.0),
        s(76.0),
        s(46.5),
        s(1.2),
        outline,
    );
    // 胡须
    draw_segment(
        pixels,
        w,
        h,
        s(34.0),
        s(43.0),
        s(44.0),
        s(44.5),
        s(1.0),
        outline,
    );
    draw_segment(
        pixels,
        w,
        h,
        s(35.0),
        s(48.5),
        s(44.0),
        s(47.5),
        s(1.0),
        outline,
    );
    draw_segment(
        pixels,
        w,
        h,
        s(100.0),
        s(44.5),
        s(110.0),
        s(43.0),
        s(1.0),
        outline,
    );
    draw_segment(
        pixels,
        w,
        h,
        s(100.0),
        s(47.5),
        s(109.0),
        s(48.5),
        s(1.0),
        outline,
    );

    // 5. 桌面（底部圆角卡片承载迷你键盘与 5 个快捷按钮）
    fill_stroke_rrect(
        pixels,
        w,
        h,
        s(6.0),
        s(58.0),
        s(136.0),
        s(35.0),
        s(9.0),
        desk_top,
        desk_edge,
        s(1.5),
    );

    // 6. 迷你键盘条（偏左上桌面位置，留出下方徽章行）
    fill_rrect(
        pixels,
        w,
        h,
        s(38.0),
        s(56.0),
        s(72.0),
        s(12.0),
        s(3.5),
        kb_bg,
    );
    for i in 0..6 {
        let kx = s(42.0 + i as f32 * 10.8);
        fill_rrect(pixels, w, h, kx, s(59.0), s(8.2), s(5.6), s(1.5), kb_key);
    }

    // 7. 左右爪（交替拍下键盘）
    let (ly, ry) = match state.paw {
        Paw::Idle => (s(54.0), s(54.0)),
        Paw::Left => (s(62.0), s(52.0)),
        Paw::Right => (s(52.0), s(62.0)),
    };
    fill_stroke_ellipse(
        pixels,
        w,
        h,
        s(48.0),
        ly,
        s(9.5),
        s(6.8),
        fur,
        outline,
        s(1.6),
    );
    fill_stroke_ellipse(
        pixels,
        w,
        h,
        s(96.0),
        ry,
        s(9.5),
        s(6.8),
        fur,
        outline,
        s(1.6),
    );

    // 8. 5 个紧凑徽章底板 `[中] [。] [符] [语] [⚙]`
    let mode_text = match view_data.status {
        StatusMode::Zhuyin => "注".to_owned(),
        _ => view_data.mode.input.clone(),
    };
    let punct_text = if view_data.full_width { "。" } else { "." };
    let labels: [(String, bool, StatusAction); 5] = [
        (mode_text, true, StatusAction::ToggleMode),
        (
            punct_text.to_owned(),
            view_data.full_width,
            StatusAction::TogglePunctuation,
        ),
        ("符".to_owned(), false, StatusAction::OpenSymbolPanel),
        ("语".to_owned(), false, StatusAction::ToggleVoice),
        ("\u{2699}".to_owned(), false, StatusAction::OpenSettings),
    ];

    let mut regions = Vec::with_capacity(5);
    let badge_w = s(22.0);
    let badge_h = s(18.0);
    let badge_gap = s(4.0);
    let start_x = s(11.0);
    let badge_y = s(71.0);
    for (idx, (_, active, action)) in labels.iter().enumerate() {
        let bx = start_x + idx as f32 * (badge_w + badge_gap);
        let fill = if *active { badge_active_bg } else { badge_bg };
        fill_rrect(pixels, w, h, bx, badge_y, badge_w, badge_h, s(5.0), fill);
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

    // 9. 实时按键字符气泡（仅在非私密框有按键时绘制）
    let bubble_rect = state.key.map(|_| {
        let bx = s(108.0);
        let by = s(6.0);
        let bw = s(30.0);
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
            desk_top,
            s(1.6),
        );
        RECT {
            left: bx.floor() as i32,
            top: by.floor() as i32,
            right: (bx + bw).ceil() as i32,
            bottom: (by + bh).ceil() as i32,
        }
    });

    // 记录 GDI 绘制前的 alpha 快照，避免 GDI 写字把不透明底板像素的 alpha 清零。
    let prev_alpha: Vec<u8> = pixels.iter().skip(3).step_by(4).copied().collect();

    let hdc = canvas.dc();
    unsafe { SetBkMode(hdc, TRANSPARENT) };
    let text_dark = COLORREF(rgb_colorref(22, 36, 36));
    let text_white = COLORREF(rgb_colorref(255, 255, 255));
    let text_muted = COLORREF(rgb_colorref(
        if dark { 205 } else { 52 },
        if dark { 220 } else { 70 },
        if dark { 220 } else { 70 },
    ));
    for ((text, active, action), (rect, _)) in labels.iter().zip(&regions) {
        let font = if *action == StatusAction::OpenSettings {
            theme.symbol_font
        } else {
            theme.text_font
        };
        let sz = view::measure(hdc, font, text);
        let ox = rect.left + (rect.right - rect.left - sz.cx) / 2;
        let oy = rect.top + (rect.bottom - rect.top - sz.cy) / 2;
        let color = if *active {
            text_white
        } else if dark {
            COLORREF(rgb_colorref(225, 240, 238))
        } else {
            text_muted
        };
        view::draw_text(hdc, font, color, ox, oy, text);
    }
    if let (Some(ch), Some(rect)) = (state.key, bubble_rect) {
        let text = ch.to_string();
        let sz = view::measure(hdc, theme.text_font, &text);
        let ox = rect.left + (rect.right - rect.left - sz.cx) / 2;
        let oy = rect.top + (rect.bottom - rect.top - sz.cy) / 2;
        let color = if dark { text_white } else { text_dark };
        view::draw_text(hdc, theme.text_font, color, ox, oy, &text);
    }

    // 恢复实心底板的 alpha=255。
    let pixels = canvas.pixels();
    for (idx, &a) in prev_alpha.iter().enumerate() {
        if a == 255 {
            pixels[idx * 4 + 3] = 255;
        }
    }

    Ok(CatFrame {
        canvas,
        content: (w, h),
        regions,
    })
}

fn rgb_colorref(r: u8, g: u8, b: u8) -> u32 {
    u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16)
}

#[inline]
fn blend_px(pixels: &mut [u8], w: i32, x: i32, y: i32, rgb: [u8; 3], cov: f32) {
    let a = cov.clamp(0.0, 1.0);
    if a <= 0.0 {
        return;
    }
    let i = ((y * w + x) * 4) as usize;
    let inv = 1.0 - a;
    pixels[i] = (rgb[2] as f32 * a + pixels[i] as f32 * inv).min(255.0) as u8;
    pixels[i + 1] = (rgb[1] as f32 * a + pixels[i + 1] as f32 * inv).min(255.0) as u8;
    pixels[i + 2] = (rgb[0] as f32 * a + pixels[i + 2] as f32 * inv).min(255.0) as u8;
    pixels[i + 3] = (255.0 * a + pixels[i + 3] as f32 * inv).min(255.0) as u8;
}

fn fill_circle(pixels: &mut [u8], w: i32, h: i32, cx: f32, cy: f32, r: f32, rgb: [u8; 3]) {
    let x0 = (cx - r - 1.5).floor().max(0.0) as i32;
    let y0 = (cy - r - 1.5).floor().max(0.0) as i32;
    let x1 = (cx + r + 1.5).ceil().min((w - 1) as f32) as i32;
    let y1 = (cy + r + 1.5).ceil().min((h - 1) as f32) as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let d = ((x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy)) - r;
            blend_px(pixels, w, x, y, rgb, 0.5 - d);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn fill_ellipse_alpha(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    rgb: [u8; 3],
    alpha: f32,
) {
    let x0 = (cx - rx - 1.5).floor().max(0.0) as i32;
    let y0 = (cy - ry - 1.5).floor().max(0.0) as i32;
    let x1 = (cx + rx + 1.5).ceil().min((w - 1) as f32) as i32;
    let y1 = (cy + ry + 1.5).ceil().min((h - 1) as f32) as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let nx = (x as f32 + 0.5 - cx) / rx;
            let ny = (y as f32 + 0.5 - cy) / ry;
            let d = (nx.hypot(ny) - 1.0) * rx.min(ry);
            blend_px(pixels, w, x, y, rgb, (0.5 - d).clamp(0.0, 1.0) * alpha);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn fill_stroke_ellipse(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    fill: [u8; 3],
    stroke: [u8; 3],
    stroke_w: f32,
) {
    let pad = stroke_w + 1.5;
    let x0 = (cx - rx - pad).floor().max(0.0) as i32;
    let y0 = (cy - ry - pad).floor().max(0.0) as i32;
    let x1 = (cx + rx + pad).ceil().min((w - 1) as f32) as i32;
    let y1 = (cy + ry + pad).ceil().min((h - 1) as f32) as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let nx = (x as f32 + 0.5 - cx) / rx;
            let ny = (y as f32 + 0.5 - cy) / ry;
            let d = (nx.hypot(ny) - 1.0) * rx.min(ry);
            let outer = (0.5 - (d - stroke_w * 0.5)).clamp(0.0, 1.0);
            let inner = (0.5 - (d + stroke_w * 0.5)).clamp(0.0, 1.0);
            if outer > 0.0 {
                blend_px(pixels, w, x, y, stroke, outer);
            }
            if inner > 0.0 {
                blend_px(pixels, w, x, y, fill, inner);
            }
        }
    }
}

fn rrect_sdf(px: f32, py: f32, x: f32, y: f32, rw: f32, rh: f32, r: f32) -> f32 {
    let r = r.min(rw * 0.5).min(rh * 0.5);
    let qx = (px - (x + rw * 0.5)).abs() - (rw * 0.5 - r);
    let qy = (py - (y + rh * 0.5)).abs() - (rh * 0.5 - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

#[allow(clippy::too_many_arguments)]
fn fill_rrect(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    x: f32,
    y: f32,
    rw: f32,
    rh: f32,
    r: f32,
    rgb: [u8; 3],
) {
    let x0 = (x - 1.5).floor().max(0.0) as i32;
    let y0 = (y - 1.5).floor().max(0.0) as i32;
    let x1 = (x + rw + 1.5).ceil().min((w - 1) as f32) as i32;
    let y1 = (y + rh + 1.5).ceil().min((h - 1) as f32) as i32;
    for py in y0..=y1 {
        for px in x0..=x1 {
            let d = rrect_sdf(px as f32 + 0.5, py as f32 + 0.5, x, y, rw, rh, r);
            blend_px(pixels, w, px, py, rgb, 0.5 - d);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn fill_stroke_rrect(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    x: f32,
    y: f32,
    rw: f32,
    rh: f32,
    r: f32,
    fill: [u8; 3],
    stroke: [u8; 3],
    stroke_w: f32,
) {
    let pad = stroke_w + 1.5;
    let x0 = (x - pad).floor().max(0.0) as i32;
    let y0 = (y - pad).floor().max(0.0) as i32;
    let x1 = (x + rw + pad).ceil().min((w - 1) as f32) as i32;
    let y1 = (y + rh + pad).ceil().min((h - 1) as f32) as i32;
    for py in y0..=y1 {
        for px in x0..=x1 {
            let d = rrect_sdf(px as f32 + 0.5, py as f32 + 0.5, x, y, rw, rh, r);
            let outer = (0.5 - (d - stroke_w * 0.5)).clamp(0.0, 1.0);
            let inner = (0.5 - (d + stroke_w * 0.5)).clamp(0.0, 1.0);
            if outer > 0.0 {
                blend_px(pixels, w, px, py, stroke, outer);
            }
            if inner > 0.0 {
                blend_px(pixels, w, px, py, fill, inner);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_segment(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    r: f32,
    rgb: [u8; 3],
) {
    let bx0 = (x0.min(x1) - r - 1.5).floor().max(0.0) as i32;
    let by0 = (y0.min(y1) - r - 1.5).floor().max(0.0) as i32;
    let bx1 = (x0.max(x1) + r + 1.5).ceil().min((w - 1) as f32) as i32;
    let by1 = (y0.max(y1) + r + 1.5).ceil().min((h - 1) as f32) as i32;
    let (dx, dy) = (x1 - x0, y1 - y0);
    let len2 = (dx * dx + dy * dy).max(1e-6);
    for y in by0..=by1 {
        for x in bx0..=bx1 {
            let t =
                (((x as f32 + 0.5 - x0) * dx + (y as f32 + 0.5 - y0) * dy) / len2).clamp(0.0, 1.0);
            let d = (x as f32 + 0.5 - (x0 + t * dx)).hypot(y as f32 + 0.5 - (y0 + t * dy)) - r;
            blend_px(pixels, w, x, y, rgb, 0.5 - d);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_ear(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    cx: f32,
    cy: f32,
    fur: [u8; 3],
    outline: [u8; 3],
    inner: [u8; 3],
    stroke_w: f32,
) {
    let x0 = (ax.min(bx).min(cx) - stroke_w - 2.0).floor().max(0.0) as i32;
    let y0 = (ay.min(by).min(cy) - stroke_w - 2.0).floor().max(0.0) as i32;
    let x1 = (ax.max(bx).max(cx) + stroke_w + 2.0)
        .ceil()
        .min((w - 1) as f32) as i32;
    let y1 = (ay.max(by).max(cy) + stroke_w + 2.0)
        .ceil()
        .min((h - 1) as f32) as i32;
    let gx = (ax + bx + cx) / 3.0;
    let gy = (ay + by + cy) / 3.0;
    let ix = |x: f32| gx + (x - gx) * 0.56;
    let iy = |y: f32| gy + (y - gy) * 0.56;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let d = tri_sdf(px, py, ax, ay, bx, by, cx, cy);
            let outer = (0.5 - (d - stroke_w * 0.5)).clamp(0.0, 1.0);
            let body = (0.5 - (d + stroke_w * 0.5)).clamp(0.0, 1.0);
            if outer > 0.0 {
                blend_px(pixels, w, x, y, outline, outer);
            }
            if body > 0.0 {
                blend_px(pixels, w, x, y, fur, body);
            }
            let di = tri_sdf(px, py, ix(ax), iy(ay), ix(bx), iy(by), ix(cx), iy(cy));
            let ear_cov = (0.5 - di).clamp(0.0, 1.0);
            if ear_cov > 0.0 {
                blend_px(pixels, w, x, y, inner, ear_cov * 0.85);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn tri_sdf(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32) -> f32 {
    let e0 = (bx - ax, by - ay);
    let e1 = (cx - bx, cy - by);
    let e2 = (ax - cx, ay - cy);
    let v0 = (px - ax, py - ay);
    let v1 = (px - bx, py - by);
    let v2 = (px - cx, py - cy);
    let proj = |v: (f32, f32), e: (f32, f32)| -> (f32, f32) {
        let t = ((v.0 * e.0 + v.1 * e.1) / (e.0 * e.0 + e.1 * e.1).max(1e-6)).clamp(0.0, 1.0);
        (v.0 - e.0 * t, v.1 - e.1 * t)
    };
    let pq0 = proj(v0, e0);
    let pq1 = proj(v1, e1);
    let pq2 = proj(v2, e2);
    let s = (e0.0 * e2.1 - e0.1 * e2.0).signum();
    let d0 = pq0.0 * pq0.0 + pq0.1 * pq0.1;
    let d1 = pq1.0 * pq1.0 + pq1.1 * pq1.1;
    let d2 = pq2.0 * pq2.0 + pq2.1 * pq2.1;
    let s0 = s * (v0.0 * e0.1 - v0.1 * e0.0);
    let s1 = s * (v1.0 * e1.1 - v1.1 * e1.0);
    let s2 = s * (v2.0 * e2.1 - v2.1 * e2.0);
    let d = d0.min(d1).min(d2).sqrt();
    let inside = s0.min(s1).min(s2);
    if inside >= 0.0 { -d } else { d }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paws_alternate_and_private_mode_suppresses_key_char() {
        let mut state = CatState::default();
        assert!(state.is_idle());
        assert_eq!(state.on_key(Some('a'), false), PAW_RESET_MS);
        assert_eq!(state.paw, Paw::Left);
        assert_eq!(state.key, Some('A'));
        assert_eq!(state.on_key(Some('b'), true), PAW_RESET_MS);
        assert_eq!(state.paw, Paw::Right);
        assert_eq!(state.key, None);
        assert_eq!(state.on_timer(), None);
        assert!(state.is_idle());
    }

    #[test]
    fn timer_lowers_paw_then_clears_bubble_to_idle() {
        let mut state = CatState::default();
        state.on_key(Some('h'), false);
        assert_eq!(state.on_timer(), Some(BUBBLE_CLEAR_MS - PAW_RESET_MS));
        assert_eq!(state.paw, Paw::Idle);
        assert_eq!(state.key, Some('H'));
        assert_eq!(state.on_timer(), None);
        assert!(state.is_idle());
    }
}
