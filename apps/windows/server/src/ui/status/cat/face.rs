//! 2D 打字小猫表情、五官与 7 种猫咪面部花纹绘制。

use super::breeds::{BreedMarking, BreedPalette};
use super::sdf::{draw_segment, fill_circle, fill_ellipse_alpha, fill_triangle_alpha};

/// 表情状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Expression {
    Normal,
    Happy,
    Blink,
    Privacy,
    Sleep,
}

pub(super) fn draw_breed_markings(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    scale: f32,
    pal: &BreedPalette,
    cx: f32,
    cy: f32,
) {
    let s = |v: f32| v * scale;
    match pal.marking {
        BreedMarking::Solid => {
            if pal.muzzle != pal.fur_bottom {
                fill_ellipse_alpha(
                    pixels,
                    w,
                    h,
                    s(cx),
                    s(cy + 8.0),
                    s(11.0),
                    s(7.0),
                    pal.muzzle,
                    0.55,
                );
            }
        }
        BreedMarking::RagdollMask => {
            // 左右深棕耳眼区面具 + 中间白色倒 V
            fill_ellipse_alpha(
                pixels,
                w,
                h,
                s(cx - 16.0),
                s(cy - 3.5),
                s(14.0),
                s(11.5),
                pal.mask,
                0.88,
            );
            fill_ellipse_alpha(
                pixels,
                w,
                h,
                s(cx + 16.0),
                s(cy - 3.5),
                s(14.0),
                s(11.5),
                pal.mask,
                0.88,
            );
            // 倒 V 白色额纹与嘴套
            fill_triangle_alpha(
                pixels,
                w,
                h,
                s(cx),
                s(cy - 12.0),
                s(cx - 16.0),
                s(cy + 14.0),
                s(cx + 16.0),
                s(cy + 14.0),
                pal.muzzle,
                0.96,
            );
            fill_ellipse_alpha(
                pixels,
                w,
                h,
                s(cx),
                s(cy + 10.0),
                s(16.0),
                s(10.0),
                pal.muzzle,
                0.96,
            );
        }
        BreedMarking::SiameseMask => {
            // 暹罗重点色深棕椭圆面具
            fill_ellipse_alpha(
                pixels,
                w,
                h,
                s(cx),
                s(cy + 2.5),
                s(20.0),
                s(14.5),
                pal.mask,
                0.90,
            );
        }
        BreedMarking::BlueWhiteBlaze => {
            // 下半张脸纯白 + 正中倒 V 白色额纹
            fill_ellipse_alpha(
                pixels,
                w,
                h,
                s(cx),
                s(cy + 11.5),
                s(28.0),
                s(13.0),
                pal.muzzle,
                0.98,
            );
            fill_triangle_alpha(
                pixels,
                w,
                h,
                s(cx),
                s(cy - 13.0),
                s(cx - 15.0),
                s(cy + 11.0),
                s(cx + 15.0),
                s(cy + 11.0),
                pal.muzzle,
                0.98,
            );
        }
        BreedMarking::Tabby => {
            // 浅色软萌嘴套
            fill_ellipse_alpha(
                pixels,
                w,
                h,
                s(cx),
                s(cy + 9.0),
                s(15.0),
                s(9.0),
                pal.muzzle,
                0.92,
            );
            // 额头经典虎斑 M 纹（三条短纵纹）
            for (dx, dy0, dy1) in [
                (-5.5, -19.5, -11.5),
                (0.0, -21.0, -11.0),
                (5.5, -19.5, -11.5),
            ] {
                draw_segment(
                    pixels,
                    w,
                    h,
                    s(cx + dx),
                    s(cy + dy0),
                    s(cx + dx * 0.8),
                    s(cy + dy1),
                    s(2.1),
                    pal.stripe,
                );
            }
            // 两侧脸颊细虎斑
            for side in [-1.0_f32, 1.0_f32] {
                draw_segment(
                    pixels,
                    w,
                    h,
                    s(cx + side * 24.0),
                    s(cy - 2.0),
                    s(cx + side * 32.0),
                    s(cy - 4.0),
                    s(1.6),
                    pal.stripe,
                );
                draw_segment(
                    pixels,
                    w,
                    h,
                    s(cx + side * 24.5),
                    s(cy + 2.5),
                    s(cx + side * 32.5),
                    s(cy + 2.0),
                    s(1.6),
                    pal.stripe,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_face(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    scale: f32,
    pal: &BreedPalette,
    cx: f32,
    cy: f32,
    expr: Expression,
    gaze_x: f32,
) {
    let s = |v: f32| v * scale;
    let eye_y = cy - 1.5;
    let left_ex = cx - 13.5;
    let right_ex = cx + 13.5;
    let ink = if pal.marking == BreedMarking::SiameseMask || pal.fur_top[0] < 60 {
        [245, 246, 250]
    } else {
        pal.outline
    };

    match expr {
        Expression::Normal => {
            for ex in [left_ex, right_ex] {
                // 深色眼眶
                fill_ellipse_alpha(
                    pixels,
                    w,
                    h,
                    s(ex),
                    s(eye_y),
                    s(5.6),
                    s(6.2),
                    [18, 20, 26],
                    1.0,
                );
                // 渐变虹膜
                fill_ellipse_alpha(
                    pixels,
                    w,
                    h,
                    s(ex + gaze_x * 1.1),
                    s(eye_y + 0.5),
                    s(4.6),
                    s(5.0),
                    pal.iris,
                    1.0,
                );
                // 下半虹膜透亮反光
                fill_ellipse_alpha(
                    pixels,
                    w,
                    h,
                    s(ex + gaze_x * 1.1),
                    s(eye_y + 2.5),
                    s(3.2),
                    s(2.0),
                    pal.iris_light,
                    0.85,
                );
                // 瞳孔
                fill_ellipse_alpha(
                    pixels,
                    w,
                    h,
                    s(ex + gaze_x * 1.5),
                    s(eye_y + 0.3),
                    s(2.3),
                    s(3.1),
                    [16, 18, 24],
                    1.0,
                );
                // 主高光 + 次高光（KuroCat 质感核心）
                fill_circle(
                    pixels,
                    w,
                    h,
                    s(ex - 1.6 + gaze_x * 0.7),
                    s(eye_y - 2.1),
                    s(1.65),
                    [255, 255, 255],
                );
                fill_circle(
                    pixels,
                    w,
                    h,
                    s(ex + 1.8 + gaze_x * 0.7),
                    s(eye_y + 2.0),
                    s(0.8),
                    [255, 255, 255],
                );
            }
        }
        Expression::Happy => {
            // 连打加速开心眯眼 `^ ^`
            for ex in [left_ex, right_ex] {
                draw_segment(
                    pixels,
                    w,
                    h,
                    s(ex - 4.6),
                    s(eye_y + 1.2),
                    s(ex),
                    s(eye_y - 2.6),
                    s(2.0),
                    ink,
                );
                draw_segment(
                    pixels,
                    w,
                    h,
                    s(ex),
                    s(eye_y - 2.6),
                    s(ex + 4.6),
                    s(eye_y + 1.2),
                    s(2.0),
                    ink,
                );
            }
        }
        Expression::Blink | Expression::Privacy => {
            // 眨眼 / 隐私模式紧闭双眼
            for ex in [left_ex, right_ex] {
                draw_segment(
                    pixels,
                    w,
                    h,
                    s(ex - 4.5),
                    s(eye_y + 0.5),
                    s(ex + 4.5),
                    s(eye_y + 0.5),
                    s(1.9),
                    ink,
                );
            }
        }
        Expression::Sleep => {
            // 空闲打盹 `u u`
            for ex in [left_ex, right_ex] {
                draw_segment(
                    pixels,
                    w,
                    h,
                    s(ex - 4.5),
                    s(eye_y - 0.5),
                    s(ex),
                    s(eye_y + 2.4),
                    s(1.8),
                    ink,
                );
                draw_segment(
                    pixels,
                    w,
                    h,
                    s(ex),
                    s(eye_y + 2.4),
                    s(ex + 4.5),
                    s(eye_y - 0.5),
                    s(1.8),
                    ink,
                );
            }
        }
    }

    // 小巧鼻头
    fill_triangle_alpha(
        pixels,
        w,
        h,
        s(cx - 2.6),
        s(cy + 4.2),
        s(cx + 2.6),
        s(cy + 4.2),
        s(cx),
        s(cy + 6.8),
        pal.nose,
        1.0,
    );

    // ω 猫嘴
    let mouth_ink = if pal.fur_top[0] < 60 && pal.marking == BreedMarking::Solid {
        [226, 228, 236]
    } else if pal.marking == BreedMarking::SiameseMask {
        [220, 206, 194]
    } else {
        pal.outline
    };
    draw_segment(
        pixels,
        w,
        h,
        s(cx - 5.2),
        s(cy + 8.6),
        s(cx - 2.2),
        s(cy + 10.6),
        s(1.3),
        mouth_ink,
    );
    draw_segment(
        pixels,
        w,
        h,
        s(cx - 2.2),
        s(cy + 10.6),
        s(cx),
        s(cy + 8.2),
        s(1.3),
        mouth_ink,
    );
    draw_segment(
        pixels,
        w,
        h,
        s(cx),
        s(cy + 8.2),
        s(cx + 2.2),
        s(cy + 10.6),
        s(1.3),
        mouth_ink,
    );
    draw_segment(
        pixels,
        w,
        h,
        s(cx + 2.2),
        s(cy + 10.6),
        s(cx + 5.2),
        s(cy + 8.6),
        s(1.3),
        mouth_ink,
    );

    // 精致猫须
    let whisker = if pal.fur_top[0] < 60 {
        [150, 158, 172]
    } else {
        pal.outline
    };
    for (x0, y0, x1, y1) in [
        (cx - 31.0, cy + 3.0, cx - 44.0, cy + 0.8),
        (cx - 31.0, cy + 7.0, cx - 43.0, cy + 8.2),
        (cx + 31.0, cy + 3.0, cx + 44.0, cy + 0.8),
        (cx + 31.0, cy + 7.0, cx + 43.0, cy + 8.2),
    ] {
        draw_segment(pixels, w, h, s(x0), s(y0), s(x1), s(y1), s(1.0), whisker);
    }
}
