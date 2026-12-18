//! Separate coloured ink from the black print: a blue or violet stamp, a signature, a red
//! underline or a highlighter over printed text. The page is split into a "print" picture (the
//! coloured ink painted with the paper tone, black print under it kept) and an "ink" picture
//! (only the coloured ink, on white), so each can be read or kept on its own: the print without
//! the stamp across the name, the stamp without the text behind it, a reader's coloured notes as
//! a separate layer.
//!
//! A pixel is coloured ink when, after dividing by the paper colour (so yellowed paper is not
//! "coloured"), its channels differ clearly and it is darker than the paper; it is print when it
//! is very dark in every channel, whatever its tint (black text under a stamp stays).
//!
//! Limits: colour only. A black stamp or a pencil note on black print cannot be told apart this
//! way and stays in "print"; dark-blue ink close to black may be taken for print; where stamp
//! ink covers a letter completely the letter's shape is whatever the darkest pixels show.

use crate::register::tile_boxes;
use crate::transform::estimate_background;
use image::{Rgb, RgbImage};

#[derive(Debug)]
pub struct InkSplit {
    pub print: RgbImage,
    pub ink: RgbImage,
    pub coloured_px: u64,
    pub total_px: u64,
    /// Coloured pixels by family: red (and orange/pink), green, blue, violet, yellow.
    pub hues: [u64; 5],
    /// Boxes `[x, y, w, h]` around the coloured areas.
    pub regions: Vec<[u32; 4]>,
}

pub const HUE_NAMES: [&str; 5] = ["red", "green", "blue", "violet", "yellow"];

/// 0 = paper or print, 1.. = coloured ink of family n-1.
fn classify(p: Rgb<u8>, paper: Rgb<u8>) -> u8 {
    let n = |c: usize| ((p[c] as u32 * 255) / paper[c].max(64) as u32).min(255) as i32;
    let (r, g, b) = (n(0), n(1), n(2));
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    if mx < 90 {
        return 0; // very dark in every channel: print, even when tinted by ink over it
    }
    let sat = mx - mn;
    if sat < 46 || sat * 100 < mx * 22 {
        return 0;
    }
    if mn > 225 {
        return 0;
    }
    if r >= g && r >= b {
        if b > g + 30 && b * 100 > r * 62 {
            4 // magenta-violet
        } else if g * 100 > r * 80 {
            5 // yellow (highlighter)
        } else {
            1
        }
    } else if g >= r && g >= b {
        if r * 100 > g * 85 {
            5
        } else {
            2
        }
    } else if r > g + 25 {
        4
    } else {
        3
    }
}

pub fn split_inks(img: &RgbImage) -> InkSplit {
    let (w, h) = img.dimensions();
    let paper = estimate_background(img);
    let mut class = vec![0u8; (w * h) as usize];
    let mut hues = [0u64; 5];
    for (i, p) in img.pixels().enumerate() {
        let c = classify(*p, paper);
        class[i] = c;
        if c > 0 {
            hues[c as usize - 1] += 1;
        }
    }
    let coloured: u64 = hues.iter().sum();
    let mut print = img.clone();
    let mut ink = RgbImage::from_pixel(w, h, Rgb([255, 255, 255]));
    const T: u32 = 16;
    let (tw, th) = (w.div_ceil(T) as usize, h.div_ceil(T) as usize);
    let mut cnt = vec![0u32; tw * th];
    let very_dark = |p: &Rgb<u8>| p[0].max(p[1]).max(p[2]) < 110;
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            if class[i] > 0 {
                ink.put_pixel(x, y, *img.get_pixel(x, y));
                print.put_pixel(x, y, paper);
                cnt[(y / T) as usize * tw + (x / T) as usize] += 1;
                continue;
            }
            // the pale fringe of a coloured stroke: next to coloured ink and not print
            let mut near = false;
            'n: for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    if class[(yy * w + xx) as usize] > 0 {
                        near = true;
                        break 'n;
                    }
                }
            }
            if near && !very_dark(img.get_pixel(x, y)) {
                print.put_pixel(x, y, paper);
            }
        }
    }
    InkSplit {
        print,
        ink,
        coloured_px: coloured,
        total_px: w as u64 * h as u64,
        hues,
        regions: tile_boxes(&cnt, tw, th, T, 24, w, h),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::register::testpage::page;
    use crate::transform::gray_of;

    #[test]
    fn a_blue_stamp_over_text_is_split_from_the_print() {
        let clean = page(600, 800, 31);
        let mut a = clean.clone();
        // a translucent blue ring-like stamp: multiplies the page under it
        for y in 300..420u32 {
            for x in 200..400u32 {
                let ring = (x as i32 - 300).pow(2) + (y as i32 - 360).pow(2);
                if (1600..3400).contains(&ring) || (352..368).contains(&y) {
                    let p = a.get_pixel_mut(x, y);
                    *p = Rgb([
                        (p[0] as u32 * 60 / 255) as u8,
                        (p[1] as u32 * 80 / 255) as u8,
                        (p[2] as u32 * 200 / 255) as u8,
                    ]);
                }
            }
        }
        let s = split_inks(&a);
        assert!(s.coloured_px > 3000, "{}", s.coloured_px);
        assert!(s.hues[2] > s.coloured_px * 9 / 10, "{:?}", s.hues);
        assert_eq!(s.regions.len(), 1, "{:?}", s.regions);
        let r = s.regions[0];
        assert!(
            r[0] >= 180 && r[0] + r[2] <= 420 && r[1] >= 280 && r[1] + r[3] <= 440,
            "{r:?}"
        );
        // the print picture is close to the page without the stamp, text under the stamp included
        let (gp, gc) = (gray_of(&s.print), gray_of(&clean));
        let bad = gp
            .as_raw()
            .iter()
            .zip(gc.as_raw())
            .filter(|(x, y)| (**x as i32 - **y as i32).abs() > 60)
            .count();
        assert!(bad < 150, "{bad}");
        // the ink picture holds no black print outside the stamp
        assert_eq!(*s.ink.get_pixel(100, 100), Rgb([255, 255, 255]));
    }

    #[test]
    fn yellowed_paper_and_black_print_are_not_ink() {
        let mut p = page(400, 500, 32);
        for px in p.pixels_mut() {
            *px = Rgb([
                px[0],
                (px[1] as u32 * 95 / 100) as u8,
                (px[2] as u32 * 80 / 100) as u8,
            ]);
        }
        let s = split_inks(&p);
        assert_eq!(s.coloured_px, 0);
        assert!(s.regions.is_empty());
        assert_eq!(s.print, p);
    }

    #[test]
    fn families() {
        let w = Rgb([240, 240, 240]);
        assert_eq!(classify(Rgb([200, 40, 40]), w), 1);
        assert_eq!(classify(Rgb([40, 150, 60]), w), 2);
        assert_eq!(classify(Rgb([50, 70, 190]), w), 3);
        assert_eq!(classify(Rgb([130, 50, 170]), w), 4);
        assert_eq!(classify(Rgb([240, 235, 90]), w), 5);
        assert_eq!(classify(Rgb([30, 30, 34]), w), 0);
        assert_eq!(classify(Rgb([120, 120, 118]), w), 0);
    }
}
