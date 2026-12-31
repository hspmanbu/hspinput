//! 键盘功能键与工具栏/面板的矢量图标绘制：
//! 功能键与面板图标在 24×24 网格上画，品牌标在 1024×1024 网格上画，
//! 不依赖系统字体里的 Unicode 符号，确保 Android / iOS 两端观感完全统一且永不出豆腐块。

mod key;
mod panel;

pub use key::KeyIcon;
pub use panel::PanelIcon;

use bamboo_slip::tiny_skia::{BlendMode, PathBuilder, Transform};
use bamboo_slip::{Canvas, Color};

/// 绘制主键盘功能键矢量图标，中心 `(cx, cy)`，尺寸 `size_px`（像素）。
pub fn draw_key_icon(
    canvas: &mut Canvas,
    icon: KeyIcon,
    cx: f32,
    cy: f32,
    size_px: f32,
    color: Color,
) {
    let mut pb = PathBuilder::new();
    let mut filled = false;
    match icon {
        KeyIcon::Shift { filled: is_filled } => {
            filled = is_filled;
            pb.move_to(12.0, 4.0);
            pb.line_to(20.0, 12.5);
            pb.line_to(15.5, 12.5);
            pb.line_to(15.5, 19.5);
            pb.line_to(8.5, 19.5);
            pb.line_to(8.5, 12.5);
            pb.line_to(4.0, 12.5);
            pb.close();
        }
        KeyIcon::Backspace => {
            pb.move_to(9.0, 5.5);
            pb.line_to(21.0, 5.5);
            pb.line_to(21.0, 18.5);
            pb.line_to(9.0, 18.5);
            pb.line_to(3.0, 12.0);
            pb.close();
            pb.move_to(12.0, 9.5);
            pb.line_to(17.0, 14.5);
            pb.move_to(17.0, 9.5);
            pb.line_to(12.0, 14.5);
        }
        KeyIcon::Enter => {
            pb.move_to(19.0, 6.0);
            pb.line_to(19.0, 14.0);
            pb.line_to(6.0, 14.0);
            pb.move_to(10.0, 9.5);
            pb.line_to(5.5, 14.0);
            pb.line_to(10.0, 18.5);
        }
    }

    let scale = size_px / 24.0;
    let transform =
        Transform::from_scale(scale, scale).post_translate(cx - size_px * 0.5, cy - size_px * 0.5);
    let Some(path) = pb.finish().and_then(|p| p.transform(transform)) else {
        return;
    };
    if filled {
        canvas.fill_path(&path, color, BlendMode::SourceOver);
    }
    canvas.stroke_path_round(&path, 1.8 * scale, color);
}

/// 绘制工具栏与面板通用 24×24 线条矢量图标，中心 `(cx, cy)`，尺寸 `size_px`（像素）。
pub fn draw_panel_icon(
    canvas: &mut Canvas,
    icon: PanelIcon,
    cx: f32,
    cy: f32,
    size_px: f32,
    color: Color,
) {
    let mut pb = PathBuilder::new();
    match icon {
        PanelIcon::Back => polyline(&mut pb, &[15.0, 5.0, 8.0, 12.0, 15.0, 19.0]),
        PanelIcon::Chevron => polyline(&mut pb, &[9.5, 6.0, 15.5, 12.0, 9.5, 18.0]),
        PanelIcon::Expand => polyline(&mut pb, &[6.0, 9.5, 12.0, 15.5, 18.0, 9.5]),
        PanelIcon::Collapse => polyline(&mut pb, &[6.0, 14.5, 12.0, 8.5, 18.0, 14.5]),
        PanelIcon::Hide => polyline(&mut pb, &[5.0, 9.0, 12.0, 16.0, 19.0, 9.0]),
        PanelIcon::Close => {
            polyline(&mut pb, &[6.5, 6.5, 17.5, 17.5]);
            polyline(&mut pb, &[17.5, 6.5, 6.5, 17.5]);
        }
        PanelIcon::Emoji => {
            circle(&mut pb, 12.0, 12.0, 9.0);
            circle(&mut pb, 9.0, 10.0, 0.4);
            circle(&mut pb, 15.0, 10.0, 0.4);
            arc_to(&mut pb, 8.0, 10.5, 16.0, 16.5, 20.0, 140.0, true);
        }
        PanelIcon::Keyboard => {
            add_round_rect(&mut pb, 3.0, 6.0, 21.0, 18.0, 2.5);
            for y in [9.5, 12.2] {
                for x in [7.0, 10.3, 13.7, 17.0] {
                    pb.move_to(x - 0.3, y);
                    pb.line_to(x + 0.3, y);
                }
            }
            pb.move_to(8.5, 15.0);
            pb.line_to(15.5, 15.0);
        }
        PanelIcon::Symbols => {
            polyline(&mut pb, &[10.0, 4.5, 8.0, 19.5]);
            polyline(&mut pb, &[16.0, 4.5, 14.0, 19.5]);
            polyline(&mut pb, &[5.0, 9.5, 19.5, 9.5]);
            polyline(&mut pb, &[4.5, 14.5, 19.0, 14.5]);
        }
        PanelIcon::Resize => {
            polyline(&mut pb, &[12.0, 3.5, 12.0, 20.5]);
            polyline(&mut pb, &[8.0, 7.5, 12.0, 3.5, 16.0, 7.5]);
            polyline(&mut pb, &[8.0, 16.5, 12.0, 20.5, 16.0, 16.5]);
        }
        PanelIcon::Mic => {
            add_round_rect(&mut pb, 9.0, 3.0, 15.0, 14.5, 3.0);
            arc_to(&mut pb, 5.5, 5.0, 18.5, 17.5, 0.0, 180.0, true);
            polyline(&mut pb, &[12.0, 17.5, 12.0, 21.0]);
            polyline(&mut pb, &[8.5, 21.0, 15.5, 21.0]);
        }
        PanelIcon::Clipboard => {
            add_round_rect(&mut pb, 5.0, 5.0, 19.0, 21.0, 2.5);
            add_round_rect(&mut pb, 9.0, 3.0, 15.0, 7.0, 1.2);
            polyline(&mut pb, &[8.5, 11.5, 15.5, 11.5]);
            polyline(&mut pb, &[8.5, 15.0, 13.5, 15.0]);
        }
        PanelIcon::Translate => {
            polyline(&mut pb, &[7.5, 3.0, 7.5, 5.5]);
            polyline(&mut pb, &[3.0, 5.5, 12.0, 5.5]);
            polyline(&mut pb, &[10.5, 5.5, 7.5, 10.5, 3.5, 13.5]);
            polyline(&mut pb, &[5.0, 8.0, 8.0, 11.0, 11.5, 13.5]);
            polyline(&mut pb, &[12.5, 21.0, 16.5, 11.0, 20.5, 21.0]);
            polyline(&mut pb, &[14.0, 17.5, 19.0, 17.5]);
        }
        PanelIcon::Clear => {
            circle(&mut pb, 12.0, 12.0, 9.0);
            polyline(&mut pb, &[9.0, 9.0, 15.0, 15.0]);
            polyline(&mut pb, &[15.0, 9.0, 9.0, 15.0]);
        }
        PanelIcon::Plus => {
            polyline(&mut pb, &[12.0, 5.0, 12.0, 19.0]);
            polyline(&mut pb, &[5.0, 12.0, 19.0, 12.0]);
        }
        PanelIcon::Trash => {
            polyline(&mut pb, &[4.5, 7.0, 19.5, 7.0]);
            polyline(&mut pb, &[9.5, 7.0, 9.5, 4.5, 14.5, 4.5, 14.5, 7.0]);
            polyline(&mut pb, &[6.5, 7.0, 7.5, 20.0, 16.5, 20.0, 17.5, 7.0]);
            polyline(&mut pb, &[10.5, 10.5, 10.5, 16.5]);
            polyline(&mut pb, &[13.5, 10.5, 13.5, 16.5]);
        }
        PanelIcon::Pen => polyline(
            &mut pb,
            &[
                5.0, 19.0, 5.5, 15.5, 15.5, 5.5, 18.5, 8.5, 8.5, 18.5, 5.0, 19.0,
            ],
        ),
        PanelIcon::Top => {
            polyline(&mut pb, &[6.0, 5.0, 18.0, 5.0]);
            polyline(&mut pb, &[12.0, 20.0, 12.0, 9.0]);
            polyline(&mut pb, &[7.5, 13.0, 12.0, 8.5, 16.5, 13.0]);
        }
        PanelIcon::Split => {
            add_round_rect(&mut pb, 4.0, 5.0, 20.0, 19.0, 2.0);
            polyline(&mut pb, &[12.0, 7.5, 12.0, 16.5]);
            polyline(&mut pb, &[7.0, 12.0, 9.5, 12.0]);
            polyline(&mut pb, &[14.5, 12.0, 17.0, 12.0]);
        }
        PanelIcon::Copy => {
            add_round_rect(&mut pb, 8.5, 8.5, 19.5, 19.5, 2.0);
            polyline(
                &mut pb,
                &[15.5, 8.5, 15.5, 4.5, 4.5, 4.5, 4.5, 15.5, 8.5, 15.5],
            );
        }
        PanelIcon::Save => {
            polyline(&mut pb, &[12.0, 4.0, 12.0, 15.0]);
            polyline(&mut pb, &[7.5, 10.5, 12.0, 15.0, 16.5, 10.5]);
            polyline(&mut pb, &[5.0, 16.0, 5.0, 19.5, 19.0, 19.5, 19.0, 16.0]);
        }
        PanelIcon::Settings => {
            let r = 8.5f32;
            for i in 0..=6 {
                let angle = (30.0 + 60.0 * i as f32).to_radians();
                let x = 12.0 + r * angle.cos();
                let y = 12.0 + r * angle.sin();
                if i == 0 {
                    pb.move_to(x, y);
                } else {
                    pb.line_to(x, y);
                }
            }
            circle(&mut pb, 12.0, 12.0, 3.0);
        }
        PanelIcon::Globe => {
            circle(&mut pb, 12.0, 12.0, 8.5);
            add_oval(&mut pb, 8.2, 3.5, 15.8, 20.5);
            polyline(&mut pb, &[3.5, 12.0, 20.5, 12.0]);
        }
        PanelIcon::Lock => draw_lock_path(&mut pb, false),
        PanelIcon::Unlock => draw_lock_path(&mut pb, true),
        PanelIcon::Check => polyline(&mut pb, &[6.0, 12.5, 10.5, 17.0, 18.5, 8.0]),
        PanelIcon::Info => {
            circle(&mut pb, 12.0, 12.0, 9.0);
            polyline(&mut pb, &[12.0, 11.0, 12.0, 16.5]);
            circle(&mut pb, 12.0, 7.8, 0.3);
        }
        PanelIcon::Home => {
            polyline(&mut pb, &[3.5, 11.0, 12.0, 4.0, 20.5, 11.0]);
            polyline(&mut pb, &[6.0, 9.5, 6.0, 19.5, 18.0, 19.5, 18.0, 9.5]);
            polyline(&mut pb, &[10.0, 19.5, 10.0, 14.5, 14.0, 14.5, 14.0, 19.5]);
        }
        PanelIcon::Book => {
            polyline(&mut pb, &[12.0, 6.5, 12.0, 19.5]);
            polyline(
                &mut pb,
                &[
                    12.0, 6.5, 8.5, 5.0, 3.5, 5.5, 3.5, 18.0, 8.5, 17.5, 12.0, 19.5,
                ],
            );
            polyline(
                &mut pb,
                &[
                    12.0, 6.5, 15.5, 5.0, 20.5, 5.5, 20.5, 18.0, 15.5, 17.5, 12.0, 19.5,
                ],
            );
        }
        PanelIcon::User => {
            circle(&mut pb, 12.0, 8.5, 4.0);
            arc_to(&mut pb, 4.5, 14.0, 19.5, 26.0, 200.0, 140.0, true);
        }
        PanelIcon::Chart => {
            polyline(&mut pb, &[3.5, 20.0, 20.5, 20.0]);
            polyline(&mut pb, &[7.0, 20.0, 7.0, 13.0]);
            polyline(&mut pb, &[12.0, 20.0, 12.0, 5.5]);
            polyline(&mut pb, &[17.0, 20.0, 17.0, 10.0]);
        }
        PanelIcon::Cloud => {
            pb.move_to(17.0, 18.0);
            pb.line_to(6.5, 18.0);
            arc_to(&mut pb, 3.0, 11.0, 10.0, 18.0, 90.0, 180.0, false);
            arc_to(&mut pb, 7.0, 5.0, 17.0, 15.0, 190.0, 150.0, false);
            arc_to(&mut pb, 13.0, 10.0, 21.0, 18.0, 270.0, 180.0, false);
        }
        PanelIcon::Palette => {
            arc_to(&mut pb, 3.5, 3.5, 20.5, 20.5, 60.0, 300.0, true);
            pb.quad_to(14.5, 13.5, 16.5, 16.5);
            circle(&mut pb, 8.0, 10.0, 1.2);
            circle(&mut pb, 12.0, 7.0, 1.2);
            circle(&mut pb, 16.0, 10.0, 1.2);
        }
        PanelIcon::Phrases => {
            polyline(
                &mut pb,
                &[
                    11.0, 17.0, 6.0, 17.0, 3.5, 14.5, 3.5, 6.5, 6.0, 4.0, 18.0, 4.0, 20.5, 6.5,
                    20.5, 14.5, 18.0, 17.0, 11.0, 17.0, 7.0, 20.5, 7.0, 17.0,
                ],
            );
            polyline(&mut pb, &[7.5, 9.0, 16.5, 9.0]);
            polyline(&mut pb, &[7.5, 12.5, 13.5, 12.5]);
        }
        PanelIcon::Tune => {
            polyline(&mut pb, &[4.0, 6.5, 20.0, 6.5]);
            polyline(&mut pb, &[4.0, 12.0, 20.0, 12.0]);
            polyline(&mut pb, &[4.0, 17.5, 20.0, 17.5]);
            circle(&mut pb, 9.0, 6.5, 2.0);
            circle(&mut pb, 15.5, 12.0, 2.0);
            circle(&mut pb, 7.5, 17.5, 2.0);
        }
        PanelIcon::Minus => polyline(&mut pb, &[5.0, 12.0, 19.0, 12.0]),
        PanelIcon::Search => {
            circle(&mut pb, 10.5, 10.5, 6.5);
            polyline(&mut pb, &[15.5, 15.5, 20.0, 20.0]);
        }
        PanelIcon::Device => {
            polyline(
                &mut pb,
                &[4.0, 6.0, 20.0, 6.0, 20.0, 16.0, 4.0, 16.0, 4.0, 6.0],
            );
            polyline(&mut pb, &[9.0, 19.5, 15.0, 19.5]);
            polyline(&mut pb, &[12.0, 16.0, 12.0, 19.5]);
        }
        PanelIcon::Cursor => {
            polyline(&mut pb, &[12.0, 4.0, 12.0, 20.0]);
            polyline(&mut pb, &[8.5, 8.5, 4.5, 12.0, 8.5, 15.5, 8.5, 8.5]);
            polyline(&mut pb, &[15.5, 8.5, 19.5, 12.0, 15.5, 15.5, 15.5, 8.5]);
        }
        PanelIcon::Up => arrow_path(&mut pb, 0.0),
        PanelIcon::Right => arrow_path(&mut pb, 90.0),
        PanelIcon::Down => arrow_path(&mut pb, 180.0),
        PanelIcon::Left => arrow_path(&mut pb, 270.0),
        PanelIcon::Backspace => {
            polyline(
                &mut pb,
                &[
                    9.0, 5.5, 21.0, 5.5, 21.0, 18.5, 9.0, 18.5, 3.0, 12.0, 9.0, 5.5,
                ],
            );
            polyline(&mut pb, &[12.0, 9.5, 17.0, 14.5]);
            polyline(&mut pb, &[17.0, 9.5, 12.0, 14.5]);
        }
        PanelIcon::Cut => {
            circle(&mut pb, 7.0, 17.5, 2.8);
            circle(&mut pb, 17.0, 17.5, 2.8);
            polyline(&mut pb, &[8.8, 15.3, 16.5, 4.5]);
            polyline(&mut pb, &[15.2, 15.3, 7.5, 4.5]);
        }
        PanelIcon::Paste => {
            add_round_rect(&mut pb, 5.0, 5.0, 19.0, 21.0, 2.5);
            add_round_rect(&mut pb, 9.0, 3.0, 15.0, 7.0, 1.2);
            polyline(&mut pb, &[12.0, 10.5, 12.0, 17.5]);
            polyline(&mut pb, &[8.5, 14.0, 15.5, 14.0]);
        }
        PanelIcon::SelectAll => {
            add_round_rect(&mut pb, 4.5, 4.5, 19.5, 19.5, 2.0);
            polyline(&mut pb, &[8.0, 12.5, 11.0, 15.5, 16.5, 9.0]);
        }
        PanelIcon::ToStart => {
            polyline(&mut pb, &[5.0, 6.0, 5.0, 18.0]);
            polyline(&mut pb, &[19.0, 12.0, 9.0, 12.0]);
            polyline(&mut pb, &[13.0, 8.0, 9.0, 12.0, 13.0, 16.0]);
        }
        PanelIcon::ToEnd => {
            polyline(&mut pb, &[19.0, 6.0, 19.0, 18.0]);
            polyline(&mut pb, &[5.0, 12.0, 15.0, 12.0]);
            polyline(&mut pb, &[11.0, 8.0, 15.0, 12.0, 11.0, 16.0]);
        }
    }

    let scale = size_px / 24.0;
    let transform =
        Transform::from_scale(scale, scale).post_translate(cx - size_px * 0.5, cy - size_px * 0.5);
    let Some(path) = pb.finish().and_then(|p| p.transform(transform)) else {
        return;
    };
    canvas.stroke_path_round(&path, 1.7 * scale, color);
}

/// 绘制青简品牌标（竹青圆角底衬隶意「青」，与安卓 `ic_brand.xml` 同一图形）。
pub fn draw_brand_logo(canvas: &mut Canvas, cx: f32, cy: f32, size_px: f32) {
    let left = cx - size_px * 0.5;
    let top = cy - size_px * 0.5;
    let unit = size_px / 1024.0;

    // 1. H输入 青绿圆角底（#0D9488）
    canvas.fill_round_rect(
        left + 16.0 * unit,
        top + 16.0 * unit,
        992.0 * unit,
        992.0 * unit,
        220.0 * unit,
        Color::rgb(0x0D, 0x94, 0x88),
    );
    // 2. 键帽底座阴影（#063F3B）
    canvas.fill_round_rect(
        left + 144.0 * unit,
        top + 168.0 * unit,
        736.0 * unit,
        728.0 * unit,
        168.0 * unit,
        Color::rgb(0x06, 0x3F, 0x3B),
    );
    // 3. 键帽顶面（#1FA99B）
    canvas.fill_round_rect(
        left + 144.0 * unit,
        top + 128.0 * unit,
        736.0 * unit,
        712.0 * unit,
        168.0 * unit,
        Color::rgb(0x1F, 0xA9, 0x9B),
    );
    // 4. 极简几何 H：薄荷横梁 + 纯白双竖柱
    canvas.fill_round_rect(
        left + 356.0 * unit,
        top + 432.0 * unit,
        312.0 * unit,
        104.0 * unit,
        16.0 * unit,
        Color::rgb(0x99, 0xF6, 0xE4),
    );
    canvas.fill_round_rect(
        left + 304.0 * unit,
        top + 272.0 * unit,
        112.0 * unit,
        424.0 * unit,
        52.0 * unit,
        Color::rgb(0xFF, 0xFF, 0xFF),
    );
    canvas.fill_round_rect(
        left + 608.0 * unit,
        top + 272.0 * unit,
        112.0 * unit,
        424.0 * unit,
        52.0 * unit,
        Color::rgb(0xFF, 0xFF, 0xFF),
    );
}

/// 绘制实心圆（像素坐标）。
pub fn fill_circle(canvas: &mut Canvas, cx: f32, cy: f32, radius: f32, color: Color) {
    if radius <= 0.0 {
        return;
    }
    let mut pb = PathBuilder::new();
    circle(&mut pb, cx, cy, radius);
    if let Some(path) = pb.finish() {
        canvas.fill_path(&path, color, BlendMode::SourceOver);
    }
}

fn polyline(pb: &mut PathBuilder, pts: &[f32]) {
    if pts.len() < 2 {
        return;
    }
    pb.move_to(pts[0], pts[1]);
    for &[x, y] in pts[2..].as_chunks::<2>().0 {
        pb.line_to(x, y);
    }
}

fn circle(pb: &mut PathBuilder, cx: f32, cy: f32, r: f32) {
    add_oval(pb, cx - r, cy - r, cx + r, cy + r);
}

fn add_oval(pb: &mut PathBuilder, left: f32, top: f32, right: f32, bottom: f32) {
    let cx = (left + right) * 0.5;
    let cy = (top + bottom) * 0.5;
    let rx = (right - left) * 0.5;
    let ry = (bottom - top) * 0.5;
    let kx = rx * 0.552_284_8;
    let ky = ry * 0.552_284_8;
    pb.move_to(cx + rx, cy);
    pb.cubic_to(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry);
    pb.cubic_to(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy);
    pb.cubic_to(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry);
    pb.cubic_to(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy);
    pb.close();
}

fn add_round_rect(pb: &mut PathBuilder, left: f32, top: f32, right: f32, bottom: f32, r: f32) {
    let w = right - left;
    let h = bottom - top;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let k = r * 0.552_284_8;
    pb.move_to(left + r, top);
    pb.line_to(right - r, top);
    pb.cubic_to(right - r + k, top, right, top + r - k, right, top + r);
    pb.line_to(right, bottom - r);
    pb.cubic_to(
        right,
        bottom - r + k,
        right - r + k,
        bottom,
        right - r,
        bottom,
    );
    pb.line_to(left + r, bottom);
    pb.cubic_to(left + r - k, bottom, left, bottom - r + k, left, bottom - r);
    pb.line_to(left, top + r);
    pb.cubic_to(left, top + r - k, left + r - k, top, left + r, top);
    pb.close();
}

/// 椭圆弧（完全匹配 Android `Path.arcTo(oval, startDeg, sweepDeg, forceMoveTo)` 角度约定：
/// 0° 在右侧 +x，顺时针增大，y 轴向下）。
#[allow(clippy::too_many_arguments)]
fn arc_to(
    pb: &mut PathBuilder,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    start_deg: f32,
    sweep_deg: f32,
    force_move_to: bool,
) {
    let cx = (left + right) * 0.5;
    let cy = (top + bottom) * 0.5;
    let rx = (right - left) * 0.5;
    let ry = (bottom - top) * 0.5;
    let segments = ((sweep_deg.abs() / 45.0).ceil() as usize).max(1);
    let step = sweep_deg.to_radians() / segments as f32;
    let mut a0 = start_deg.to_radians();

    let sx = cx + rx * a0.cos();
    let sy = cy + ry * a0.sin();
    if force_move_to {
        pb.move_to(sx, sy);
    } else {
        pb.line_to(sx, sy);
    }

    for _ in 0..segments {
        let a1 = a0 + step;
        let alpha = (4.0 / 3.0) * (step * 0.25).tan();
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());
        let x1 = cx + rx * (c0 - alpha * s0);
        let y1 = cy + ry * (s0 + alpha * c0);
        let x2 = cx + rx * (c1 + alpha * s1);
        let y2 = cy + ry * (s1 - alpha * c1);
        let x3 = cx + rx * c1;
        let y3 = cy + ry * s1;
        pb.cubic_to(x1, y1, x2, y2, x3, y3);
        a0 = a1;
    }
}

fn draw_lock_path(pb: &mut PathBuilder, open: bool) {
    add_round_rect(pb, 5.5, 11.0, 18.5, 20.0, 2.0);
    if open {
        arc_to(pb, 8.5, 4.0, 15.5, 12.0, 180.0, 160.0, true);
    } else {
        pb.move_to(8.5, 11.0);
        pb.line_to(8.5, 8.0);
        arc_to(pb, 8.5, 4.0, 15.5, 12.0, 180.0, 180.0, false);
        pb.line_to(15.5, 11.0);
    }
    polyline(pb, &[12.0, 14.5, 12.0, 16.5]);
}

fn arrow_path(pb: &mut PathBuilder, degrees: f32) {
    let base: [(f32, f32); 8] = [
        (12.0, 4.0),
        (19.5, 11.5),
        (15.0, 11.5),
        (15.0, 19.5),
        (9.0, 19.5),
        (9.0, 11.5),
        (4.5, 11.5),
        (12.0, 4.0),
    ];
    let rad = degrees.to_radians();
    let (cos, sin) = (rad.cos(), rad.sin());
    for (i, &(x, y)) in base.iter().enumerate() {
        let dx = x - 12.0;
        let dy = y - 12.0;
        let rx = 12.0 + dx * cos - dy * sin;
        let ry = 12.0 + dx * sin + dy * cos;
        if i == 0 {
            pb.move_to(rx, ry);
        } else {
            pb.line_to(rx, ry);
        }
    }
}
