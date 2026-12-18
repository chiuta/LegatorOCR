//! Dewarp from a thread: a dark (or coloured) thread or thin cord laid flat across the open book
//! follows the page's curl, so its picture is a text line you can trust even on pages with no
//! text lines at all (plates, tables, maps), where reading the curl from the print fails. The
//! thread is found, used as a guide line for `dewarp::dewarp_guides`, and painted out.
//!
//! Finding it: on a reduced copy, a ridge filter (a thin line darker than what lies a few pixels
//! above and below) and a dynamic programme that follows the best left-to-right path; the path
//! is a thread when it is covered almost without gaps over most of the width. Text is not: its
//! strokes are mostly upright and broken by spaces. Up to two threads (top and bottom margins).
//!
//! Limits: a printed horizontal rule that crosses the page looks the same and is taken for a
//! thread (and erased); what the thread covered is filled in from the pixels above and below it,
//! so lay it in a margin or between lines; the correction is vertical only, like `--dewarp-guide`.

use crate::dewarp::dewarp_guides;
use crate::transform::estimate_background;
use image::{GrayImage, Luma, RgbImage};

#[derive(Debug, Clone, PartialEq)]
pub struct Thread {
    /// The thread from left to right, as fractions 0-1 of the width and height.
    pub points: Vec<(f32, f32)>,
    /// Share of the columns under the path where the line was really seen.
    pub coverage: f32,
    /// Half of the band painted out, in pixels of the full picture.
    pub half_width_px: u32,
}

const K: i32 = 4;

/// Reduced copy of the darkest channel (a red or blue thread is "dark" there too).
fn reduced_min(img: &RgbImage, f: u32) -> GrayImage {
    let (w, h) = (img.width() / f, img.height() / f);
    let mut o = GrayImage::new(w.max(1), h.max(1));
    for y in 0..h {
        for x in 0..w {
            let (mut s, mut n) = (0u32, 0u32);
            for dy in 0..f {
                for dx in 0..f {
                    let p = img.get_pixel(x * f + dx, y * f + dy);
                    s += p[0].min(p[1]).min(p[2]) as u32;
                    n += 1;
                }
            }
            o.put_pixel(x, y, Luma([(s / n) as u8]));
        }
    }
    o
}

fn find_one(resp: &[i32], w: usize, h: usize) -> Option<(Vec<usize>, usize, usize, f32)> {
    // best path with |dy| <= 1 per column
    let mut score = vec![0i32; w * h];
    let mut from = vec![0i8; w * h];
    for y in 0..h {
        score[y * w] = resp[y * w];
    }
    for x in 1..w {
        for y in 0..h {
            let (mut b, mut d) = (score[y * w + x - 1], 0i8);
            if y > 0 && score[(y - 1) * w + x - 1] - 4 > b {
                (b, d) = (score[(y - 1) * w + x - 1] - 4, -1);
            }
            if y + 1 < h && score[(y + 1) * w + x - 1] - 4 > b {
                (b, d) = (score[(y + 1) * w + x - 1] - 4, 1);
            }
            score[y * w + x] = b + resp[y * w + x] - 6; // a column without the line costs
            from[y * w + x] = d;
        }
    }
    let mut y = (0..h).max_by_key(|y| score[y * w + w - 1])?;
    let mut path = vec![0usize; w];
    for x in (0..w).rev() {
        path[x] = y;
        y = (y as i32 + from[y * w + x] as i32) as usize;
    }
    // the longest stretch seen with only short gaps
    let seen: Vec<bool> = (0..w).map(|x| resp[path[x] * w + x] >= 22).collect();
    let gap = (w / 30).max(2);
    let (mut best, mut start, mut last) = ((0usize, 0usize), None::<usize>, 0usize);
    for x in 0..w {
        if seen[x] {
            start.get_or_insert(x);
            last = x;
        } else if let Some(s) = start {
            if x - last > gap {
                if last - s > best.1 - best.0 {
                    best = (s, last);
                }
                start = None;
            }
        }
    }
    if let Some(s) = start {
        if last - s > best.1 - best.0 {
            best = (s, last);
        }
    }
    let (x0, x1) = best;
    if x1 <= x0 || (x1 - x0) * 10 < w * 6 {
        return None;
    }
    let cov = seen[x0..=x1].iter().filter(|s| **s).count() as f32 / (x1 - x0 + 1) as f32;
    (cov >= 0.85).then_some((path, x0, x1, cov))
}

/// Threads across the page, the most certain first; at most `max` (1 or 2).
pub fn find_threads(img: &RgbImage, max: usize) -> Vec<Thread> {
    let (iw, ih) = img.dimensions();
    if iw < 200 || ih < 100 {
        return Vec::new();
    }
    let f = (iw / 700).max(1);
    let g = reduced_min(img, f);
    let (w, h) = (g.width() as usize, g.height() as usize);
    let raw = g.as_raw();
    let mut resp = vec![0i32; w * h];
    for y in K as usize..h.saturating_sub(K as usize) {
        for x in 0..w {
            let c = raw[y * w + x] as i32;
            let (up, dn) = (
                raw[(y - K as usize) * w + x] as i32,
                raw[(y + K as usize) * w + x] as i32,
            );
            resp[y * w + x] = (up.min(dn) - c).max(0);
        }
    }
    let mut out = Vec::new();
    for _ in 0..max.min(2) {
        let Some((path, x0, x1, cov)) = find_one(&resp, w, h) else {
            break;
        };
        // smooth, then sample about 40 points
        let sm = |x: usize| {
            let (a, b) = (x.saturating_sub(4).max(x0), (x + 4).min(x1));
            path[a..=b].iter().sum::<usize>() as f32 / (b - a + 1) as f32
        };
        let step = ((x1 - x0) / 40).max(1);
        let mut pts: Vec<(f32, f32)> = (x0..=x1)
            .step_by(step)
            .map(|x| {
                (
                    ((x as f32 + 0.5) * f as f32) / iw as f32,
                    ((sm(x) + 0.5) * f as f32) / ih as f32,
                )
            })
            .collect();
        if let Some(l) = pts.last() {
            let e = ((x1 as f32 + 0.5) * f as f32) / iw as f32;
            if e - l.0 > 1e-4 {
                pts.push((e, ((sm(x1) + 0.5) * f as f32) / ih as f32));
            }
        }
        // do not find the same thread twice
        for x in 0..w {
            for y in path[x].saturating_sub(12)..(path[x] + 13).min(h) {
                resp[y * w + x] = 0;
            }
        }
        out.push(Thread {
            points: pts,
            coverage: cov,
            half_width_px: (K as u32 + 1) * f,
        });
    }
    out
}

/// Paint the thread out: each column of its band becomes a blend of the pixels just above and
/// just below the band.
pub fn erase_thread(img: &mut RgbImage, t: &Thread) {
    let (w, h) = img.dimensions();
    let hw = t.half_width_px as i32;
    for seg in t.points.windows(2) {
        let (xa, ya) = (seg[0].0 * w as f32, seg[0].1 * h as f32);
        let (xb, yb) = (seg[1].0 * w as f32, seg[1].1 * h as f32);
        if xb <= xa {
            continue;
        }
        for x in xa.floor().max(0.0) as u32..(xb.ceil() as u32).min(w) {
            let yc =
                (ya + (yb - ya) * ((x as f32 - xa) / (xb - xa)).clamp(0.0, 1.0)).round() as i32;
            let (top, bot) = ((yc - hw - 1).max(0), (yc + hw + 1).min(h as i32 - 1));
            if bot <= top {
                continue;
            }
            let (a, b) = (*img.get_pixel(x, top as u32), *img.get_pixel(x, bot as u32));
            for y in top + 1..bot {
                let k = (y - top) as f32 / (bot - top) as f32;
                let mut p = a;
                for c in 0..3 {
                    p[c] = (a[c] as f32 * (1.0 - k) + b[c] as f32 * k).round() as u8;
                }
                img.put_pixel(x, y as u32, p);
            }
        }
    }
}

/// The page straightened along its thread(s), threads painted out. `None` when no thread is found.
/// The flag says whether the page was really bent (`false`: the thread was straight; it is only erased).
pub fn dewarp_with_threads(img: &RgbImage) -> Option<(RgbImage, Vec<Thread>, bool)> {
    let threads = find_threads(img, 2);
    if threads.is_empty() {
        return None;
    }
    let mut work = img.clone();
    for t in &threads {
        erase_thread(&mut work, t);
    }
    let guides: Vec<Vec<(f32, f32)>> = threads.iter().map(|t| t.points.clone()).collect();
    match dewarp_guides(&work, &guides, estimate_background(img)) {
        Some(o) => Some((o, threads, true)),
        None => Some((work, threads, false)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::register::testpage::page;
    use image::Rgb;

    /// Bend a page: column x moves down by `amp * sin`, and draw a thread that bends with it.
    fn bent(amp: f32, thread_y: Option<u32>) -> RgbImage {
        let flat = {
            let mut p = page(900, 700, 41);
            if let Some(ty) = thread_y {
                for x in 0..900 {
                    for y in ty..ty + 3 {
                        p.put_pixel(x, y, Rgb([40, 30, 30]));
                    }
                }
            }
            p
        };
        let mut o = RgbImage::from_pixel(900, 700, Rgb([236, 232, 222]));
        for x in 0..900u32 {
            let d = (amp * (x as f32 / 899.0 * std::f32::consts::PI).sin()).round() as i32;
            for y in 0..700i32 {
                let sy = y - d;
                if (0..700).contains(&sy) {
                    o.put_pixel(x, y as u32, *flat.get_pixel(x, sy as u32));
                }
            }
        }
        o
    }

    /// How sharply the rows of dark pixels stand out (variance of the row sums): high when the
    /// text lines are level, low when they are bent across rows.
    fn levelness(img: &RgbImage) -> f64 {
        let rows: Vec<f64> = (150..600u32)
            .map(|y| {
                (120..780u32)
                    .filter(|x| img.get_pixel(*x, y)[0] < 110)
                    .count() as f64
            })
            .collect();
        let m = rows.iter().sum::<f64>() / rows.len() as f64;
        rows.iter().map(|r| (r - m).powi(2)).sum::<f64>() / rows.len() as f64
    }

    #[test]
    fn a_thread_is_found_followed_and_removed() {
        let img = bent(26.0, Some(40));
        let t = find_threads(&img, 2);
        assert_eq!(t.len(), 1, "{t:?}");
        assert!(t[0].coverage > 0.9);
        // the middle of the thread sits 26 px below its ends
        let (first, mid) = (t[0].points[0], t[0].points[t[0].points.len() / 2]);
        assert!(
            ((mid.1 - first.1) * 700.0 - 26.0).abs() < 5.0,
            "{first:?} {mid:?}"
        );
        // painted out: nothing dark is left along its path
        let mut erased = img.clone();
        erase_thread(&mut erased, &t[0]);
        let left = (100..800u32)
            .filter(|x| {
                let yc =
                    41 + (26.0 * (*x as f32 / 899.0 * std::f32::consts::PI).sin()).round() as u32;
                (yc - 2..=yc + 2).any(|y| erased.get_pixel(*x, y)[0] < 120)
            })
            .count();
        assert!(left < 10, "{left} columns still show the thread");
        let (out, th, bent_) = dewarp_with_threads(&img).expect("thread");
        assert!(bent_ && th.len() == 1);
        // the text rows are level again: as sharp in the row profile as a page that was never bent
        let (was, now, flat) = (
            levelness(&img),
            levelness(&out),
            levelness(&bent(0.0, None)),
        );
        assert!(
            was < flat * 0.5 && now > flat * 0.6,
            "bent {was:.0}, straightened {now:.0}, flat {flat:.0}"
        );
    }

    #[test]
    fn text_alone_is_not_a_thread() {
        assert!(find_threads(&bent(20.0, None), 2).is_empty());
        assert!(dewarp_with_threads(&page(900, 700, 42)).is_none());
        assert!(find_threads(&RgbImage::new(50, 50), 2).is_empty());
    }
}
