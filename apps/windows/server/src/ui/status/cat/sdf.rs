//! 2D 打字小猫抗锯齿 SDF 软件光栅化基础图元（预乘 BGRA）。

#[inline]
pub(super) fn blend_px(pixels: &mut [u8], w: i32, x: i32, y: i32, rgb: [u8; 3], cov: f32) {
    let a = cov.clamp(0.0, 1.0);
    if a <= 0.001 {
        return;
    }
    let idx = ((y * w + x) * 4) as usize;
    let inv = 1.0 - a;
    let db = pixels[idx] as f32;
    let dg = pixels[idx + 1] as f32;
    let dr = pixels[idx + 2] as f32;
    let da = pixels[idx + 3] as f32 / 255.0;
    pixels[idx] = (rgb[2] as f32 * a + db * inv).round().clamp(0.0, 255.0) as u8;
    pixels[idx + 1] = (rgb[1] as f32 * a + dg * inv).round().clamp(0.0, 255.0) as u8;
    pixels[idx + 2] = (rgb[0] as f32 * a + dr * inv).round().clamp(0.0, 255.0) as u8;
    let out_a = a + da * inv;
    pixels[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

#[inline]
fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round() as u8,
    ]
}

pub(super) fn fill_circle(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    cx: f32,
    cy: f32,
    r: f32,
    rgb: [u8; 3],
) {
    let x0 = (cx - r - 1.5).floor().max(0.0) as i32;
    let y0 = (cy - r - 1.5).floor().max(0.0) as i32;
    let x1 = (cx + r + 1.5).ceil().min((w - 1) as f32) as i32;
    let y1 = (cy + r + 1.5).ceil().min((h - 1) as f32) as i32;
    for y in y0..=y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            let d = (dx * dx + dy * dy).sqrt() - r;
            blend_px(pixels, w, x, y, rgb, 0.5 - d);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn fill_ellipse_alpha(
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
        let dy = (y as f32 + 0.5 - cy) / ry;
        for x in x0..=x1 {
            let dx = (x as f32 + 0.5 - cx) / rx;
            let d = ((dx * dx + dy * dy).sqrt() - 1.0) * rx.min(ry);
            blend_px(pixels, w, x, y, rgb, (0.5 - d).clamp(0.0, 1.0) * alpha);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn fill_stroke_ellipse(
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
    fill_grad_stroke_ellipse(pixels, w, h, cx, cy, rx, ry, fill, fill, stroke, stroke_w);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn fill_grad_stroke_ellipse(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    fill_top: [u8; 3],
    fill_bot: [u8; 3],
    stroke: [u8; 3],
    stroke_w: f32,
) {
    let pad = stroke_w + 2.0;
    let x0 = (cx - rx - pad).floor().max(0.0) as i32;
    let y0 = (cy - ry - pad).floor().max(0.0) as i32;
    let x1 = (cx + rx + pad).ceil().min((w - 1) as f32) as i32;
    let y1 = (cy + ry + pad).ceil().min((h - 1) as f32) as i32;
    let k = rx.min(ry);
    for y in y0..=y1 {
        let py = y as f32 + 0.5;
        let t = ((py - (cy - ry)) / (2.0 * ry).max(1.0)).clamp(0.0, 1.0);
        let fill = lerp_rgb(fill_top, fill_bot, t);
        let dy = (py - cy) / ry;
        for x in x0..=x1 {
            let dx = (x as f32 + 0.5 - cx) / rx;
            let d = ((dx * dx + dy * dy).sqrt() - 1.0) * k;
            let outer = (0.5 - (d - stroke_w * 0.5)).clamp(0.0, 1.0);
            let inner = (0.5 - (d + stroke_w * 0.5)).clamp(0.0, 1.0);
            if outer > 0.001 {
                blend_px(pixels, w, x, y, stroke, outer);
            }
            if inner > 0.001 {
                blend_px(pixels, w, x, y, fill, inner);
            }
        }
    }
}

fn rrect_sdf(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hx - r);
    let qy = (py - cy).abs() - (hy - r);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

#[allow(clippy::too_many_arguments)]
pub(super) fn fill_rrect(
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
    fill_rrect_alpha(pixels, w, h, x, y, rw, rh, r, rgb, 1.0);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn fill_rrect_alpha(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    x: f32,
    y: f32,
    rw: f32,
    rh: f32,
    r: f32,
    rgb: [u8; 3],
    alpha: f32,
) {
    let cx = x + rw * 0.5;
    let cy = y + rh * 0.5;
    let hx = rw * 0.5;
    let hy = rh * 0.5;
    let r = r.min(hx).min(hy);
    let x0 = (x - 1.5).floor().max(0.0) as i32;
    let y0 = (y - 1.5).floor().max(0.0) as i32;
    let x1 = (x + rw + 1.5).ceil().min((w - 1) as f32) as i32;
    let y1 = (y + rh + 1.5).ceil().min((h - 1) as f32) as i32;
    for py in y0..=y1 {
        for px in x0..=x1 {
            let d = rrect_sdf(px as f32 + 0.5, py as f32 + 0.5, cx, cy, hx, hy, r);
            blend_px(pixels, w, px, py, rgb, (0.5 - d).clamp(0.0, 1.0) * alpha);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn fill_stroke_rrect(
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
    fill_grad_stroke_rrect(pixels, w, h, x, y, rw, rh, r, fill, fill, stroke, stroke_w);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn fill_grad_stroke_rrect(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    x: f32,
    y: f32,
    rw: f32,
    rh: f32,
    r: f32,
    fill_top: [u8; 3],
    fill_bot: [u8; 3],
    stroke: [u8; 3],
    stroke_w: f32,
) {
    let cx = x + rw * 0.5;
    let cy = y + rh * 0.5;
    let hx = rw * 0.5;
    let hy = rh * 0.5;
    let r = r.min(hx).min(hy);
    let pad = stroke_w + 2.0;
    let x0 = (x - pad).floor().max(0.0) as i32;
    let y0 = (y - pad).floor().max(0.0) as i32;
    let x1 = (x + rw + pad).ceil().min((w - 1) as f32) as i32;
    let y1 = (y + rh + pad).ceil().min((h - 1) as f32) as i32;
    for py in y0..=y1 {
        let fy = py as f32 + 0.5;
        let t = ((fy - y) / rh.max(1.0)).clamp(0.0, 1.0);
        let fill = lerp_rgb(fill_top, fill_bot, t);
        for px in x0..=x1 {
            let d = rrect_sdf(px as f32 + 0.5, fy, cx, cy, hx, hy, r);
            let outer = (0.5 - (d - stroke_w * 0.5)).clamp(0.0, 1.0);
            let inner = (0.5 - (d + stroke_w * 0.5)).clamp(0.0, 1.0);
            if outer > 0.001 {
                blend_px(pixels, w, px, py, stroke, outer);
            }
            if inner > 0.001 {
                blend_px(pixels, w, px, py, fill, inner);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn fill_stroke_rrect_alpha(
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
    alpha: f32,
) {
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.002 {
        return;
    }
    let cx = x + rw * 0.5;
    let cy = y + rh * 0.5;
    let hx = rw * 0.5;
    let hy = rh * 0.5;
    let r = r.min(hx).min(hy);
    let pad = stroke_w + 2.0;
    let x0 = (x - pad).floor().max(0.0) as i32;
    let y0 = (y - pad).floor().max(0.0) as i32;
    let x1 = (x + rw + pad).ceil().min((w - 1) as f32) as i32;
    let y1 = (y + rh + pad).ceil().min((h - 1) as f32) as i32;
    for py in y0..=y1 {
        let fy = py as f32 + 0.5;
        for px in x0..=x1 {
            let d = rrect_sdf(px as f32 + 0.5, fy, cx, cy, hx, hy, r);
            let outer = (0.5 - (d - stroke_w * 0.5)).clamp(0.0, 1.0);
            let inner = (0.5 - (d + stroke_w * 0.5)).clamp(0.0, 1.0);
            let ring = (outer - inner).max(0.0);
            if ring > 0.001 {
                blend_px(pixels, w, px, py, stroke, ring * alpha);
            }
            if inner > 0.001 {
                blend_px(pixels, w, px, py, fill, inner * alpha);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn stroke_circle_alpha(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    cx: f32,
    cy: f32,
    r: f32,
    stroke_w: f32,
    rgb: [u8; 3],
    alpha: f32,
) {
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.002 {
        return;
    }
    let half = stroke_w * 0.5;
    let pad = r + half + 1.5;
    let x0 = (cx - pad).floor().max(0.0) as i32;
    let y0 = (cy - pad).floor().max(0.0) as i32;
    let x1 = (cx + pad).ceil().min((w - 1) as f32) as i32;
    let y1 = (cy + pad).ceil().min((h - 1) as f32) as i32;
    for y in y0..=y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            let dist = ((dx * dx + dy * dy).sqrt() - r).abs() - half;
            let cov = (0.5 - dist).clamp(0.0, 1.0) * alpha;
            if cov > 0.001 {
                blend_px(pixels, w, x, y, rgb, cov);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_segment(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    thickness: f32,
    rgb: [u8; 3],
) {
    draw_segment_alpha(pixels, w, h, ax, ay, bx, by, thickness, rgb, 1.0);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_segment_alpha(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    thickness: f32,
    rgb: [u8; 3],
    alpha: f32,
) {
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.002 {
        return;
    }
    let r = thickness * 0.5;
    let x0 = (ax.min(bx) - r - 1.5).floor().max(0.0) as i32;
    let y0 = (ay.min(by) - r - 1.5).floor().max(0.0) as i32;
    let x1 = (ax.max(bx) + r + 1.5).ceil().min((w - 1) as f32) as i32;
    let y1 = (ay.max(by) + r + 1.5).ceil().min((h - 1) as f32) as i32;
    let vx = bx - ax;
    let vy = by - ay;
    let len_sq = (vx * vx + vy * vy).max(1e-6);
    for y in y0..=y1 {
        let py = y as f32 + 0.5;
        for x in x0..=x1 {
            let px = x as f32 + 0.5;
            let t = (((px - ax) * vx + (py - ay) * vy) / len_sq).clamp(0.0, 1.0);
            let dx = px - (ax + vx * t);
            let dy = py - (ay + vy * t);
            let d = (dx * dx + dy * dy).sqrt() - r;
            blend_px(pixels, w, x, y, rgb, (0.5 - d).clamp(0.0, 1.0) * alpha);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_ear(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    cx: f32,
    cy: f32,
    fill: [u8; 3],
    stroke: [u8; 3],
    inner: [u8; 3],
    stroke_w: f32,
) {
    let pad = stroke_w + 3.0;
    let x0 = (ax.min(bx).min(cx) - pad).floor().max(0.0) as i32;
    let y0 = (ay.min(by).min(cy) - pad).floor().max(0.0) as i32;
    let x1 = (ax.max(bx).max(cx) + pad).ceil().min((w - 1) as f32) as i32;
    let y1 = (ay.max(by).max(cy) + pad).ceil().min((h - 1) as f32) as i32;
    let mx = (ax + bx + cx) / 3.0;
    let my = (ay + by + cy) / 3.0;
    let ia = (mx + (ax - mx) * 0.54, my + (ay - my) * 0.54);
    let ib = (mx + (bx - mx) * 0.54, my + (by - my) * 0.54);
    let ic = (mx + (cx - mx) * 0.54, my + (cy - my) * 0.54);
    for y in y0..=y1 {
        let py = y as f32 + 0.5;
        for x in x0..=x1 {
            let px = x as f32 + 0.5;
            let d = tri_sdf(px, py, ax, ay, bx, by, cx, cy) - 1.6;
            let outer_cov = (0.5 - (d - stroke_w * 0.5)).clamp(0.0, 1.0);
            let fill_cov = (0.5 - (d + stroke_w * 0.5)).clamp(0.0, 1.0);
            if outer_cov > 0.001 {
                blend_px(pixels, w, x, y, stroke, outer_cov);
            }
            if fill_cov > 0.001 {
                blend_px(pixels, w, x, y, fill, fill_cov);
            }
            let di = tri_sdf(px, py, ia.0, ia.1, ib.0, ib.1, ic.0, ic.1) - 0.8;
            let ear_cov = (0.5 - di).clamp(0.0, 1.0);
            if ear_cov > 0.001 {
                blend_px(pixels, w, x, y, inner, ear_cov * 0.88);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn fill_triangle_alpha(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    cx: f32,
    cy: f32,
    rgb: [u8; 3],
    alpha: f32,
) {
    let x0 = (ax.min(bx).min(cx) - 2.0).floor().max(0.0) as i32;
    let y0 = (ay.min(by).min(cy) - 2.0).floor().max(0.0) as i32;
    let x1 = (ax.max(bx).max(cx) + 2.0).ceil().min((w - 1) as f32) as i32;
    let y1 = (ay.max(by).max(cy) + 2.0).ceil().min((h - 1) as f32) as i32;
    for y in y0..=y1 {
        let py = y as f32 + 0.5;
        for x in x0..=x1 {
            let px = x as f32 + 0.5;
            let d = tri_sdf(px, py, ax, ay, bx, by, cx, cy);
            blend_px(pixels, w, x, y, rgb, (0.5 - d).clamp(0.0, 1.0) * alpha);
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
