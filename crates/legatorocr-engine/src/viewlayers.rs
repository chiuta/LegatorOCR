//! `--pdf-layers` (with `--pdf`): two viewer layers in the PDF, both hidden until the reader
//! turns them on in the viewer's layer panel. "Original scan" shows the picture as it came in,
//! fitted into the page, so a reader can check what clean-up and binarisation changed without
//! having the source files; "OCR doubts" outlines the words the engine was unsure of (with
//! `--ocr`), so a proofreader sees where to look.
//!
//! Limits: the original is the whole input picture (a spread for split pages), fitted and centred,
//! NOT aligned with the cleaned page; it is stored at up to 150 dpi, so the file grows by about a
//! JPEG of each page. Layers are optional content (PDF 1.5): allowed in PDF/A-2 and -3, forbidden
//! in PDF/A-1 (left out there). Viewers without a layer panel show the page as if the layers did
//! not exist.

use legatorocr_core::Word;
use std::sync::atomic::{AtomicBool, Ordering};

static ON: AtomicBool = AtomicBool::new(false);

pub fn set_enabled(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Words read with a confidence under this get a box in the "OCR doubts" layer.
pub const DOUBT_BELOW: f32 = 60.0;

/// Boxes (x, y from the top, width, height, in points) around the unsure words of a page.
pub fn doubt_boxes(words: &[Word], dpi: u32) -> Vec<[f32; 4]> {
    let k = 72.0 / dpi.clamp(36, 2400) as f32;
    words
        .iter()
        .filter(|w| {
            w.conf >= 0.0 && w.conf < DOUBT_BELOW && !w.text.trim().is_empty() && w.w > 0 && w.h > 0
        })
        .map(|w| {
            [
                w.x as f32 * k - 1.0,
                w.y as f32 * k - 1.0,
                w.w as f32 * k + 2.0,
                w.h as f32 * k + 2.0,
            ]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unsure_words_get_a_box() {
        let w = |conf: f32| Word {
            text: "x".into(),
            x: 300,
            y: 600,
            w: 150,
            h: 30,
            conf,
            line: 0,
        };
        let b = doubt_boxes(&[w(95.0), w(40.0), w(-1.0)], 300);
        assert_eq!(b, vec![[71.0, 143.0, 38.0, 9.2]]);
    }
}
