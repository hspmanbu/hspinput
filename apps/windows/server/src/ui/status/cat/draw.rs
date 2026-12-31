//! KuroCat 风格 2D 桌面打字小猫的场景、尾巴、迷你机械键盘与猫爪绘制。

use super::breeds::{BreedMarking, BreedPalette};
use super::face::{Expression, draw_breed_markings, draw_face};
use super::sdf::{
    draw_ear, draw_segment, fill_circle, fill_ellipse_alpha, fill_grad_stroke_ellipse,
    fill_grad_stroke_rrect, fill_rrect, fill_rrect_alpha, fill_stroke_ellipse, stroke_circle_alpha,
};

/// 一帧的场景动态参数（30 FPS 平滑插值驱动）。
pub(super) struct ScenePose {
    pub(super) expr: Expression,
    pub(super) blush_strength: f32,
    pub(super) gaze_x: f32,
    pub(super) head_dx: f32,
    pub(super) bob_y: f32,
    pub(super) ear_l_twitch: f32,
    pub(super) ear_r_twitch: f32,
    pub(super) tail_swing: f32,
    /// `(x, y, press_strength 0..1)`
    pub(super) left_paw: (f32, f32, f32),
    pub(super) right_paw: (f32, f32, f32),
    pub(super) active_key: Option<(u8, u8)>,
    /// 键帽按下扩散涟漪：`((cx, cy), progress 0..1)`
    pub(super) key_ripple: Option<((f32, f32), f32)>,
    pub(super) privacy_cover: bool,
}

/// 绘制一帧小猫主体、尾巴、桌面、65% 迷你机械键盘与左右爪（所有坐标相对逻辑画布顶部留白 +8pt）。
pub(super) fn draw_scene(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    scale: f32,
    pal: &BreedPalette,
    dark: bool,
    pose: &ScenePose,
) {
    let s = |v: f32| v * scale;
    // 顶部预留 8pt 给上升渐隐的字母气泡，避免触顶裁切
    let oy = 8.0;

    // 1. 优雅摆动的猫尾（从右肩后方自然弯起）
    draw_tail(pixels, w, h, scale, pal, pose.tail_swing, pose.bob_y, oy);

    // 2. 背后软糯猫身（带渐变毛色与胸毛）
    let body_y = oy + 66.0 + pose.bob_y * 0.6;
    fill_grad_stroke_ellipse(
        pixels,
        w,
        h,
        s(88.0 + pose.head_dx * 0.35),
        s(body_y),
        s(38.0),
        s(24.0),
        pal.fur_top,
        pal.fur_bottom,
        pal.outline,
        s(1.7),
    );
    if pal.chest != pal.fur_bottom {
        fill_ellipse_alpha(
            pixels,
            w,
            h,
            s(88.0 + pose.head_dx * 0.35),
            s(body_y + 4.0),
            s(18.0),
            s(14.0),
            pal.chest,
            0.95,
        );
    }

    // 3. 左右尖圆耳朵（带打字弹动与内耳绒毛粉）
    let head_cx = 88.0 + pose.head_dx;
    let head_cy = oy + 44.0 + pose.bob_y;
    let ear_shift = oy + pose.bob_y;
    let lx = pose.head_dx;
    draw_ear(
        pixels,
        w,
        h,
        s(56.0 + lx),
        s(34.0 + ear_shift),
        s(42.0 + lx - pose.ear_l_twitch * 2.6),
        s(9.0 + ear_shift + pose.ear_l_twitch * 3.8),
        s(74.0 + lx),
        s(24.0 + ear_shift),
        pal.ear_outer,
        pal.outline,
        pal.ear_inner,
        s(1.7),
    );
    draw_ear(
        pixels,
        w,
        h,
        s(102.0 + lx),
        s(24.0 + ear_shift),
        s(134.0 + lx + pose.ear_r_twitch * 2.6),
        s(9.0 + ear_shift + pose.ear_r_twitch * 3.8),
        s(120.0 + lx),
        s(34.0 + ear_shift),
        pal.ear_outer,
        pal.outline,
        pal.ear_inner,
        s(1.7),
    );

    // 4. 圆润猫头 + 品种花纹（渐变填充 + 轮廓描边）
    fill_grad_stroke_ellipse(
        pixels,
        w,
        h,
        s(head_cx),
        s(head_cy),
        s(36.0),
        s(26.5),
        pal.fur_top,
        pal.fur_bottom,
        pal.outline,
        s(1.8),
    );
    // 顶部柔和毛发高光
    fill_ellipse_alpha(
        pixels,
        w,
        h,
        s(head_cx - 8.0),
        s(head_cy - 16.0),
        s(14.0),
        s(4.5),
        [255, 255, 255],
        0.14,
    );
    draw_breed_markings(pixels, w, h, scale, pal, head_cx, head_cy);

    // 5. 腮红（连打加速时明显泛红）
    let cheek_alpha = (0.38 + pose.blush_strength * 0.48).min(0.88);
    fill_ellipse_alpha(
        pixels,
        w,
        h,
        s(head_cx - 21.0),
        s(head_cy + 5.0),
        s(6.8),
        s(3.8),
        pal.cheek,
        cheek_alpha,
    );
    fill_ellipse_alpha(
        pixels,
        w,
        h,
        s(head_cx + 21.0),
        s(head_cy + 5.0),
        s(6.8),
        s(3.8),
        pal.cheek,
        cheek_alpha,
    );

    // 6. 灵动大眼 + 鼻子 + ω 猫嘴 + 胡须
    draw_face(
        pixels,
        w,
        h,
        scale,
        pal,
        head_cx,
        head_cy,
        pose.expr,
        pose.gaze_x,
    );

    // 7. 桌面台面（双层柔和立体台面，下缘预留 5 格状态条）
    let desk_top = if dark { [22, 36, 42] } else { [242, 248, 247] };
    let desk_bottom = if dark { [15, 28, 34] } else { [224, 238, 236] };
    let desk_rim = if dark { [42, 92, 88] } else { [152, 206, 200] };
    fill_rrect_alpha(
        pixels,
        w,
        h,
        s(8.0),
        s(oy + 76.0),
        s(164.0),
        s(46.0),
        s(12.0),
        [0, 0, 0],
        0.22,
    );
    fill_grad_stroke_rrect(
        pixels,
        w,
        h,
        s(6.0),
        s(oy + 70.0),
        s(168.0),
        s(50.0),
        s(11.0),
        desk_top,
        desk_bottom,
        desk_rim,
        s(1.3),
    );
    fill_rrect_alpha(
        pixels,
        w,
        h,
        s(16.0),
        s(oy + 71.2),
        s(148.0),
        s(1.6),
        s(0.8),
        [20, 184, 166],
        0.55,
    );

    // 8. 迷你 65% 机械键盘（3 排键帽 + 按下高亮灯效 + 扩散涟漪）
    draw_mini_keyboard(pixels, w, h, scale, dark, oy, pose.active_key);
    if let Some(((rx, ry), t)) = pose.key_ripple {
        let radius = 3.2 + t * 10.5;
        let alpha = (1.0 - t).powf(1.6) * 0.65;
        stroke_circle_alpha(
            pixels,
            w,
            h,
            s(rx),
            s(oy + ry),
            s(radius),
            s(1.5),
            [20, 210, 190],
            alpha,
        );
    }

    // 9. 左右手臂与小爪子（隐私模式举爪捂脸，打字模式弹性弧线落爪）
    if pose.privacy_cover {
        draw_paw(
            pixels,
            w,
            h,
            scale,
            pal,
            head_cx - 24.0,
            head_cy + 14.0,
            head_cx - 14.0,
            head_cy + 1.0,
            1.0,
            true,
        );
        draw_paw(
            pixels,
            w,
            h,
            scale,
            pal,
            head_cx + 24.0,
            head_cy + 14.0,
            head_cx + 14.0,
            head_cy + 1.0,
            1.0,
            true,
        );
    } else {
        draw_paw(
            pixels,
            w,
            h,
            scale,
            pal,
            56.0 + pose.head_dx * 0.3,
            oy + 66.0 + pose.bob_y * 0.5,
            pose.left_paw.0,
            oy + pose.left_paw.1,
            pose.left_paw.2,
            false,
        );
        draw_paw(
            pixels,
            w,
            h,
            scale,
            pal,
            120.0 + pose.head_dx * 0.3,
            oy + 66.0 + pose.bob_y * 0.5,
            pose.right_paw.0,
            oy + pose.right_paw.1,
            pose.right_paw.2,
            false,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_tail(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    scale: f32,
    pal: &BreedPalette,
    swing: f32,
    bob_y: f32,
    oy: f32,
) {
    let s = |v: f32| v * scale;
    let p0 = (122.0, oy + 68.0 + bob_y * 0.4);
    let p1 = (148.0 + swing * 5.2, oy + 58.0 + bob_y * 0.3);
    let p2 = (146.0 + swing * 10.5, oy + 32.0 + bob_y * 0.2);
    let steps = 22;
    let mut prev = p0;
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let inv = 1.0 - t;
        let x = inv * inv * p0.0 + 2.0 * inv * t * p1.0 + t * t * p2.0;
        let y = inv * inv * p0.1 + 2.0 * inv * t * p1.1 + t * t * p2.1;
        let thick = 5.4 - t * 1.4;
        // 外描边
        draw_segment(
            pixels,
            w,
            h,
            s(prev.0),
            s(prev.1),
            s(x),
            s(y),
            s(thick + 1.8),
            pal.outline,
        );
        prev = (x, y);
    }
    prev = p0;
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let inv = 1.0 - t;
        let x = inv * inv * p0.0 + 2.0 * inv * t * p1.0 + t * t * p2.0;
        let y = inv * inv * p0.1 + 2.0 * inv * t * p1.1 + t * t * p2.1;
        let thick = 5.4 - t * 1.4;
        let color = if t > 0.78 {
            pal.tail_tip
        } else if pal.marking == BreedMarking::Tabby && (i / 4) % 2 == 1 {
            pal.stripe
        } else {
            pal.tail
        };
        draw_segment(
            pixels,
            w,
            h,
            s(prev.0),
            s(prev.1),
            s(x),
            s(y),
            s(thick),
            color,
        );
        prev = (x, y);
    }
}

/// 迷你 65% 机械键盘：3 排键帽，命中的键帽下沉并以青绿色背光点亮。
fn draw_mini_keyboard(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    scale: f32,
    dark: bool,
    oy: f32,
    active_key: Option<(u8, u8)>,
) {
    let s = |v: f32| v * scale;
    let kb_x = 34.0;
    let kb_y = oy + 66.0;
    let kb_w = 112.0;
    let kb_h = 26.0;
    let chassis_top = if dark { [34, 44, 52] } else { [226, 234, 236] };
    let chassis_bot = if dark { [22, 30, 36] } else { [200, 212, 216] };
    let chassis_rim = if dark { [58, 76, 84] } else { [164, 180, 186] };
    let cap_base = if dark { [62, 74, 84] } else { [252, 254, 255] };
    let cap_shadow = if dark { [38, 48, 56] } else { [180, 192, 198] };
    let glow = [20, 184, 166];

    fill_grad_stroke_rrect(
        pixels,
        w,
        h,
        s(kb_x),
        s(kb_y),
        s(kb_w),
        s(kb_h),
        s(5.0),
        chassis_top,
        chassis_bot,
        chassis_rim,
        s(1.1),
    );

    // 第 0 排：10 键（Q-P）
    for col in 0..10_u8 {
        let kx = kb_x + 4.5 + f32::from(col) * 10.4;
        let ky = kb_y + 3.0;
        let hit = active_key == Some((0, col));
        draw_keycap(
            pixels, w, h, scale, kx, ky, 8.6, 5.4, hit, cap_base, cap_shadow, glow,
        );
    }
    // 第 1 排：9 键（A-L）
    for col in 0..9_u8 {
        let kx = kb_x + 9.2 + f32::from(col) * 10.4;
        let ky = kb_y + 10.2;
        let hit = active_key == Some((1, col));
        draw_keycap(
            pixels, w, h, scale, kx, ky, 8.6, 5.4, hit, cap_base, cap_shadow, glow,
        );
    }
    // 第 2 排：左 2 键 + 中间大空格 + 右 2 键
    let row2: [(u8, f32, f32); 5] = [
        (0, kb_x + 6.5, 11.5),
        (1, kb_x + 20.0, 11.5),
        (2, kb_x + 33.8, 44.4),
        (3, kb_x + 80.5, 11.5),
        (4, kb_x + 94.0, 11.5),
    ];
    for (col, kx, kw) in row2 {
        let ky = kb_y + 17.4;
        let hit = active_key == Some((2, col));
        draw_keycap(
            pixels, w, h, scale, kx, ky, kw, 5.4, hit, cap_base, cap_shadow, glow,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_keycap(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    scale: f32,
    x: f32,
    y: f32,
    kw: f32,
    kh: f32,
    pressed: bool,
    base: [u8; 3],
    shadow: [u8; 3],
    glow: [u8; 3],
) {
    let s = |v: f32| v * scale;
    let dy = if pressed { 0.9 } else { 0.0 };
    if pressed {
        fill_rrect_alpha(
            pixels,
            w,
            h,
            s(x - 1.0),
            s(y - 0.6),
            s(kw + 2.0),
            s(kh + 2.2),
            s(2.4),
            glow,
            0.45,
        );
    } else {
        fill_rrect(pixels, w, h, s(x), s(y + 1.1), s(kw), s(kh), s(1.6), shadow);
    }
    let fill = if pressed { glow } else { base };
    fill_rrect(pixels, w, h, s(x), s(y + dy), s(kw), s(kh), s(1.6), fill);
}

/// 绘制手臂 + 软萌小爪子（带连续弹性挤压与粉嫩肉球）。
#[allow(clippy::too_many_arguments)]
fn draw_paw(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    scale: f32,
    pal: &BreedPalette,
    sx: f32,
    sy: f32,
    px: f32,
    py: f32,
    press: f32,
    show_beans: bool,
) {
    let s = |v: f32| v * scale;
    let p = press.clamp(0.0, 1.0);
    // 手臂描边与毛色
    draw_segment(
        pixels,
        w,
        h,
        s(sx),
        s(sy),
        s(px),
        s(py),
        s(11.5),
        pal.outline,
    );
    draw_segment(pixels, w, h, s(sx), s(sy), s(px), s(py), s(8.6), pal.paw);
    // 爪端肉垫轮廓（按下时弹性压扁）
    let rx = 8.6 + p * 1.3;
    let ry = 6.8 - p * 0.9;
    fill_stroke_ellipse(
        pixels,
        w,
        h,
        s(px),
        s(py),
        s(rx),
        s(ry),
        pal.paw,
        pal.outline,
        s(1.5),
    );
    if show_beans || p < 0.45 {
        let bean_alpha = if show_beans { 0.88 } else { 0.85 * (1.0 - p) };
        fill_ellipse_alpha(
            pixels,
            w,
            h,
            s(px),
            s(py + 1.2),
            s(3.1),
            s(2.2),
            pal.paw_pad,
            bean_alpha,
        );
        for (dx, dy) in [(-3.4, -1.5), (0.0, -2.5), (3.4, -1.5)] {
            fill_circle(pixels, w, h, s(px + dx), s(py + dy), s(1.25), pal.paw_pad);
        }
    }
}

/// 按键标签对应迷你键盘上的目标坐标 `(px, py)` 与 `(row, col)`；`alt_left` 用于空格等居中键交替左右爪。
pub(super) fn key_target(label: &str, alt_left: bool) -> (bool, (u8, u8), (f32, f32)) {
    if label == "␣" || label == " " {
        let x = if alt_left { 82.0 } else { 98.0 };
        return (alt_left, (2, 2), (x, 86.0));
    }
    match label {
        "ESC" | "⇥" | "CAP" | "⇧" | "CTR" | "ALT" | "WIN" | "`" => {
            return (true, (1, 0), (47.5, 78.8));
        }
        "⏎" | "⌫" | "DEL" | "INS" | "HOM" | "END" | "PGU" | "PGD" | "↑" | "↓" | "←" | "→" =>
        {
            return (false, (1, 8), (130.7, 78.8));
        }
        ";" | "'" | "[" | "]" | "\\" | "-" | "=" | "+" | "*" => {
            return (false, (0, 9), (136.4, 71.5));
        }
        _ => {}
    }
    let ch = label.chars().next().unwrap_or('A').to_ascii_uppercase();
    let row0 = ['Q', 'W', 'E', 'R', 'T', 'Y', 'U', 'I', 'O', 'P'];
    if let Some(idx) = row0.iter().position(|&k| k == ch) {
        let is_left = idx < 5;
        let x = 34.0 + 4.5 + idx as f32 * 10.4 + 4.3;
        return (is_left, (0, idx as u8), (x, 71.5));
    }
    let row1 = ['A', 'S', 'D', 'F', 'G', 'H', 'J', 'K', 'L'];
    if let Some(idx) = row1.iter().position(|&k| k == ch) {
        let is_left = idx < 5;
        let x = 34.0 + 9.2 + idx as f32 * 10.4 + 4.3;
        return (is_left, (1, idx as u8), (x, 78.8));
    }
    let row2_left = ['Z', 'X', 'C', 'V', 'B'];
    if let Some(idx) = row2_left.iter().position(|&k| k == ch) {
        let col = if idx < 2 { 0 } else { 1 };
        let x = if col == 0 { 46.2 } else { 59.8 };
        return (true, (2, col), (x, 85.8));
    }
    let row2_right = ['N', 'M', ',', '.', '/'];
    if let Some(idx) = row2_right.iter().position(|&k| k == ch) {
        let col = if idx < 2 { 3 } else { 4 };
        let x = if col == 3 { 120.2 } else { 133.8 };
        return (false, (2, col), (x, 85.8));
    }
    let digits_left = ['1', '2', '3', '4', '5'];
    if let Some(idx) = digits_left.iter().position(|&k| k == ch) {
        let x = 34.0 + 4.5 + idx as f32 * 10.4 + 4.3;
        return (true, (0, idx as u8), (x, 71.5));
    }
    let digits_right = ['6', '7', '8', '9', '0'];
    if let Some(idx) = digits_right.iter().position(|&k| k == ch) {
        let col = (idx + 5) as u8;
        let x = 34.0 + 4.5 + col as f32 * 10.4 + 4.3;
        return (false, (0, col), (x, 71.5));
    }
    if alt_left {
        (true, (0, 2), (63.6, 71.5))
    } else {
        (false, (0, 7), (115.6, 71.5))
    }
}
