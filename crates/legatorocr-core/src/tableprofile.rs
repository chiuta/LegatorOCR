//! Table profile: calibrate a fixed phone-over-table rig once and reuse the result for every
//! shot. One photograph of a blank sheet of known size lying where the books will lie gives
//! (1) the lens's radial distortion, from how much the sheet's straight edges bow, (2) the
//! perspective of the table plane, from the sheet's corners, (3) the true resolution, from the
//! sheet's size, and (4) the lighting fall-off, from how bright the blank paper is across the
//! sheet. `apply` then undistorts, squares up, flat-fields and stamps the resolution on any shot
//! taken with the same rig, instead of estimating perspective and resolution page by page.
//!
//! Limits: valid only while phone, zoom and lamp stay where they were (a moved phone gives a
//! wrong result silently; re-shoot the sheet when in doubt); the plane is the table top, so a
//! thick book's pages, which lie higher, come out slightly larger than the stamped resolution
//! says (about thickness / camera height); one distortion coefficient (k1), enough for the mild
//! barrel of phone main cameras, not for wide-angle lenses; the lighting map covers the sheet
//! and is held constant beyond its edges.

use crate::transform::{estimate_background, gray_of};
use image::{GrayImage, RgbImage};
use rayon::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct TableProfile {
    pub img_w: u32,
    pub img_h: u32,
    /// Radial term: distorted = centre + (ideal - centre) * (1 + k1 * r^2), r in half-diagonals.
    pub k1: f64,
    /// Sheet corners TL, TR, BR, BL in ideal (undistorted) pixels.
    pub quad: [(f64, f64); 4],
    /// Sheet width and height in mm, as it lies in the picture.
    pub paper_mm: (f64, f64),
    pub dpi: f64,
    pub gw: u32,
    pub gh: u32,
    /// Brightness of blank paper relative to its brightest part, `gw * gh` values, row by row,
    /// over the sheet without a 4 % rim.
    pub gain: Vec<f32>,
}

const RIM: f64 = 0.04;

fn distort(p: (f64, f64), c: (f64, f64), d: f64, k1: f64) -> (f64, f64) {
    let (x, y) = ((p.0 - c.0) / d, (p.1 - c.1) / d);
    let s = 1.0 + k1 * (x * x + y * y);
    (c.0 + x * s * d, c.1 + y * s * d)
}

fn undistort(p: (f64, f64), c: (f64, f64), d: f64, k1: f64) -> (f64, f64) {
    let (x, y) = ((p.0 - c.0) / d, (p.1 - c.1) / d);
    let rd = (x * x + y * y).sqrt();
    let mut ru = rd;
    for _ in 0..12 {
        ru = rd / (1.0 + k1 * ru * ru);
    }
    let s = if rd > 1e-12 { ru / rd } else { 1.0 };
    (c.0 + x * s * d, c.1 + y * s * d)
}

/// 3x3 projective map (row-major) taking `src[i]` to `dst[i]`.
pub fn homography(src: [(f64, f64); 4], dst: [(f64, f64); 4]) -> Option<[f64; 9]> {
    let mut m = [[0.0f64; 9]; 8];
    for i in 0..4 {
        let ((x, y), (u, v)) = (src[i], dst[i]);
        m[2 * i] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];
        m[2 * i + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
    }
    for c in 0..8 {
        let p = (c..8).max_by(|a, b| m[*a][c].abs().total_cmp(&m[*b][c].abs()))?;
        if m[p][c].abs() < 1e-10 {
            return None;
        }
        m.swap(c, p);
        for r in 0..8 {
            if r != c {
                let k = m[r][c] / m[c][c];
                for j in c..9 {
                    m[r][j] -= k * m[c][j];
                }
            }
        }
    }
    let mut hm = [0.0; 9];
    for i in 0..8 {
        hm[i] = m[i][8] / m[i][i];
    }
    hm[8] = 1.0;
    Some(hm)
}

fn project(h: &[f64; 9], p: (f64, f64)) -> (f64, f64) {
    let w = h[6] * p.0 + h[7] * p.1 + h[8];
    (
        (h[0] * p.0 + h[1] * p.1 + h[2]) / w,
        (h[3] * p.0 + h[4] * p.1 + h[5]) / w,
    )
}

/// Total-least-squares line through points: (point on line, unit direction, sum of squared distances).
fn fit_line(p: &[(f64, f64)]) -> ((f64, f64), (f64, f64), f64) {
    let n = p.len() as f64;
    let (mx, my) = (
        p.iter().map(|q| q.0).sum::<f64>() / n,
        p.iter().map(|q| q.1).sum::<f64>() / n,
    );
    let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
    for q in p {
        let (dx, dy) = (q.0 - mx, q.1 - my);
        sxx += dx * dx;
        sxy += dx * dy;
        syy += dy * dy;
    }
    let th = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    let (c, s) = (th.cos(), th.sin());
    let res = sxx * s * s - 2.0 * sxy * s * c + syy * c * c;
    ((mx, my), (c, s), res.max(0.0))
}

fn intersect(a: ((f64, f64), (f64, f64)), b: ((f64, f64), (f64, f64))) -> Option<(f64, f64)> {
    let ((px, py), (dx, dy)) = a;
    let ((qx, qy), (ex, ey)) = b;
    let den = dx * ey - dy * ex;
    if den.abs() < 1e-9 {
        return None;
    }
    let t = ((qx - px) * ey - (qy - py) * ex) / den;
    Some((px + t * dx, py + t * dy))
}

fn sample(g: &GrayImage, x: f64, y: f64) -> Option<f64> {
    let (x0, y0) = (x.floor(), y.floor());
    if x0 < 0.0 || y0 < 0.0 || x0 + 1.0 >= g.width() as f64 || y0 + 1.0 >= g.height() as f64 {
        return None;
    }
    let (fx, fy) = (x - x0, y - y0);
    let p = |dx: u32, dy: u32| g.get_pixel(x0 as u32 + dx, y0 as u32 + dy)[0] as f64;
    Some(
        p(0, 0) * (1.0 - fx) * (1.0 - fy)
            + p(1, 0) * fx * (1.0 - fy)
            + p(0, 1) * (1.0 - fx) * fy
            + p(1, 1) * fx * fy,
    )
}

/// Rough corners (TL, TR, BR, BL) of the largest bright area: the blank sheet on a darker table.
/// Unlike `perspective::find_page_quad` it accepts a sheet that is already square to the frame
/// and one that fills only a small part of it.
fn sheet_quad(g: &GrayImage) -> Option<[(f64, f64); 4]> {
    let (w, h) = g.dimensions();
    if w < 64 || h < 64 {
        return None;
    }
    let f = (w.max(h) / 480).max(1);
    let small = crate::transform::downscale_gray(g, f);
    let (sw, sh) = (small.width() as usize, small.height() as usize);
    // Otsu threshold
    let mut hist = [0f64; 256];
    for v in small.as_raw() {
        hist[*v as usize] += 1.0;
    }
    let total: f64 = hist.iter().sum();
    let sum_all: f64 = hist.iter().enumerate().map(|(i, c)| i as f64 * c).sum();
    let (mut wb, mut sb, mut best, mut thr) = (0.0, 0.0, -1.0, 127usize);
    for (i, c) in hist.iter().enumerate() {
        wb += c;
        sb += i as f64 * c;
        let wf = total - wb;
        if wb == 0.0 || wf == 0.0 {
            continue;
        }
        let between = wb * wf * (sb / wb - (sum_all - sb) / wf).powi(2);
        if between > best {
            (best, thr) = (between, i);
        }
    }
    let raw = small.as_raw();
    let mask: Vec<bool> = raw.iter().map(|v| *v as usize > thr).collect();
    let mut seen = vec![false; mask.len()];
    let mut biggest: Vec<usize> = Vec::new();
    for s in 0..mask.len() {
        if !mask[s] || seen[s] {
            continue;
        }
        let (mut comp, mut stack) = (Vec::new(), vec![s]);
        seen[s] = true;
        while let Some(p) = stack.pop() {
            comp.push(p);
            let (x, y) = (p % sw, p / sw);
            for (nx, ny) in [
                (x.wrapping_sub(1), y),
                (x + 1, y),
                (x, y.wrapping_sub(1)),
                (x, y + 1),
            ] {
                if nx < sw && ny < sh {
                    let q = ny * sw + nx;
                    if mask[q] && !seen[q] {
                        seen[q] = true;
                        stack.push(q);
                    }
                }
            }
        }
        if comp.len() > biggest.len() {
            biggest = comp;
        }
    }
    if biggest.len() * 20 < sw * sh {
        return None; // under 5 % of the frame: not a sheet
    }
    // the sheet must not touch the frame (its edges are what is measured)
    let touches = biggest
        .iter()
        .filter(|p| *p % sw == 0 || *p % sw == sw - 1 || *p / sw == 0 || *p / sw == sh - 1)
        .count();
    if touches * 50 > biggest.len().isqrt() * 4 * 50 / 10 {
        return None;
    }
    let key = |p: &usize, sx: i64, sy: i64| (*p % sw) as i64 * sx + (*p / sw) as i64 * sy;
    let pick = |sx: i64, sy: i64| biggest.iter().min_by_key(|p| key(p, sx, sy)).copied();
    let (tl, tr, br, bl) = (pick(1, 1)?, pick(-1, 1)?, pick(-1, -1)?, pick(1, -1)?);
    let pt = |p: usize| (p % sw) as f64;
    let py = |p: usize| (p / sw) as f64;
    let ff = f as f64;
    let q = [
        (pt(tl) * ff, py(tl) * ff),
        ((pt(tr) + 1.0) * ff, py(tr) * ff),
        ((pt(br) + 1.0) * ff, (py(br) + 1.0) * ff),
        (pt(bl) * ff, (py(bl) + 1.0) * ff),
    ];
    let area = (0..4)
        .map(|i| q[i].0 * q[(i + 1) % 4].1 - q[(i + 1) % 4].0 * q[i].1)
        .sum::<f64>()
        .abs()
        / 2.0;
    // a clean quadrilateral: the bright area fills the quad through its corners
    if (biggest.len() as f64) * ff * ff < 0.85 * area || area < 0.05 * (w as f64 * h as f64) {
        return None;
    }
    Some(q)
}

/// Points on the sheet's four edges (top, right, bottom, left), located to a fraction of a pixel.
fn edge_points(g: &GrayImage, q: [(f64, f64); 4]) -> [Vec<(f64, f64)>; 4] {
    let diag = ((g.width() as f64).powi(2) + (g.height() as f64).powi(2)).sqrt();
    let reach = (diag * 0.02).max(6.0);
    let mut out: [Vec<(f64, f64)>; 4] = Default::default();
    for (i, pts) in out.iter_mut().enumerate() {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt().max(1.0);
        let (nx, ny) = (-(b.1 - a.1) / len, (b.0 - a.0) / len);
        for k in 0..48 {
            let t = 0.08 + 0.84 * k as f64 / 47.0;
            let (cx, cy) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            let mut best: Option<(f64, f64)> = None;
            let mut s = -reach;
            let mut prof = Vec::new();
            while s <= reach {
                if let (Some(p), Some(n)) = (
                    sample(g, cx + nx * (s - 1.5), cy + ny * (s - 1.5)),
                    sample(g, cx + nx * (s + 1.5), cy + ny * (s + 1.5)),
                ) {
                    prof.push((s, (n - p).abs()));
                }
                s += 0.5;
            }
            for w in prof.windows(3) {
                if w[1].1 >= w[0].1
                    && w[1].1 >= w[2].1
                    && w[1].1 > 12.0
                    && best.is_none_or(|b| w[1].1 > b.1)
                {
                    // parabola through the three samples for the peak position
                    let den = w[0].1 - 2.0 * w[1].1 + w[2].1;
                    let off = if den.abs() > 1e-9 {
                        0.25 * (w[0].1 - w[2].1) / den
                    } else {
                        0.0
                    };
                    best = Some((w[1].0 + off, w[1].1));
                }
            }
            if let Some((s, _)) = best {
                pts.push((cx + nx * s, cy + ny * s));
            }
        }
    }
    out
}

/// Measure a rig from one photograph of a blank sheet of `paper_mm` (width, height, either way
/// round) on the table. `None` when no sheet outline is found.
pub fn make(target: &RgbImage, paper_mm: (f32, f32)) -> Option<TableProfile> {
    let (w, h) = target.dimensions();
    let g = gray_of(target);
    let qd = sheet_quad(&g)?;
    let edges = edge_points(&g, qd);
    if edges.iter().any(|e| e.len() < 12) {
        return None;
    }
    let c = (w as f64 / 2.0, h as f64 / 2.0);
    let d = (c.0 * c.0 + c.1 * c.1).sqrt();
    let cost = |k1: f64| -> f64 {
        edges
            .iter()
            .map(|e| {
                fit_line(
                    &e.iter()
                        .map(|p| undistort(*p, c, d, k1))
                        .collect::<Vec<_>>(),
                )
                .2
            })
            .sum()
    };
    let n: usize = edges.iter().map(|e| e.len()).sum();
    let base = cost(0.0);
    let mut k1 = 0.0;
    // edges that are straight to within half a pixel need no lens term
    if (base / n as f64).sqrt() > 0.5 {
        let (mut best, mut bk) = (base, 0.0);
        for i in -60..=60 {
            let k = i as f64 * 0.005;
            let v = cost(k);
            if v < best {
                (best, bk) = (v, k);
            }
        }
        let centre = bk;
        for i in -10..=10 {
            let k = centre + i as f64 * 0.0005;
            let v = cost(k);
            if v < best {
                (best, bk) = (v, k);
            }
        }
        if best < base * 0.6 {
            k1 = bk;
        }
    }
    let lines: Vec<_> = edges
        .iter()
        .map(|e| {
            let l = fit_line(
                &e.iter()
                    .map(|p| undistort(*p, c, d, k1))
                    .collect::<Vec<_>>(),
            );
            (l.0, l.1)
        })
        .collect();
    // corners TL = left x top, TR = top x right, BR = right x bottom, BL = bottom x left
    let quad = [
        intersect(lines[3], lines[0])?,
        intersect(lines[0], lines[1])?,
        intersect(lines[1], lines[2])?,
        intersect(lines[2], lines[3])?,
    ];
    let dist = |a: (f64, f64), b: (f64, f64)| ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
    let (wp, hp) = (
        (dist(quad[0], quad[1]) + dist(quad[3], quad[2])) / 2.0,
        (dist(quad[1], quad[2]) + dist(quad[0], quad[3])) / 2.0,
    );
    let (long, short) = (
        paper_mm.0.max(paper_mm.1) as f64,
        paper_mm.0.min(paper_mm.1) as f64,
    );
    if short <= 0.0 || wp < 32.0 || hp < 32.0 {
        return None;
    }
    let paper = if wp >= hp {
        (long, short)
    } else {
        (short, long)
    };
    // The side lengths of a perspective quad are not the plane's scale; the scale is set in `apply`
    // through the homography. `dpi` here is the resolution the squared-up output gets: the mean
    // picture resolution over the sheet, so the output is neither blown up nor thrown away.
    let dpi = ((wp / paper.0 + hp / paper.1) / 2.0) * 25.4;
    // lighting: blank-paper brightness over the sheet
    let gw = 48u32;
    let gh = ((gw as f64 * paper.1 / paper.0).round() as u32).clamp(8, 256);
    let hm = homography([(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)], quad)?;
    let mut gain = Vec::with_capacity((gw * gh) as usize);
    for j in 0..gh {
        for i in 0..gw {
            let (u, v) = (
                RIM + (1.0 - 2.0 * RIM) * (i as f64 + 0.5) / gw as f64,
                RIM + (1.0 - 2.0 * RIM) * (j as f64 + 0.5) / gh as f64,
            );
            let p = distort(project(&hm, (u, v)), c, d, k1);
            let (mut s, mut cnt) = (0.0, 0.0);
            for dy in -2..=2 {
                for dx in -2..=2 {
                    if let Some(val) = sample(&g, p.0 + dx as f64 * 2.0, p.1 + dy as f64 * 2.0) {
                        s += val;
                        cnt += 1.0;
                    }
                }
            }
            gain.push(if cnt > 0.0 { (s / cnt) as f32 } else { 0.0 });
        }
    }
    let mut sorted = gain.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let top = sorted[sorted.len() * 95 / 100].max(1.0);
    for v in &mut gain {
        *v = (*v / top).clamp(0.3, 1.0);
    }
    Some(TableProfile {
        img_w: w,
        img_h: h,
        k1,
        quad,
        paper_mm: paper,
        dpi,
        gw,
        gh,
        gain,
    })
}

fn gain_at(p: &TableProfile, u: f64, v: f64) -> f32 {
    let gx = (((u - RIM) / (1.0 - 2.0 * RIM)) * p.gw as f64 - 0.5).clamp(0.0, p.gw as f64 - 1.0);
    let gy = (((v - RIM) / (1.0 - 2.0 * RIM)) * p.gh as f64 - 0.5).clamp(0.0, p.gh as f64 - 1.0);
    let (x0, y0) = (gx.floor() as usize, gy.floor() as usize);
    let (x1, y1) = (
        (x0 + 1).min(p.gw as usize - 1),
        (y0 + 1).min(p.gh as usize - 1),
    );
    let (fx, fy) = ((gx - x0 as f64) as f32, (gy - y0 as f64) as f32);
    let at = |x: usize, y: usize| p.gain[y * p.gw as usize + x];
    at(x0, y0) * (1.0 - fx) * (1.0 - fy)
        + at(x1, y0) * fx * (1.0 - fy)
        + at(x0, y1) * (1.0 - fx) * fy
        + at(x1, y1) * fx * fy
}

/// A shot from the same rig, undistorted, squared up to the table plane, evenly lit; and the
/// resolution of the result in dpi. `None` when the picture's shape is not the profile's.
pub fn apply(img: &RgbImage, p: &TableProfile) -> Option<(RgbImage, u32)> {
    let (w, h) = img.dimensions();
    let s = w as f64 / p.img_w as f64;
    if p.img_w == 0
        || p.gain.len() != (p.gw * p.gh) as usize
        || p.gw == 0
        || ((h as f64 / p.img_h as f64) / s - 1.0).abs() > 0.01
    {
        return None;
    }
    let dpi = p.dpi * s;
    let (wp, hp) = (p.paper_mm.0 / 25.4 * dpi, p.paper_mm.1 / 25.4 * dpi);
    let quad = p.quad.map(|q| (q.0 * s, q.1 * s));
    // plane (pixels at `dpi`, sheet at 0,0 .. wp,hp) -> ideal picture pixels, and back
    let to_img = homography([(0.0, 0.0), (wp, 0.0), (wp, hp), (0.0, hp)], quad)?;
    let to_plane = homography(quad, [(0.0, 0.0), (wp, 0.0), (wp, hp), (0.0, hp)])?;
    let c = (w as f64 / 2.0, h as f64 / 2.0);
    let d = (c.0 * c.0 + c.1 * c.1).sqrt();
    // where the whole frame lands on the plane
    let corners = [
        (0.0, 0.0),
        (w as f64 - 1.0, 0.0),
        (w as f64 - 1.0, h as f64 - 1.0),
        (0.0, h as f64 - 1.0),
    ]
    .map(|q| project(&to_plane, undistort(q, c, d, p.k1)));
    if corners.iter().any(|q| !q.0.is_finite() || !q.1.is_finite()) {
        return None;
    }
    let (x0, x1) = (
        corners.iter().map(|q| q.0).fold(f64::MAX, f64::min),
        corners.iter().map(|q| q.0).fold(f64::MIN, f64::max),
    );
    let (y0, y1) = (
        corners.iter().map(|q| q.1).fold(f64::MAX, f64::min),
        corners.iter().map(|q| q.1).fold(f64::MIN, f64::max),
    );
    let (ow, oh) = ((x1 - x0).round(), (y1 - y0).round());
    if !(16.0..=(w as f64 * 2.0)).contains(&ow) || !(16.0..=(h as f64 * 2.0)).contains(&oh) {
        return None;
    }
    let (ow, oh) = (ow as u32, oh as u32);
    let fill = estimate_background(img);
    let raw = img.as_raw();
    let mut out = RgbImage::from_pixel(ow, oh, fill);
    out.par_chunks_mut(ow as usize * 3)
        .enumerate()
        .for_each(|(y, row)| {
            for x in 0..ow as usize {
                let pl = (x as f64 + x0, y as f64 + y0);
                let (sx, sy) = distort(project(&to_img, pl), c, d, p.k1);
                let (fx0, fy0) = (sx.floor(), sy.floor());
                if fx0 < 0.0 || fy0 < 0.0 || fx0 + 1.0 >= w as f64 || fy0 + 1.0 >= h as f64 {
                    continue;
                }
                let (fx, fy) = (sx - fx0, sy - fy0);
                let i = (fy0 as usize * w as usize + fx0 as usize) * 3;
                let j = i + w as usize * 3;
                let gn = gain_at(p, pl.0 / wp, pl.1 / hp) as f64;
                for ch in 0..3 {
                    let v = raw[i + ch] as f64 * (1.0 - fx) * (1.0 - fy)
                        + raw[i + 3 + ch] as f64 * fx * (1.0 - fy)
                        + raw[j + ch] as f64 * (1.0 - fx) * fy
                        + raw[j + 3 + ch] as f64 * fx * fy;
                    row[x * 3 + ch] = (v / gn).round().clamp(0.0, 255.0) as u8;
                }
            }
        });
    Some((out, dpi.round().max(1.0) as u32))
}

impl TableProfile {
    pub fn to_text(&self) -> String {
        let q: Vec<String> = self
            .quad
            .iter()
            .map(|p| format!("{:.3},{:.3}", p.0, p.1))
            .collect();
        let g: Vec<String> = self.gain.iter().map(|v| format!("{v:.4}")).collect();
        format!(
            "# LegatorOCR table profile (made by --table-profile-make; valid while phone, zoom and lamp stay put)\nschema = legatorocr.table-profile/1\nimage = {}x{}\nk1 = {:.6}\nquad = {}\npaper_mm = {:.2}x{:.2}\ndpi = {:.2}\ngrid = {}x{}\ngain = {}\n",
            self.img_w, self.img_h, self.k1, q.join(" "), self.paper_mm.0, self.paper_mm.1, self.dpi, self.gw, self.gh, g.join(" ")
        )
    }

    pub fn parse(text: &str) -> Option<TableProfile> {
        let get = |k: &str| {
            text.lines()
                .filter(|l| !l.trim_start().starts_with('#'))
                .find_map(|l| {
                    let (a, b) = l.split_once('=')?;
                    (a.trim() == k).then(|| b.trim().to_string())
                })
        };
        if get("schema")? != "legatorocr.table-profile/1" {
            return None;
        }
        let pair = |s: &str, sep: char| -> Option<(f64, f64)> {
            let (a, b) = s.split_once(sep)?;
            Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
        };
        let (iw, ih) = pair(&get("image")?, 'x')?;
        let qv: Vec<(f64, f64)> = get("quad")?
            .split_whitespace()
            .map(|s| pair(s, ','))
            .collect::<Option<_>>()?;
        let (gw, gh) = pair(&get("grid")?, 'x')?;
        let gain: Vec<f32> = get("gain")?
            .split_whitespace()
            .map(|s| s.parse().ok())
            .collect::<Option<_>>()?;
        let p = TableProfile {
            img_w: iw as u32,
            img_h: ih as u32,
            k1: get("k1")?.parse().ok()?,
            quad: qv.try_into().ok()?,
            paper_mm: pair(&get("paper_mm")?, 'x')?,
            dpi: get("dpi")?.parse().ok()?,
            gw: gw as u32,
            gh: gh as u32,
            gain,
        };
        let ok = p.img_w >= 16
            && p.img_h >= 16
            && p.gw >= 1
            && p.gh >= 1
            && p.gw <= 1024
            && p.gh <= 1024
            && p.gain.len() == (p.gw * p.gh) as usize
            && p.gain
                .iter()
                .all(|v| v.is_finite() && *v >= 0.05 && *v <= 1.5)
            && p.k1.is_finite()
            && p.k1.abs() <= 0.5
            && p.dpi.is_finite()
            && (10.0..=4800.0).contains(&p.dpi)
            && p.paper_mm.0 > 1.0
            && p.paper_mm.1 > 1.0
            && p.quad.iter().all(|q| q.0.is_finite() && q.1.is_finite());
        ok.then_some(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    /// A rig seen by a camera: a table-plane picture (px at 100 dpi, the A4 sheet at `at`) goes
    /// through a perspective, a k1 distortion and a lighting fall-off.
    fn shoot(plane: &RgbImage, k1: f64, vignette: f64) -> RgbImage {
        let (w, h) = (1000u32, 1400u32);
        // the camera looks at the plane region 0..1100 x 0..1500 with a slight keystone
        let hm = homography(
            [(40.0, 30.0), (960.0, 50.0), (990.0, 1370.0), (10.0, 1350.0)],
            [(0.0, 0.0), (1100.0, 0.0), (1100.0, 1500.0), (0.0, 1500.0)],
        )
        .unwrap();
        let c: (f64, f64) = (500.0, 700.0);
        let d = (c.0 * c.0 + c.1 * c.1).sqrt();
        let mut o = RgbImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let u = undistort((x as f64, y as f64), c, d, k1);
                let (px, py) = project(&hm, u);
                let r2 = ((x as f64 - c.0).powi(2) + (y as f64 - c.1).powi(2)) / (d * d);
                let light = 1.0 - vignette * r2;
                let mut v = [20.0f64; 3];
                if px >= 0.0
                    && py >= 0.0
                    && px + 1.0 < plane.width() as f64
                    && py + 1.0 < plane.height() as f64
                {
                    let p = plane.get_pixel(px.round() as u32, py.round() as u32);
                    v = [p[0] as f64, p[1] as f64, p[2] as f64];
                }
                o.put_pixel(
                    x,
                    y,
                    Rgb([
                        (v[0] * light) as u8,
                        (v[1] * light) as u8,
                        (v[2] * light) as u8,
                    ]),
                );
            }
        }
        o
    }

    /// The table (dark) with an A4 sheet (827 x 1169 px at 100 dpi) at (130, 160), optionally printed.
    fn table(printed: bool) -> RgbImage {
        let mut t = RgbImage::from_pixel(1100, 1500, Rgb([45, 40, 38]));
        for y in 160..160 + 1169 {
            for x in 130..130 + 827 {
                let grid = printed && ((x - 130) % 100 < 4 || (y - 160) % 100 < 4);
                t.put_pixel(
                    x,
                    y,
                    if grid {
                        Rgb([30, 30, 30])
                    } else {
                        Rgb([240, 240, 236])
                    },
                );
            }
        }
        t
    }

    #[test]
    fn a_rig_is_measured_and_a_shot_comes_out_square_flat_and_to_scale() {
        let p = make(&shoot(&table(false), -0.06, 0.35), (210.0, 297.0)).expect("profile");
        assert!((p.k1 + 0.06).abs() < 0.012, "k1 {}", p.k1);
        assert_eq!(p.paper_mm, (210.0, 297.0));
        // the sheet is darker toward the frame's corners
        assert!(
            p.gain[0] < 0.97 && p.gain[(p.gw * p.gh / 2 + p.gw / 2) as usize] > 0.97,
            "{:?} {:?}",
            p.gain[0],
            p.gain[(p.gw * p.gh / 2 + p.gw / 2) as usize]
        );
        let back = TableProfile::parse(&p.to_text()).expect("round trip");
        assert!(
            (back.k1 - p.k1).abs() < 1e-5 && back.gw == p.gw && back.gain.len() == p.gain.len()
        );

        let (out, dpi) = apply(&shoot(&table(true), -0.06, 0.35), &back).expect("applied");
        // grid lines printed every 100 px (= 25.4 mm) on the sheet must be `dpi` apart and straight
        let g = gray_of(&out);
        let cols = |y: u32| -> Vec<u32> {
            let mut xs = Vec::new();
            let mut x = 1;
            while x + 1 < g.width() {
                // centre of a dark run on bright paper
                if g.get_pixel(x, y)[0] < 110 && g.get_pixel(x - 1, y)[0] >= 110 {
                    let s = x;
                    while x + 1 < g.width() && g.get_pixel(x, y)[0] < 110 {
                        x += 1;
                    }
                    if x - s < 12 {
                        xs.push((s + x) / 2);
                    }
                }
                x += 1;
            }
            xs
        };
        let (top, bottom) = (cols(g.height() / 4 + 7), cols(g.height() * 3 / 4 + 7));
        assert!(
            top.len() >= 8 && top.len() == bottom.len(),
            "{top:?} {bottom:?}"
        );
        for (a, b) in top.iter().zip(&bottom) {
            assert!(
                (*a as i32 - *b as i32).abs() <= 2,
                "a vertical line leans: {top:?} {bottom:?}"
            );
        }
        let pitch = (top[top.len() - 1] - top[0]) as f64 / (top.len() - 1) as f64;
        assert!(
            (pitch - dpi as f64).abs() < dpi as f64 * 0.015,
            "pitch {pitch} px for 1 inch at {dpi} dpi"
        );
        // lighting: paper near a sheet corner as bright as paper in the middle (it was ~15 % darker)
        let at = |fx: f64, fy: f64| {
            // the paper tone (brightest pixel, so grid lines do not count) near a point of the sheet
            let x = (top[0] as f64 + (top[top.len() - 1] - top[0]) as f64 * fx) as u32;
            let y = (g.height() as f64 * fy) as u32;
            (y..y + 30)
                .flat_map(|yy| (x..x + 30).map(move |xx| (xx, yy)))
                .map(|(xx, yy)| g.get_pixel(xx, yy)[0] as i32)
                .max()
                .unwrap()
        };
        let (mid, corner) = (at(0.5, 0.5), at(0.0, 0.18));
        assert!((mid - corner).abs() <= 8, "middle {mid}, corner {corner}");
    }

    #[test]
    fn nonsense_is_refused() {
        assert!(make(
            &RgbImage::from_pixel(400, 400, Rgb([200, 200, 200])),
            (210.0, 297.0)
        )
        .is_none());
        // a sheet square to the frame and filling a quarter of it is fine
        let mut small = RgbImage::from_pixel(800, 800, Rgb([40, 40, 40]));
        for y in 250..547 {
            for x in 300..510 {
                small.put_pixel(x, y, Rgb([240, 240, 240]));
            }
        }
        let sp = make(&small, (210.0, 297.0)).expect("small square sheet");
        assert!(
            (sp.dpi - 25.4).abs() < 0.6 && sp.k1 == 0.0,
            "{} {}",
            sp.dpi,
            sp.k1
        );
        assert!(TableProfile::parse("schema = other\n").is_none());
        assert!(
            TableProfile::parse("schema = legatorocr.table-profile/1\nimage = 10x10\n").is_none()
        );
        let p = make(&shoot(&table(false), 0.0, 0.0), (297.0, 210.0)).expect("profile");
        assert_eq!(p.k1, 0.0);
        assert!(apply(&RgbImage::new(500, 500), &p).is_none());
    }
}
