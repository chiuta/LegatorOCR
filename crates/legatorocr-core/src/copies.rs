//! Two copies of the same printed page (two library copies of one edition, or two editions set
//! from the same type): `fuse_copies` repairs copy A from copy B where only A carries a stain,
//! stamp or note, and `collate` draws what differs between them (a digital collator).
//!
//! Both register B onto A with `register.rs` (same scale, no perspective) and bring B's paper
//! and ink levels to A's. A difference must survive a one-pixel misregistration: A is compared
//! with B's ink grown by a pixel, and the other way round.
//!
//! Limits: `fuse_copies` only removes dark marks that one copy has and the other does not; where
//! A lost ink (a tear, faded print) it cannot tell that from a mark in B, so those places are
//! reported as boxes for a person and left as they are in A. Re-set text or a different line
//! break between editions shows as one large difference region, not as a text diff.

use crate::register::{extreme3, register, tile_boxes, warp_rgb, Registration};
use crate::transform::{estimate_background, gray_of};
use image::{GrayImage, Rgb, RgbImage};

fn percentile(g: &GrayImage, p: f64) -> f64 {
    let mut h = [0u64; 256];
    for v in g.as_raw().iter().step_by(3) {
        h[*v as usize] += 1;
    }
    let n: u64 = h.iter().sum();
    let (mut acc, want) = (0u64, (n as f64 * p) as u64);
    for (i, c) in h.iter().enumerate() {
        acc += c;
        if acc > want {
            return i as f64;
        }
    }
    255.0
}

struct Pair {
    reg: Registration,
    ga: GrayImage,
    /// B on A's grid with A's levels, colour and gray.
    b: RgbImage,
    gb: GrayImage,
    /// Pixels of A that B covers.
    valid: Vec<bool>,
}

fn prepare(a: &RgbImage, b: &RgbImage, max_shift: u32) -> Option<Pair> {
    let (ga, gb0) = (gray_of(a), gray_of(b));
    let reg = register(&ga, &gb0, max_shift)?;
    let (w, h) = a.dimensions();
    let mut bw = warp_rgb(b, &reg.map, w, h, estimate_background(b));
    let (ia, pa) = (percentile(&ga, 0.03), percentile(&ga, 0.85));
    let (ib, pb) = (percentile(&gb0, 0.03), percentile(&gb0, 0.85));
    if pb - ib > 20.0 && pa - ia > 20.0 {
        let (gain, off) = ((pa - ia) / (pb - ib), ia - ib * (pa - ia) / (pb - ib));
        for v in bw.iter_mut() {
            *v = (*v as f64 * gain + off).round().clamp(0.0, 255.0) as u8;
        }
    }
    let gb = gray_of(&bw);
    let (bw_, bh_) = (b.width() as f64 - 1.0, b.height() as f64 - 1.0);
    let mut valid = vec![false; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = reg.map.apply(x as f64, y as f64);
            valid[(y * w + x) as usize] =
                sx >= 1.0 && sy >= 1.0 && sx < bw_ - 1.0 && sy < bh_ - 1.0;
        }
    }
    Some(Pair {
        reg,
        ga,
        b: bw,
        gb,
        valid,
    })
}

const TILE: u32 = 32;

#[derive(Debug)]
pub struct Fusion {
    pub image: RgbImage,
    pub reg: Registration,
    /// Pixels taken from copy B (a dark mark in A that B does not have).
    pub from_b_px: u64,
    /// Boxes `[x, y, w, h]` where B is darker than A (ink missing in A, or a mark in B): not changed.
    pub check: Vec<[u32; 4]>,
}

/// Copy A with the dark marks that copy B does not have replaced by B's pixels.
pub fn fuse_copies(a: &RgbImage, b: &RgbImage, max_shift: u32) -> Option<Fusion> {
    let p = prepare(a, b, max_shift)?;
    let (w, h) = a.dimensions();
    let (b_dil, a_dil) = (extreme3(&p.gb, true), extreme3(&p.ga, true));
    let mut out = a.clone();
    let (tw, th) = (w.div_ceil(TILE) as usize, h.div_ceil(TILE) as usize);
    let mut cnt = vec![0u32; tw * th];
    // 1: a dark mark in A where B has no ink even one pixel away
    let mut take = vec![false; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            if !p.valid[i] {
                continue;
            }
            let av = p.ga.get_pixel(x, y)[0] as i32;
            if b_dil.get_pixel(x, y)[0] as i32 - av > 40 {
                take[i] = true;
            } else if a_dil.get_pixel(x, y)[0] as i32 - p.gb.get_pixel(x, y)[0] as i32 > 60 {
                cnt[(y / TILE) as usize * tw + (x / TILE) as usize] += 1;
            }
        }
    }
    // 2: next to such a mark, B's own pixel decides (the mark's part between and against letters);
    // away from marks this never fires, so a one-pixel misregistration cannot thin the print
    for _ in 0..3 {
        let prev = take.clone();
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize;
                if prev[i]
                    || !p.valid[i]
                    || p.gb.get_pixel(x, y)[0] as i32 - p.ga.get_pixel(x, y)[0] as i32 <= 40
                {
                    continue;
                }
                let near = (y.saturating_sub(1)..=(y + 1).min(h - 1)).any(|yy| {
                    (x.saturating_sub(1)..=(x + 1).min(w - 1))
                        .any(|xx| prev[(yy * w + xx) as usize])
                });
                if near {
                    take[i] = true;
                }
            }
        }
    }
    let mut from_b = 0u64;
    for y in 0..h {
        for x in 0..w {
            if take[(y * w + x) as usize] {
                out.put_pixel(x, y, *p.b.get_pixel(x, y));
                from_b += 1;
            }
        }
    }
    Some(Fusion {
        image: out,
        reg: p.reg,
        from_b_px: from_b,
        check: tile_boxes(&cnt, tw, th, TILE, 12, w, h),
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Difference {
    /// `[x, y, w, h]` in pixels of copy A.
    pub bbox: [u32; 4],
    pub only_a_px: u32,
    pub only_b_px: u32,
}

#[derive(Debug)]
pub struct Collation {
    /// Copy A lightened, with ink only A has in red and ink only B has in blue.
    pub overlay: RgbImage,
    pub reg: Registration,
    pub differences: Vec<Difference>,
}

/// What differs between two copies of a page.
pub fn collate(a: &RgbImage, b: &RgbImage, max_shift: u32) -> Option<Collation> {
    let p = prepare(a, b, max_shift)?;
    let (w, h) = a.dimensions();
    let (b_dil, a_dil) = (extreme3(&p.gb, true), extreme3(&p.ga, true));
    let (tw, th) = (w.div_ceil(TILE) as usize, h.div_ceil(TILE) as usize);
    let (mut ca, mut cb) = (vec![0u32; tw * th], vec![0u32; tw * th]);
    let mut overlay = RgbImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let av = p.ga.get_pixel(x, y)[0] as i32;
            let l = (av / 2 + 127) as u8;
            let mut px = Rgb([l, l, l]);
            if p.valid[(y * w + x) as usize] {
                let t = (y / TILE) as usize * tw + (x / TILE) as usize;
                if b_dil.get_pixel(x, y)[0] as i32 - av > 60 {
                    ca[t] += 1;
                    px = Rgb([210, 20, 20]);
                } else if a_dil.get_pixel(x, y)[0] as i32 - p.gb.get_pixel(x, y)[0] as i32 > 60 {
                    cb[t] += 1;
                    px = Rgb([20, 40, 210]);
                }
            }
            overlay.put_pixel(x, y, px);
        }
    }
    let both: Vec<u32> = ca.iter().zip(&cb).map(|(x, y)| x + y).collect();
    let differences = tile_boxes(&both, tw, th, TILE, 12, w, h)
        .into_iter()
        .map(|bb| {
            let (mut na, mut nb) = (0, 0);
            for ty in bb[1] / TILE..(bb[1] + bb[3]).div_ceil(TILE) {
                for tx in bb[0] / TILE..(bb[0] + bb[2]).div_ceil(TILE) {
                    let i = ty as usize * tw + tx as usize;
                    if both[i] >= 12 {
                        na += ca[i];
                        nb += cb[i];
                    }
                }
            }
            Difference {
                bbox: bb,
                only_a_px: na,
                only_b_px: nb,
            }
        })
        .collect();
    Some(Collation {
        overlay,
        reg: p.reg,
        differences,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::register::testpage::page;
    use crate::register::Affine;

    fn shifted(a: &RgbImage, dx: f64, dy: f64) -> RgbImage {
        // a(x) = b(x + d)
        let inv = Affine {
            a: [1.0, 0.0, -dx, 0.0, 1.0, -dy],
        };
        warp_rgb(a, &inv, a.width(), a.height(), Rgb([236, 232, 222]))
    }

    fn blot(im: &mut RgbImage, x0: u32, y0: u32, w: u32, h: u32, c: [u8; 3]) {
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                im.put_pixel(x, y, Rgb(c));
            }
        }
    }

    #[test]
    fn a_stain_in_a_is_repaired_from_b_and_the_text_stays() {
        let clean = page(800, 1000, 3);
        let mut a = clean.clone();
        // a stain between two text rows and across one
        blot(&mut a, 300, 400, 120, 70, [90, 70, 50]);
        let b = shifted(&clean, 7.0, -5.0);
        let f = fuse_copies(&a, &b, 40).expect("fused");
        assert!(f.from_b_px > 3000, "{}", f.from_b_px);
        let (ga, gc) = (gray_of(&f.image), gray_of(&clean));
        let mut bad = 0;
        for y in 0..1000 {
            for x in 0..800 {
                if (ga.get_pixel(x, y)[0] as i32 - gc.get_pixel(x, y)[0] as i32).abs() > 70 {
                    bad += 1;
                }
            }
        }
        // the stain covered 8400 px; what is left differs only along stroke edges
        assert!(bad < 900, "{bad} pixels still differ from the clean page");
    }

    #[test]
    fn ink_missing_in_a_is_reported_not_invented() {
        let clean = page(800, 1000, 4);
        let mut a = clean.clone();
        blot(&mut a, 200, 500, 200, 60, [236, 232, 222]); // a torn-away patch
        let f = fuse_copies(&a, &clean, 40).expect("fused");
        assert!(
            f.check
                .iter()
                .any(|b| b[0] <= 260 && b[0] + b[2] >= 340 && b[1] <= 520 && b[1] + b[3] >= 540),
            "{:?}",
            f.check
        );
        // and A was not darkened there
        assert_eq!(f.image.get_pixel(300, 530), a.get_pixel(300, 530));
    }

    #[test]
    fn collation_finds_the_changed_word_and_nothing_else() {
        let a = page(800, 1000, 5);
        let mut b0 = a.clone();
        blot(&mut b0, 400, 300, 90, 40, [236, 232, 222]);
        blot(&mut b0, 410, 310, 60, 9, [30, 28, 32]); // a different word in B
        let b = shifted(&b0, -6.0, 4.0);
        let c = collate(&a, &b, 40).expect("collated");
        assert!(!c.differences.is_empty());
        for d in &c.differences {
            assert!(
                d.bbox[0] + d.bbox[2] > 380
                    && d.bbox[0] < 520
                    && d.bbox[1] + d.bbox[3] > 280
                    && d.bbox[1] < 360,
                "stray difference {d:?}"
            );
        }
        let same = collate(&a, &shifted(&a, 3.0, 3.0), 40).expect("collated");
        assert!(same.differences.is_empty(), "{:?}", same.differences);
    }
}
