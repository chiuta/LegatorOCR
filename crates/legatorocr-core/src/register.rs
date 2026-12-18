//! Affine registration of two pictures of the same printed page (two copies of an edition, the
//! two sides of a leaf, two scans): a coarse translation on a reduced copy, then block matching
//! on a grid and a least-squares affine fit with one round of outlier rejection.
//!
//! Limits: the pictures must show the page at about the same scale and orientation (a few
//! percent of scale, a degree or two of rotation); no perspective, no local paper stretch.
//! Used by `copies.rs`; `verso.rs` has its own search because the two sides share no content.

use crate::transform::downscale_gray;
use image::{GrayImage, Luma, Rgb, RgbImage};
use rayon::prelude::*;

/// `x' = a0·x + a1·y + a2`, `y' = a3·x + a4·y + a5`: where a pixel of picture A lies in picture B.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub a: [f64; 6],
}

impl Affine {
    pub const IDENTITY: Affine = Affine {
        a: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
    };
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        let a = &self.a;
        (a[0] * x + a[1] * y + a[2], a[3] * x + a[4] * y + a[5])
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Registration {
    pub map: Affine,
    /// Blocks that entered the final fit / blocks with enough texture to be tried.
    pub blocks_used: usize,
    pub blocks_total: usize,
    /// RMS distance of the used blocks from the fitted map, in pixels of the full-size picture.
    pub residual_px: f64,
}

fn solve3(m: [[f64; 3]; 3], v: [f64; 3]) -> Option<[f64; 3]> {
    let det = |m: &[[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d = det(&m);
    if d.abs() < 1e-9 {
        return None;
    }
    let mut out = [0.0; 3];
    for (i, o) in out.iter_mut().enumerate() {
        let mut t = m;
        for r in 0..3 {
            t[r][i] = v[r];
        }
        *o = det(&t) / d;
    }
    Some(out)
}

/// Least-squares affine map through point pairs `(ax, ay) -> (bx, by)`.
/// A pair of matching points: (in A, in B).
pub type PointPair = ((f64, f64), (f64, f64));

pub fn fit_affine(p: &[PointPair]) -> Option<Affine> {
    if p.len() < 3 {
        return None;
    }
    let n = p.len() as f64;
    let (mx, my) = (
        p.iter().map(|q| q.0 .0).sum::<f64>() / n,
        p.iter().map(|q| q.0 .1).sum::<f64>() / n,
    );
    let mut m = [[0.0; 3]; 3];
    let (mut vx, mut vy) = ([0.0; 3], [0.0; 3]);
    for ((ax, ay), (bx, by)) in p {
        let r = [ax - mx, ay - my, 1.0];
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += r[i] * r[j];
            }
            vx[i] += r[i] * bx;
            vy[i] += r[i] * by;
        }
    }
    let (sx, sy) = (solve3(m, vx)?, solve3(m, vy)?);
    Some(Affine {
        a: [
            sx[0],
            sx[1],
            sx[2] - sx[0] * mx - sx[1] * my,
            sy[0],
            sy[1],
            sy[2] - sy[0] * mx - sy[1] * my,
        ],
    })
}

fn block_std(g: &GrayImage, x0: u32, y0: u32, bs: u32) -> f64 {
    let (mut s, mut s2, mut n) = (0f64, 0f64, 0f64);
    for y in (y0..y0 + bs).step_by(2) {
        for x in (x0..x0 + bs).step_by(2) {
            let v = g.get_pixel(x, y)[0] as f64;
            s += v;
            s2 += v * v;
            n += 1.0;
        }
    }
    (s2 / n - (s / n) * (s / n)).max(0.0).sqrt()
}

/// Where picture `a` lies in picture `b`. `max_shift`: largest expected offset in pixels of the
/// full-size pictures. `None` when no translation matches or too few blocks agree.
pub fn register(a: &GrayImage, b: &GrayImage, max_shift: u32) -> Option<Registration> {
    if a.width() < 64 || a.height() < 64 || b.width() < 64 || b.height() < 64 {
        return None;
    }
    // a shift larger than a quarter of the page makes no sense and only costs time
    let max_shift = max_shift.min(a.width().min(a.height()) / 4);
    let f = (a.width() / 500).max(1);
    let (ra, rb) = (downscale_gray(a, f), downscale_gray(b, f));
    let (dx, dy, _) = crate::fusion::align(&ra, &rb, max_shift / f + 2)?;
    const BS: u32 = 48;
    const R: i32 = 6;
    let mut pairs = Vec::new();
    let mut total = 0;
    let mut y0 = 0;
    while y0 + BS <= ra.height() {
        let mut x0 = 0;
        while x0 + BS <= ra.width() {
            if block_std(&ra, x0, y0, BS) > 6.0 {
                total += 1;
                let mut best: Option<(u64, i32, i32)> = None;
                for ey in -R..=R {
                    for ex in -R..=R {
                        let (bx, by) = (x0 as i32 - dx + ex, y0 as i32 - dy + ey);
                        if bx < 0
                            || by < 0
                            || bx + BS as i32 > rb.width() as i32
                            || by + BS as i32 > rb.height() as i32
                        {
                            continue;
                        }
                        let mut sad = 0u64;
                        for yy in (0..BS).step_by(2) {
                            for xx in (0..BS).step_by(2) {
                                let p = ra.get_pixel(x0 + xx, y0 + yy)[0] as i32;
                                let q = rb.get_pixel(bx as u32 + xx, by as u32 + yy)[0] as i32;
                                sad += (p - q).unsigned_abs() as u64;
                            }
                        }
                        if best.is_none_or(|(s, _, _)| sad < s) {
                            best = Some((sad, ex, ey));
                        }
                    }
                }
                if let Some((_, ex, ey)) = best {
                    // a match at the rim of the search window is not a located minimum
                    if ex.abs() < R && ey.abs() < R {
                        let (cx, cy) = (x0 as f64 + BS as f64 / 2.0, y0 as f64 + BS as f64 / 2.0);
                        pairs.push((
                            (cx, cy),
                            (cx - dx as f64 + ex as f64, cy - dy as f64 + ey as f64),
                        ));
                    }
                }
            }
            x0 += BS;
        }
        y0 += BS;
    }
    let translation = Affine {
        a: [1.0, 0.0, -(dx as f64), 0.0, 1.0, -(dy as f64)],
    };
    let resid = |m: &Affine, p: &((f64, f64), (f64, f64))| {
        let (x, y) = m.apply(p.0 .0, p.0 .1);
        ((x - p.1 .0).powi(2) + (y - p.1 .1).powi(2)).sqrt()
    };
    let (mut map, mut used) = (translation, pairs.clone());
    if pairs.len() >= 6 {
        if let Some(m) = fit_affine(&pairs) {
            let mut r: Vec<f64> = pairs.iter().map(|p| resid(&m, p)).collect();
            r.sort_by(|x, y| x.total_cmp(y));
            let lim = (2.5 * r[r.len() / 2]).max(2.0);
            let kept: Vec<_> = pairs
                .iter()
                .filter(|p| resid(&m, p) <= lim)
                .cloned()
                .collect();
            if kept.len() >= 6 {
                if let Some(m2) = fit_affine(&kept) {
                    map = m2;
                    used = kept;
                }
            }
        }
    }
    // refuse maps that are not "the same page at about the same scale"
    let a_ = map.a;
    if (a_[0] - 1.0).abs() > 0.08
        || (a_[4] - 1.0).abs() > 0.08
        || a_[1].abs() > 0.08
        || a_[3].abs() > 0.08
    {
        map = translation;
    }
    let rms = if used.is_empty() {
        0.0
    } else {
        (used.iter().map(|p| resid(&map, p).powi(2)).sum::<f64>() / used.len() as f64).sqrt()
    };
    let ff = f as f64;
    // reduced pixel i covers full pixels i·f .. i·f+f-1: centres map as x_full = (x_red + 0.5)·f - 0.5
    let k = 0.5 * ff - 0.5;
    let full = Affine {
        a: [
            a_[0],
            a_[1],
            map.a[2] * ff + k - map.a[0] * k - map.a[1] * k,
            a_[3],
            a_[4],
            map.a[5] * ff + k - map.a[3] * k - map.a[4] * k,
        ],
    };
    let full = if map == translation {
        Affine {
            a: [1.0, 0.0, map.a[2] * ff, 0.0, 1.0, map.a[5] * ff],
        }
    } else {
        full
    };
    Some(Registration {
        map: full,
        blocks_used: used.len(),
        blocks_total: total,
        residual_px: rms * ff,
    })
}

/// Picture B resampled onto A's grid: `out(x, y) = b(map(x, y))`, bilinear; `fill` outside B.
pub fn warp_rgb(b: &RgbImage, map: &Affine, w: u32, h: u32, fill: Rgb<u8>) -> RgbImage {
    let mut out = RgbImage::from_pixel(w, h, fill);
    let (bw, bh) = (b.width() as i64, b.height() as i64);
    let raw = b.as_raw();
    out.par_chunks_mut(w as usize * 3)
        .enumerate()
        .for_each(|(y, row)| {
            for x in 0..w as usize {
                let (sx, sy) = map.apply(x as f64, y as f64);
                let (x0, y0) = (sx.floor() as i64, sy.floor() as i64);
                if x0 < 0 || y0 < 0 || x0 + 1 >= bw || y0 + 1 >= bh {
                    continue;
                }
                let (fx, fy) = (sx - x0 as f64, sy - y0 as f64);
                let i = (y0 * bw + x0) as usize * 3;
                let j = i + bw as usize * 3;
                for c in 0..3 {
                    let v = raw[i + c] as f64 * (1.0 - fx) * (1.0 - fy)
                        + raw[i + 3 + c] as f64 * fx * (1.0 - fy)
                        + raw[j + c] as f64 * (1.0 - fx) * fy
                        + raw[j + 3 + c] as f64 * fx * fy;
                    row[x * 3 + c] = v.round().clamp(0.0, 255.0) as u8;
                }
            }
        });
    out
}

/// 3x3 minimum (`darkest = true`: ink grows by one pixel) or maximum of a gray picture.
pub fn extreme3(g: &GrayImage, darkest: bool) -> GrayImage {
    let (w, h) = g.dimensions();
    let mut o = GrayImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let mut v = g.get_pixel(x, y)[0];
            for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let p = g.get_pixel(xx, yy)[0];
                    v = if darkest { v.min(p) } else { v.max(p) };
                }
            }
            o.put_pixel(x, y, Luma([v]));
        }
    }
    o
}

/// Boxes `[x, y, w, h]` (pixels) around connected groups of tiles whose count reaches `min`.
/// `counts` has `tw * th` entries for tiles of `tile` pixels over a picture of `w` x `h`.
pub fn tile_boxes(
    counts: &[u32],
    tw: usize,
    th: usize,
    tile: u32,
    min: u32,
    w: u32,
    h: u32,
) -> Vec<[u32; 4]> {
    let mut seen = vec![false; tw * th];
    let mut out = Vec::new();
    for s in 0..tw * th {
        if seen[s] || counts[s] < min {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (s % tw, s / tw, s % tw, s / tw);
        let mut stack = vec![s];
        seen[s] = true;
        while let Some(i) = stack.pop() {
            let (x, y) = (i % tw, i / tw);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            for (nx, ny) in [
                (x.wrapping_sub(1), y),
                (x + 1, y),
                (x, y.wrapping_sub(1)),
                (x, y + 1),
            ] {
                if nx < tw && ny < th {
                    let j = ny * tw + nx;
                    if !seen[j] && counts[j] >= min {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
        }
        let (px, py) = (x0 as u32 * tile, y0 as u32 * tile);
        out.push([
            px,
            py,
            (((x1 + 1) as u32 * tile).min(w)).saturating_sub(px),
            (((y1 + 1) as u32 * tile).min(h)).saturating_sub(py),
        ]);
    }
    out
}

#[cfg(test)]
pub(crate) mod testpage {
    use image::{Rgb, RgbImage};
    /// A page of pseudo-text: rows of dark word blocks on light paper, different per `seed`.
    pub fn page(w: u32, h: u32, seed: u32) -> RgbImage {
        let mut im = RgbImage::from_pixel(w, h, Rgb([236, 232, 222]));
        let mut s = seed.wrapping_mul(2654435761).max(1);
        let mut rnd = || {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            s
        };
        let mut y = h / 12;
        while y + 14 < h - h / 12 {
            let mut x = w / 10;
            while x + 12 < w - w / 10 {
                let ww = 12 + rnd() % 44;
                let pat = rnd() | 0x8001;
                let x1 = (x + ww).min(w - w / 10);
                for yy in y..y + 9 {
                    for xx in x..x1 {
                        // letters: vertical strokes with gaps, so blocks have texture
                        if (pat >> (((xx - x) / 2) % 32)) & 1 == 1 || (yy == y + 4 && pat & 2 == 2)
                        {
                            im.put_pixel(xx, yy, Rgb([30, 28, 32]));
                        }
                    }
                }
                x = x1 + 8 + rnd() % 6;
            }
            y += 22;
        }
        im
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transform::gray_of;

    #[test]
    fn recovers_a_known_affine_map() {
        let a = testpage::page(900, 1200, 1);
        // B = A seen through a small rotation, scale and shift
        let truth = Affine {
            a: [1.01, 0.006, 9.0, -0.006, 1.01, -13.0],
        };
        // b(p) = a(truth^-1 p)  <=>  a(x) = b(truth x)
        let inv = {
            let t = truth.a;
            let d = t[0] * t[4] - t[1] * t[3];
            Affine {
                a: [
                    t[4] / d,
                    -t[1] / d,
                    (t[1] * t[5] - t[4] * t[2]) / d,
                    -t[3] / d,
                    t[0] / d,
                    (t[3] * t[2] - t[0] * t[5]) / d,
                ],
            }
        };
        let b = warp_rgb(&a, &inv, 920, 1220, Rgb([236, 232, 222]));
        let r = register(&gray_of(&a), &gray_of(&b), 60).expect("registered");
        assert!(r.blocks_used >= 20, "{r:?}");
        for (x, y) in [(100.0, 100.0), (800.0, 150.0), (450.0, 1100.0)] {
            let (ex, ey) = truth.apply(x, y);
            let (gx, gy) = r.map.apply(x, y);
            assert!(
                (ex - gx).abs() < 2.5 && (ey - gy).abs() < 2.5,
                "({x},{y}): want {ex},{ey} got {gx},{gy}"
            );
        }
    }

    #[test]
    fn tile_boxes_merge_neighbours() {
        let mut c = vec![0u32; 16];
        c[5] = 9;
        c[6] = 9;
        c[15] = 9;
        let b = tile_boxes(&c, 4, 4, 10, 5, 40, 40);
        assert_eq!(b, vec![[10, 10, 20, 10], [30, 30, 10, 10]]);
    }

    #[test]
    fn unrelated_or_tiny_pictures_do_not_panic() {
        let a = GrayImage::from_pixel(32, 32, Luma([200]));
        assert!(register(&a, &a, 10).is_none());
        let flat = GrayImage::from_pixel(300, 300, Luma([200]));
        let _ = register(&flat, &flat, 10);
    }
}
