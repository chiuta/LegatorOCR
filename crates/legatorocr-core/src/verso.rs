//! Show-through removal from the two sides of one leaf: what shines through thin paper on the
//! recto is the verso's print, mirrored and weakened. With both sides scanned, the verso tells
//! where that shadow is, so it can be taken out without lifting a threshold over the recto's own
//! faint print (which is all a one-sided method such as `--show-through` can do).
//!
//! Model: `seen = true - strength * (paper - blurred mirrored other side)`. The mirrored verso
//! is placed over the recto by searching the shift at which its ink best explains the recto's
//! faint darkening (the recto's own ink is left out of that search), the strength is the median
//! ratio where the verso has ink and the recto has none, and the term is added back.
//!
//! Limits: one shift for the whole leaf (no rotation, no stretch: both sides must be scanned the
//! same way up at the same resolution); a shadow that is not there is not removed (strength 0).

use crate::transform::{downscale_gray, estimate_background, gray_of};
use image::{imageops, GrayImage, Luma, RgbImage};

#[derive(Debug)]
pub struct VersoClean {
    pub recto: RgbImage,
    pub verso: RgbImage,
    /// Shift of the mirrored verso against the recto, in pixels.
    pub shift: (i32, i32),
    /// Share of the other side's darkness that showed through (0 = nothing found, left alone).
    pub strength_recto: f32,
    pub strength_verso: f32,
}

fn luma(c: image::Rgb<u8>) -> i32 {
    (c[0] as i32 * 299 + c[1] as i32 * 587 + c[2] as i32 * 114) / 1000
}

/// Score of a shift: how well the other side's ink predicts this side's faint darkening.
fn score(faint: &[i16], fw: i32, fh: i32, ink: &[i16], dx: i32, dy: i32, step: usize) -> f64 {
    let (x0, x1) = (0.max(dx), fw.min(fw + dx));
    let (y0, y1) = (0.max(dy), fh.min(fh + dy));
    if (x1 - x0) * 2 < fw || (y1 - y0) * 2 < fh {
        return f64::MIN;
    }
    let (mut s, mut n) = (0i64, 0i64);
    for y in (y0..y1).step_by(step) {
        let (r, q) = ((y * fw) as usize, ((y - dy) * fw) as usize);
        for x in (x0..x1).step_by(step) {
            s += faint[r + x as usize] as i64 * ink[q + (x - dx) as usize] as i64;
            n += 1;
        }
    }
    s as f64 / n.max(1) as f64
}

fn maps(side: &GrayImage, other: &GrayImage, paper_s: i32, paper_o: i32) -> (Vec<i16>, Vec<i16>) {
    // this side's faint darkening (own ink zeroed), the other side's darkness, both mean-free
    let mut faint: Vec<i16> = side
        .as_raw()
        .iter()
        .map(|v| {
            let d = paper_s - *v as i32;
            if (0..=60).contains(&d) {
                d as i16
            } else {
                0
            }
        })
        .collect();
    let mut ink: Vec<i16> = other
        .as_raw()
        .iter()
        .map(|v| (paper_o - *v as i32).clamp(0, 255) as i16)
        .collect();
    for v in [&mut faint, &mut ink] {
        let m = (v.iter().map(|x| *x as i64).sum::<i64>() / v.len().max(1) as i64) as i16;
        v.iter_mut().for_each(|x| *x -= m);
    }
    (faint, ink)
}

fn box3(g: &GrayImage) -> GrayImage {
    let (w, h) = g.dimensions();
    let mut o = GrayImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (mut s, mut n) = (0u32, 0u32);
            for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    s += g.get_pixel(xx, yy)[0] as u32;
                    n += 1;
                }
            }
            o.put_pixel(x, y, Luma([(s / n) as u8]));
        }
    }
    o
}

/// Strength with which `other` (blurred, on this side's grid through `at`) shows in `side`: the
/// least-squares factor between the other side's darkness and this side's faint darkening, over
/// the pixels that are not this side's own ink. Fitted to the same blurred map that `lift` adds
/// back, so the correction is the best one for that map whatever the paper's real blur is.
fn strength(
    side: &GrayImage,
    other: &GrayImage,
    paper_s: i32,
    paper_o: i32,
    at: impl Fn(u32, u32) -> Option<(u32, u32)>,
) -> f32 {
    let (mut sxy, mut sxx, mut n) = (0f64, 0f64, 0u32);
    for y in (0..side.height()).step_by(2) {
        for x in (0..side.width()).step_by(2) {
            let Some((ox, oy)) = at(x, y) else { continue };
            let (ds, d_o) = (
                paper_s - side.get_pixel(x, y)[0] as i32,
                paper_o - other.get_pixel(ox, oy)[0] as i32,
            );
            if d_o > 20 && ds < 60 {
                sxy += ds.max(0) as f64 * d_o as f64;
                sxx += d_o as f64 * d_o as f64;
                n += 1;
            }
        }
    }
    if n < 500 || sxx <= 0.0 {
        return 0.0;
    }
    let k = (sxy / sxx) as f32;
    if k < 0.02 {
        0.0
    } else {
        k.min(0.6)
    }
}

fn lift(
    side: &RgbImage,
    other_blur: &GrayImage,
    paper_o: i32,
    k: f32,
    at: impl Fn(u32, u32) -> Option<(u32, u32)>,
) -> RgbImage {
    let paper = estimate_background(side);
    let mut out = side.clone();
    if k <= 0.0 {
        return out;
    }
    for (x, y, p) in out.enumerate_pixels_mut() {
        let Some((ox, oy)) = at(x, y) else { continue };
        let add =
            (k * (paper_o - other_blur.get_pixel(ox, oy)[0] as i32).max(0) as f32).round() as i32;
        if add == 0 {
            continue;
        }
        for c in 0..3 {
            let v = p[c] as i32;
            // never brighter than the paper (or than the pixel already was)
            p[c] = (v + add).min(v.max(paper[c] as i32)).clamp(0, 255) as u8;
        }
    }
    out
}

/// Both sides of a leaf with the other side's shadow taken out. `None` when the pictures differ
/// in size by more than a tenth or are too small.
pub fn clean_pair(recto: &RgbImage, verso: &RgbImage, max_shift: u32) -> Option<VersoClean> {
    let (w, h) = recto.dimensions();
    let (vw, vh) = verso.dimensions();
    if w < 64
        || h < 64
        || (w as i64 - vw as i64).abs() * 10 > w as i64
        || (h as i64 - vh as i64).abs() * 10 > h as i64
    {
        return None;
    }
    let (paper_r, paper_v) = (
        luma(estimate_background(recto)),
        luma(estimate_background(verso)),
    );
    let gr = gray_of(recto);
    // the mirrored verso on the recto's canvas (same top-left corner)
    let vm_rgb = crate::transform::crop_pad(
        &imageops::flip_horizontal(verso),
        (vw as i64 - w as i64).max(0),
        0,
        w,
        h,
        estimate_background(verso),
    );
    let gvm = gray_of(&vm_rgb);
    // coarse search on a reduced copy, then a finer one
    let f = (w / 300).max(1);
    let (a, b) = (downscale_gray(&gr, f), downscale_gray(&gvm, f));
    let (fa, ib) = maps(&a, &b, paper_r, paper_v);
    let max_shift = max_shift.min(w.min(h) / 4);
    let r = (max_shift / f + 1) as i32;
    let (mut best, mut bx, mut by) = (f64::MIN, 0, 0);
    for dy in -r..=r {
        for dx in -r..=r {
            let s = score(&fa, a.width() as i32, a.height() as i32, &ib, dx, dy, 1);
            if s > best {
                (best, bx, by) = (s, dx, dy);
            }
        }
    }
    let (mut sx, mut sy) = (bx * f as i32, by * f as i32);
    if f > 1 {
        let (fa, ib) = maps(&gr, &gvm, paper_r, paper_v);
        let (mut best, c) = (f64::MIN, (sx, sy));
        for dy in c.1 - f as i32..=c.1 + f as i32 {
            for dx in c.0 - f as i32..=c.0 + f as i32 {
                let s = score(&fa, w as i32, h as i32, &ib, dx, dy, 3);
                if s > best {
                    (best, sx, sy) = (s, dx, dy);
                }
            }
        }
    }
    // recto(x, y) lies over mirrored verso (x - sx, y - sy)
    let (wi, hi) = (w as i32, h as i32);
    let to_v = move |x: u32, y: u32| {
        let (u, v) = (x as i32 - sx, y as i32 - sy);
        (u >= 0 && v >= 0 && u < wi && v < hi).then_some((u as u32, v as u32))
    };
    let to_r = move |u: u32, v: u32| {
        let (x, y) = (u as i32 + sx, v as i32 + sy);
        (x >= 0 && y >= 0 && x < wi && y < hi).then_some((x as u32, y as u32))
    };
    let (bl_v, bl_r) = (box3(&gvm), box3(&gr));
    let k_r = strength(&gr, &bl_v, paper_r, paper_v, to_v);
    let k_v = strength(&gvm, &bl_r, paper_v, paper_r, to_r);
    let recto_out = lift(recto, &bl_v, paper_v, k_r, to_v);
    let vm_out = lift(&vm_rgb, &bl_r, paper_r, k_v, to_r);
    // back to the verso's own orientation and size
    let verso_out = if vw == w && vh == h {
        imageops::flip_horizontal(&vm_out)
    } else {
        // sizes differed: only the part on the shared canvas was treated
        let mut o = verso.clone();
        let off = (vw as i64 - w as i64).max(0) as u32;
        for y in 0..h.min(vh) {
            for x in 0..w.min(vw - off) {
                // canvas column x of the mirrored verso is verso column vw - 1 - off - x
                o.put_pixel(vw - 1 - off - x, y, *vm_out.get_pixel(x, y));
            }
        }
        o
    };
    Some(VersoClean {
        recto: recto_out,
        verso: verso_out,
        shift: (sx, sy),
        strength_recto: k_r,
        strength_verso: k_v,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::register::testpage::page;

    /// `side` with `k` of the mirrored `other` (shifted by d) showing through.
    fn show(side: &RgbImage, other: &RgbImage, k: f32, dx: i32, dy: i32) -> RgbImage {
        // paper diffuses what shines through: the shadow is a blurred copy
        let m = box3(&gray_of(&imageops::flip_horizontal(other)));
        let mut o = side.clone();
        let (w, h) = side.dimensions();
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let (u, v) = (x - dx, y - dy);
                if u < 0 || v < 0 || u >= w as i32 || v >= h as i32 {
                    continue;
                }
                let d = (232 - m.get_pixel(u as u32, v as u32)[0] as i32).max(0) as f32 * k;
                let p = o.get_pixel_mut(x as u32, y as u32);
                for c in 0..3 {
                    p[c] = (p[c] as f32 - d).max(0.0) as u8;
                }
            }
        }
        o
    }
    fn err(a: &RgbImage, b: &RgbImage) -> f64 {
        let (ga, gb) = (gray_of(a), gray_of(b));
        ga.as_raw()
            .iter()
            .zip(gb.as_raw())
            .map(|(x, y)| (*x as f64 - *y as f64).abs())
            .sum::<f64>()
            / ga.as_raw().len() as f64
    }

    #[test]
    fn the_other_sides_shadow_is_found_and_removed() {
        let (r0, v0) = (page(600, 800, 11), page(600, 800, 12));
        let r = show(&r0, &v0, 0.18, 5, -3);
        // the verso sees the recto mirrored with the mirrored shift
        let v = imageops::flip_horizontal(&show(
            &imageops::flip_horizontal(&v0),
            &imageops::flip_horizontal(&r0),
            0.18,
            -5,
            3,
        ));
        let before = err(&r, &r0);
        let c = clean_pair(&r, &v, 24).expect("pair");
        assert!(
            (c.shift.0 - 5).abs() <= 1 && (c.shift.1 + 3).abs() <= 1,
            "{:?}",
            c.shift
        );
        assert!(
            (c.strength_recto - 0.18).abs() < 0.06,
            "{}",
            c.strength_recto
        );
        let after = err(&c.recto, &r0);
        assert!(
            after < before * 0.35,
            "recto error {before:.2} -> {after:.2}"
        );
        assert!(err(&c.verso, &v0) < err(&v, &v0) * 0.5);
    }

    #[test]
    fn a_leaf_without_show_through_is_left_alone() {
        let (r0, v0) = (page(600, 800, 21), page(600, 800, 22));
        let c = clean_pair(&r0, &v0, 24).expect("pair");
        assert_eq!(c.strength_recto, 0.0);
        assert_eq!(c.recto, r0);
        assert_eq!(c.verso, v0);
        assert!(clean_pair(&r0, &page(300, 800, 1), 24).is_none());
    }
}
