use crate::binarize::Threshold;
use crate::cleanup::{self, Dropout};
use crate::layers::{self, Layers, Patch};
use crate::{
    binarize, content, deskew, dewarp, orient, pictures, split, transform, BitImage, Rect,
};
use image::{imageops, DynamicImage, GrayImage, Rgb, RgbImage};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputMode {
    Color,
    Gray,
    /// Adaptive black & white (see [`Threshold`]).
    BlackWhite,
    /// Text as a sharp 1-bit layer; detected pictures kept as colour patches.
    Mixed,
    /// Like `Mixed`, plus a low-resolution paper background: colour book pages at a
    /// fraction of the size, text still razor sharp.
    Hybrid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitMode {
    Off,
    /// Detect the gutter of a two-page spread; leave single pages alone.
    Auto,
    /// Always cut in the exact middle.
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HAlign {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VAlign {
    Top,
    #[default]
    Center,
    Bottom,
}

#[derive(Debug, Clone)]
pub struct Settings {
    pub dpi: u32,
    /// Manual rotation, in quarter turns clockwise (0..=3), applied first.
    pub rotate_quarters: u8,
    /// Detect pages lying on their side (0°/90° only).
    pub auto_orient: bool,
    pub split: SplitMode,
    pub deskew: bool,
    /// Manual skew correction in degrees (clockwise positive). When set it
    /// replaces the automatic estimate, even if `deskew` is off.
    pub manual_skew_deg: Option<f32>,
    pub max_skew_deg: f32,
    /// Straighten curved text lines (page curl near the spine).
    pub dewarp: bool,
    /// User-marked guide lines for dewarping: each polyline of `(x, y)` points (fractions of the
    /// deskewed page's width and height) becomes a straight horizontal line. When present they
    /// replace the automatic estimate, even if `dewarp` is off.
    pub dewarp_guides: Vec<Vec<(f32, f32)>>,
    /// Like `dewarp_guides` but drawn on the *scanned sheet as loaded* (fractions of its width
    /// and height); they follow rotation, page split and deskew.
    pub sheet_dewarp_guides: Vec<Vec<(f32, f32)>>,
    /// Margins around the detected content, millimetres: left, top, right, bottom.
    pub margins_mm: [f32; 4],
    /// Per-page correction of the detected content box, mm: how far each side
    /// (left, top, right, bottom) moves *outwards* (negative = inwards).
    pub content_adjust_mm: [f32; 4],
    /// Fixed output page size (mm). Content is placed per `align`; grows if content is larger.
    pub page_size_mm: Option<(f32, f32)>,
    /// With a fixed page size: scale the content up or down so it fills the page width (and/or
    /// height), leaving only `FIT_MARGIN_PX` of paper at each side.
    pub fit_width: bool,
    pub fit_height: bool,
    pub align: (HAlign, VAlign),
    pub mode: OutputMode,
    /// Binarisation method for black & white / mixed / hybrid output.
    pub threshold: Threshold,
    /// Binarisation sensitivity 0–1 (higher = more ink).
    pub sauvola_k: f32,
    pub despeckle: bool,
    /// Even out lighting (shadows, darkened corners) in colour/gray/hybrid output.
    pub normalize_bg: bool,
    /// Resample the result to this resolution when lower than the scan's.
    pub output_dpi: Option<u32>,
    /// Picture detection sensitivity 0–1 for `Mixed` / `Hybrid`.
    pub picture_sensitivity: f32,
    /// Resolution of the `Hybrid` background layer.
    pub hybrid_bg_dpi: u32,
    /// Invert negative scans (light text on dark paper).
    pub auto_invert: bool,
    /// Stretch contrast so paper becomes white and ink black.
    pub auto_levels: bool,
    /// Unsharp-mask amount 0–2 (0 = off) for colour / gray / hybrid output.
    pub sharpen: f32,
    /// Straighten a bent left margin of a justified text block (marginal dewarping).
    pub dewarp_margin: bool,
    /// Black & white / mixed / hybrid: read the scan at 2 or 3 times its resolution (smooth
    /// interpolation of the gray values) before thresholding, so glyph edges come out as smooth
    /// curves instead of pixel staircases; the output has that many times the dpi. 0 or 1 = off.
    pub smooth_glyphs: u8,
    /// Lift the darkening toward the spine of a book page (fold shadow), column by column.
    pub fold_shadow: bool,
    /// Colour for the `erase_zones` rectangles instead of the paper tone (fill zones: white, black
    /// or any colour).
    pub fill_color: Option<[u8; 3]>,
    /// Right-to-left book: a sheet cut in two yields the right-hand page first.
    pub right_to_left: bool,
    /// Make the paper pure white (colour / gray / hybrid output): evens the lighting out and
    /// pushes everything close to the paper tone to 255, so the page compresses and prints clean.
    pub remove_bg: bool,
    /// Edge-preserving noise smoothing 0–1 (0 = off): flat areas are smoothed, strokes are kept.
    pub denoise: f32,
    /// Deconvolution against a mild blur 0–1 (0 = off), for soft or out-of-focus scans.
    pub deblur: f32,
    /// Erase binder / punch holes near the page edge.
    pub punch_holes: bool,
    /// Erase fingers holding the page at the border (skin-coloured regions).
    pub fingers: bool,
    /// Erase ruled lines (1-bit output only).
    pub remove_lines: bool,
    /// Rectangles (x, y, width, height in mm from the top-left of each page) painted with
    /// the paper colour before anything else is measured (stamps, notes, scanner marks).
    pub erase_zones: Vec<[f32; 4]>,
    /// Rectangles (x, y, width, height in mm, same frame as `erase_zones`) that are always
    /// kept as colour pictures in mixed / hybrid output, whatever the automatic detector says.
    pub picture_zones: Vec<[f32; 4]>,
    /// Like `picture_zones` but in millimetres of the *scanned sheet as loaded* (before
    /// rotation, splitting and deskew); drawn with the mouse in the GUI, stored per sheet.
    /// Followed through those steps, so they stay on the picture. Not followed through
    /// perspective correction (then they are dropped) or dewarping (position approximate).
    pub sheet_picture_zones: Vec<[f32; 4]>,
    /// Rectangles (mm, same frame as `picture_zones`) where the *automatic* picture detector
    /// is overruled: whatever it found there is cut out of its zones, so that text or paper it
    /// took for a picture goes back to the black-and-white layer. Hand-marked pictures win.
    pub no_picture_zones: Vec<[f32; 4]>,
    /// Like `no_picture_zones` but in millimetres of the *scanned sheet as loaded*, drawn with
    /// the mouse and followed through rotation, splitting and deskew like `sheet_picture_zones`.
    pub sheet_no_picture_zones: Vec<[f32; 4]>,
    /// Look for pictures automatically in mixed / hybrid output (default). Off: only the
    /// hand-marked picture zones are kept as colour.
    pub auto_pictures: bool,
    /// Like `erase_zones` but in millimetres of the *scanned sheet as loaded* (before
    /// rotation and page splitting); drawn with the mouse in the GUI, stored per sheet.
    pub sheet_erase_zones: Vec<[f32; 4]>,
    /// Working rectangle (x, y, w, h in mm of the sheet as loaded): everything outside it is
    /// painted with the paper colour before anything is measured. Drawn in the GUI, stored per sheet.
    pub sheet_work_mm: Option<[f32; 4]>,
    /// The user turned this sheet by hand (even back to 0 degrees): neither the built-in sideways
    /// check nor Tesseract's OSD may turn it again.
    pub sheet_orient_locked: bool,
    /// Fine turn of the whole sheet in degrees (clockwise positive, at most ±45), applied to the
    /// loaded sheet before it is cut in two, so that a spread scanned crooked can be levelled
    /// until the gutter is vertical. The canvas grows so nothing is clipped; hand-drawn zones and
    /// guide points follow the turn (a zone becomes the box around its turned corners).
    pub sheet_turn_deg: f32,
    /// Find the fine turn of every sheet by itself (see [`detect_sheet_turn`]) when the sheet has no
    /// turn of its own: for batches of spreads scanned crooked. Costs one extra text-line analysis
    /// per sheet.
    pub auto_sheet_turn: bool,
    /// Where to cut a two-page sheet: a fraction (0-1) of the loaded sheet's width, set by dragging
    /// a line on the original. With a fine turn (`sheet_turn_deg`) the cut goes through the middle
    /// of that line as the turn carries it, and is vertical on the turned sheet. Used when splitting is on, at any rotation (on a sheet turned by
    /// 90 or 270 degrees the two pages lie one above the other).
    pub sheet_split_frac: Option<f32>,
    /// Lean of the manual cut line, degrees clockwise from vertical (at most ±20): the line passes
    /// through the middle of the sheet's height at the position given by `sheet_split_frac`, and
    /// each page keeps its side of the slanted line (the other side is painted with the paper
    /// colour). Only used together with a manual cut position.
    pub sheet_split_angle_deg: f32,
    /// Manual keystone (trapezoid) correction of the sheet as `[vertical, horizontal]` percentages
    /// (at most ±30), applied after the fine turn and before the cut (see
    /// [`perspective::keystone`](crate::perspective::keystone)). Hand-drawn zones are dropped when
    /// it applies (guide lines follow), as with `perspective`.
    pub sheet_keystone: [f32; 2],
    /// Keystone correction of each page after the cut (same meaning as `sheet_keystone`), for pages
    /// of a spread that bend differently. Zones drawn on the page are dropped when it applies.
    pub page_keystone: [f32; 2],
    /// OCR zones and ignored areas of this page only (`X,Y,W,H[=LANG][#table]` / `X,Y,W,H`,
    /// separated by `;`, millimetres on the processed page). Only the OCR step of the engine reads
    /// them, from the settings of the page (`part_settings`); the pipeline itself ignores them.
    pub page_ocr_zones: String,
    pub page_ocr_ignore: String,
    /// Image boxes of this page for the Word export (`X,Y,W,H;…`, mm on the processed page): the
    /// area is cut out as a picture, placed in reading order, and its text is not recognised.
    pub page_image_boxes: String,
    /// Complete settings for one half of a cut sheet (`[0]` left page, `[1]` right page), used
    /// instead of the sheet's own for everything done to the page after the cut: clean-up, content
    /// box, output mode. Built by the caller from the general settings plus the page's own values
    /// (the cut itself and anything before it follow the sheet's settings). Not used for sheets
    /// that are not cut.
    pub part_settings: [Option<Box<Settings>>; 2],
    /// Drop one printed colour (form rules, stamps).
    pub dropout: Dropout,
    /// Despeckle strength 0.25–4 (1 = default speck size).
    pub despeckle_strength: f32,
    /// Fade print showing through thin paper (also levels the lighting).
    pub show_through: bool,
    /// Smooth halftone screens of printed photographs.
    pub descreen: bool,
    /// Straighten pages photographed at an angle (finds the page quadrilateral).
    pub perspective: bool,
    /// Paint over the table or bag still visible around the page (phone photos).
    pub trim_background: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dpi: 300,
            rotate_quarters: 0,
            auto_orient: true,
            split: SplitMode::Auto,
            deskew: true,
            manual_skew_deg: None,
            max_skew_deg: 7.0,
            dewarp: false,
            dewarp_guides: Vec::new(),
            sheet_dewarp_guides: Vec::new(),
            margins_mm: [5.0; 4],
            content_adjust_mm: [0.0; 4],
            page_size_mm: None,
            fit_width: false,
            fit_height: false,
            align: (HAlign::Center, VAlign::Center),
            mode: OutputMode::Color,
            threshold: Threshold::Sauvola,
            sauvola_k: 0.3,
            despeckle: true,
            normalize_bg: false,
            output_dpi: None,
            picture_sensitivity: 0.5,
            hybrid_bg_dpi: 100,
            auto_invert: false,
            auto_levels: false,
            sharpen: 0.0,
            dewarp_margin: false,
            smooth_glyphs: 0,
            fold_shadow: false,
            fill_color: None,
            right_to_left: false,
            remove_bg: false,
            denoise: 0.0,
            deblur: 0.0,
            punch_holes: false,
            fingers: false,
            remove_lines: false,
            erase_zones: Vec::new(),
            picture_zones: Vec::new(),
            sheet_picture_zones: Vec::new(),
            no_picture_zones: Vec::new(),
            sheet_no_picture_zones: Vec::new(),
            auto_pictures: true,
            sheet_erase_zones: Vec::new(),
            sheet_work_mm: None,
            sheet_orient_locked: false,
            sheet_turn_deg: 0.0,
            auto_sheet_turn: false,
            sheet_split_frac: None,
            sheet_split_angle_deg: 0.0,
            sheet_keystone: [0.0; 2],
            page_keystone: [0.0; 2],
            part_settings: [None, None],
            page_ocr_zones: String::new(),
            page_ocr_ignore: String::new(),
            page_image_boxes: String::new(),
            dropout: Dropout::Off,
            despeckle_strength: 1.0,
            show_through: false,
            descreen: false,
            perspective: false,
            trim_background: false,
        }
    }
}

#[derive(Clone)]
pub enum PageImage {
    Rgb(RgbImage),
    Gray(GrayImage),
    Bw(BitImage),
}

impl PageImage {
    pub fn width(&self) -> u32 {
        match self {
            PageImage::Rgb(i) => i.width(),
            PageImage::Gray(i) => i.width(),
            PageImage::Bw(i) => i.w,
        }
    }
    pub fn height(&self) -> u32 {
        match self {
            PageImage::Rgb(i) => i.height(),
            PageImage::Gray(i) => i.height(),
            PageImage::Bw(i) => i.h,
        }
    }
    pub fn to_gray(&self) -> GrayImage {
        match self {
            PageImage::Rgb(i) => transform::gray_of(i),
            PageImage::Gray(i) => i.clone(),
            PageImage::Bw(b) => b.to_gray(),
        }
    }
    pub fn to_dynamic(&self) -> DynamicImage {
        match self {
            PageImage::Rgb(i) => DynamicImage::ImageRgb8(i.clone()),
            _ => DynamicImage::ImageLuma8(self.to_gray()),
        }
    }
}

#[derive(Clone)]
pub struct Page {
    /// The flattened page (what you see; what OCR reads; what image export writes).
    pub image: PageImage,
    /// Resolution of `image` (the output dpi when resampling was requested).
    pub dpi: u32,
    /// Skew that was corrected, in degrees (clockwise positive).
    pub skew_deg: f32,
    /// `true` if no content was found.
    pub blank: bool,
    /// Which half of a split spread this is: `Some(0)` left, `Some(1)` right.
    pub split_index: Option<u8>,
    /// Where the detected content box (after the per-page adjustment) lies on this page:
    /// x, y, width, height in pixels of `image`. `None` for blank pages. Lets a viewer draw
    /// the box and turn a drag of its edges into `Settings::content_adjust_mm`.
    pub content_box: Option<[u32; 4]>,
    /// Layered form (`Mixed`/`Hybrid`): the PDF writer stores these instead of `image`.
    pub layers: Option<Layers>,
}

fn mm_to_px(mm: f32, dpi: u32) -> u32 {
    (mm / 25.4 * dpi as f32).round().max(0.0) as u32
}

/// Ink map for *analysis* only, computed on a copy of at most ≈150 dpi (a 600 dpi
/// scan is analysed on 1/16 of the pixels). Returns the map and the factor by which
/// it is smaller than the source, plus the dpi it corresponds to.
struct Analysis {
    ink: BitImage,
    factor: u32,
    dpi: u32,
}

/// Ink map for very faint writing (soft pencil, a pale photocopy) that the normal analysis
/// takes for paper: per tile, a pixel counts as ink when it is darker than the tile's paper
/// level by more than a few times the tile's own noise. Only consulted for pages that came out
/// blank, so ordinary scans are not affected; speckle is left to `detect_content`, which needs
/// clustered ink.
fn faint_ink(small: &GrayImage) -> BitImage {
    let (w, h) = (small.width() as usize, small.height() as usize);
    let mut out = BitImage::new(w as u32, h as u32);
    let t = 48usize;
    let mut y0 = 0;
    while y0 < h {
        let y1 = (y0 + t).min(h);
        let mut x0 = 0;
        while x0 < w {
            let x1 = (x0 + t).min(w);
            let mut v: Vec<u8> = Vec::with_capacity((x1 - x0) * (y1 - y0));
            for y in y0..y1 {
                for x in x0..x1 {
                    v.push(small.get_pixel(x as u32, y as u32)[0]);
                }
            }
            v.sort_unstable();
            let med = v[v.len() / 2] as i32;
            let paper = v[v.len() * 9 / 10] as i32;
            let mut dev: Vec<i32> = v.iter().map(|&p| (p as i32 - med).abs()).collect();
            dev.sort_unstable();
            let sigma = 1.4826 * dev[dev.len() / 2] as f32;
            let thr = (5.0 * sigma).max(12.0) as i32;
            for y in y0..y1 {
                for x in x0..x1 {
                    if paper - small.get_pixel(x as u32, y as u32)[0] as i32 > thr {
                        out.data[y * w + x] = 1;
                    }
                }
            }
            x0 = x1;
        }
        y0 = y1;
    }
    out
}

fn analyse(gray: &GrayImage, dpi: u32) -> Analysis {
    let factor = (dpi / 150).max(1);
    let small = transform::downscale_gray(gray, factor);
    let eff = (dpi / factor).max(1);
    Analysis {
        ink: binarize::sauvola(&small, (eff / 8).max(15), 0.3),
        factor,
        dpi: eff,
    }
}

/// Largest output canvas side and area the pipeline will build.
const MAX_SIDE_PX: u32 = 16_000;
const MAX_AREA_PX: f64 = 150e6;

impl Settings {
    /// Copy with every value forced into a range the pipeline can handle:
    /// non-finite numbers fall back to defaults, sizes are bounded so that a
    /// typo (`--margin 100000`) cannot request a multi-gigabyte canvas.
    pub fn sanitized(&self) -> Settings {
        let d = Settings::default();
        let fin = |v: f32, lo: f32, hi: f32, dflt: f32| {
            if v.is_finite() {
                v.clamp(lo, hi)
            } else {
                dflt
            }
        };
        let mut s = self.clone();
        // a page's own settings are checked like the sheet's, and carry no pages of their own
        s.part_settings = std::array::from_fn(|i| {
            self.part_settings[i].as_ref().map(|p| {
                let mut p = p.sanitized();
                p.part_settings = [None, None];
                Box::new(p)
            })
        });
        s.dpi = s.dpi.clamp(36, 2400);
        s.rotate_quarters %= 4;
        s.smooth_glyphs = s.smooth_glyphs.min(3);
        s.dewarp_guides.truncate(64);
        s.sheet_dewarp_guides.truncate(64);
        for g in s.sheet_dewarp_guides.iter_mut() {
            g.truncate(256);
            g.retain(|p| p.0.is_finite() && p.1.is_finite());
        }
        for g in &mut s.dewarp_guides {
            g.truncate(256);
        }
        s.sheet_turn_deg = if s.sheet_turn_deg.is_finite() {
            s.sheet_turn_deg.clamp(-45.0, 45.0)
        } else {
            0.0
        };
        s.sheet_keystone = s.sheet_keystone.map(|k| {
            if k.is_finite() {
                k.clamp(-30.0, 30.0)
            } else {
                0.0
            }
        });
        s.sheet_split_angle_deg = if s.sheet_split_angle_deg.is_finite() {
            s.sheet_split_angle_deg.clamp(-20.0, 20.0)
        } else {
            0.0
        };
        s.manual_skew_deg = s
            .manual_skew_deg
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(-45.0, 45.0));
        s.max_skew_deg = fin(s.max_skew_deg, 0.0, 15.0, d.max_skew_deg);
        // No canvas side may exceed MAX_SIDE_PX and the area is capped, whatever the
        // dpi: a typo like `--page-size 2000x2000 --dpi 2400` must not ask for 35 gigapixels.
        let max_mm = MAX_SIDE_PX as f32 * 25.4 / s.dpi as f32;
        for (m, dm) in s.margins_mm.iter_mut().zip(d.margins_mm) {
            *m = fin(*m, 0.0, 200.0f32.min(max_mm / 4.0), dm.min(max_mm / 4.0));
        }
        for a in s.content_adjust_mm.iter_mut() {
            *a = fin(*a, -100.0, 100.0, 0.0);
        }
        s.page_size_mm = s.page_size_mm.and_then(|(w, h)| {
            (w.is_finite() && h.is_finite() && w >= 10.0 && h >= 10.0).then(|| {
                let (mut w, mut h) = (w.min(2000.0).min(max_mm), h.min(2000.0).min(max_mm));
                let px = (w as f64 * s.dpi as f64 / 25.4) * (h as f64 * s.dpi as f64 / 25.4);
                if px > MAX_AREA_PX {
                    let k = (MAX_AREA_PX / px).sqrt() as f32;
                    w *= k;
                    h *= k;
                }
                (w, h)
            })
        });
        s.sauvola_k = fin(s.sauvola_k, 0.0, 1.0, d.sauvola_k);
        s.picture_sensitivity = fin(s.picture_sensitivity, 0.0, 1.0, d.picture_sensitivity);
        s.hybrid_bg_dpi = s.hybrid_bg_dpi.clamp(36, 300);
        s.sharpen = fin(s.sharpen, 0.0, 2.0, 0.0);
        s.denoise = fin(s.denoise, 0.0, 1.0, 0.0);
        s.deblur = fin(s.deblur, 0.0, 1.0, 0.0);
        s.despeckle_strength = fin(s.despeckle_strength, 0.25, 4.0, 1.0);
        s.sheet_erase_zones = s
            .sheet_erase_zones
            .iter()
            .filter(|z| z.iter().all(|v| v.is_finite()) && z[2] > 0.0 && z[3] > 0.0)
            .take(64)
            .map(|z| {
                [
                    z[0].clamp(-5000.0, 5000.0),
                    z[1].clamp(-5000.0, 5000.0),
                    z[2].min(5000.0),
                    z[3].min(5000.0),
                ]
            })
            .collect();
        s.sheet_picture_zones = s
            .sheet_picture_zones
            .iter()
            .filter(|z| z.iter().all(|v| v.is_finite()) && z[2] > 0.0 && z[3] > 0.0)
            .take(64)
            .map(|z| {
                [
                    z[0].clamp(-5000.0, 5000.0),
                    z[1].clamp(-5000.0, 5000.0),
                    z[2].min(5000.0),
                    z[3].min(5000.0),
                ]
            })
            .collect();
        let clean = |v: &Vec<[f32; 4]>| -> Vec<[f32; 4]> {
            v.iter()
                .filter(|z| z.iter().all(|v| v.is_finite()) && z[2] > 0.0 && z[3] > 0.0)
                .take(64)
                .map(|z| {
                    [
                        z[0].clamp(-5000.0, 5000.0),
                        z[1].clamp(-5000.0, 5000.0),
                        z[2].min(5000.0),
                        z[3].min(5000.0),
                    ]
                })
                .collect()
        };
        s.no_picture_zones = clean(&s.no_picture_zones);
        s.sheet_no_picture_zones = clean(&s.sheet_no_picture_zones);
        s.picture_zones = s
            .picture_zones
            .iter()
            .filter(|z| z.iter().all(|v| v.is_finite()) && z[2] > 0.0 && z[3] > 0.0)
            .take(64)
            .map(|z| {
                [
                    z[0].clamp(-5000.0, 5000.0),
                    z[1].clamp(-5000.0, 5000.0),
                    z[2].min(5000.0),
                    z[3].min(5000.0),
                ]
            })
            .collect();
        s.erase_zones = s
            .erase_zones
            .iter()
            .filter(|z| z.iter().all(|v| v.is_finite()) && z[2] > 0.0 && z[3] > 0.0)
            .take(64)
            .map(|z| {
                [
                    z[0].clamp(-5000.0, 5000.0),
                    z[1].clamp(-5000.0, 5000.0),
                    z[2].min(5000.0),
                    z[3].min(5000.0),
                ]
            })
            .collect();
        s.output_dpi = s.output_dpi.filter(|&o| o >= 36).map(|o| o.min(s.dpi));
        s
    }
}

/// Stages shared by [`process_page`] and [`measure_page`]: orientation and page split.
/// One page cut from a sheet: the image, which half it is, and the hand-marked picture zones
/// (x, y, width, height in pixels of this image).
type Guides = Vec<Vec<(f32, f32)>>;
/// Zones carry a fifth number: 0 for a hand-marked picture, 1 for a "no automatic picture here" rectangle.
type SheetPart = (RgbImage, Option<u8>, Vec<[f32; 5]>, Guides);

/// Rotate a pixel rectangle together with an image of `w`×`h` by `turns` quarter turns
/// clockwise; returns the new image size too.
fn rot90_rects(rects: &mut [[f32; 5]], w: u32, h: u32, turns: u8) -> (u32, u32) {
    let (mut w, mut h) = (w, h);
    for _ in 0..turns % 4 {
        for r in rects.iter_mut() {
            // (x, y) -> (H - y, x) for a point, so a rectangle keeps its corner nearest the origin
            *r = [h as f32 - r[1] - r[3], r[0], r[3], r[2], r[4]];
        }
        std::mem::swap(&mut w, &mut h);
    }
    (w, h)
}

/// The same quarter turns for points: (x, y) -> (H - y, x).
fn rot90_points(g: &mut Guides, w: u32, h: u32, turns: u8) {
    let (mut w, mut h) = (w, h);
    for _ in 0..turns % 4 {
        for l in g.iter_mut() {
            for p in l.iter_mut() {
                *p = (h as f32 - p.1, p.0);
            }
        }
        std::mem::swap(&mut w, &mut h);
    }
}

/// The fine turn (degrees, clockwise, as `sheet_turn_deg` takes it) that levels the text lines of
/// the whole loaded sheet, for the "Auto" button next to the slider. `None` when the sheet has too
/// little text to judge or the lines do not agree on a direction. Searches up to ±20 degrees (the
/// per-page deskew only looks as far as `--max-skew`); the result is rounded to 0.1.
pub fn detect_sheet_turn(src: &DynamicImage, s: &Settings) -> Option<f32> {
    let s = &s.sanitized();
    let mut rgb = src.to_rgb8();
    if !s.rotate_quarters.is_multiple_of(4) {
        rgb = transform::rot90(&rgb, s.rotate_quarters);
    }
    level_turn(&rgb, s.dpi)
}

fn level_turn(rgb: &RgbImage, dpi: u32) -> Option<f32> {
    let a = analyse(&transform::gray_of(rgb), dpi);
    let deg = deskew::detect_skew(&a.ink, 20.0)?.to_degrees();
    let deg = (deg * 10.0).round() / 10.0;
    (deg.abs() >= 0.1).then_some(deg)
}

/// A guess at the keystone correction (`[vertical, horizontal]` percent, as `page_keystone` takes
/// it) for every page the sheet yields after the cut, for an "auto trapezoid" button. The
/// horizontal value comes from how the text lines tilt in the upper and in the lower part of the
/// page (they fan out when one side of the page is nearer the camera); the vertical one from how
/// the width of the text differs between those parts, so it is only offered when the difference
/// is clear. Each entry is the page's index in the cut (`None` when not cut) and the guess
/// (`[0, 0]` when the page needs none or has too little text to judge).
pub fn detect_page_keystone(src: &DynamicImage, s: &Settings) -> Vec<(Option<u8>, [f32; 2])> {
    let mut s = s.sanitized();
    s.page_keystone = [0.0; 2];
    s.part_settings = [None, None];
    let src = &*erase_on_sheet(src, &s);
    split_sheet(src, &s)
        .into_iter()
        .map(|(img, idx, _, _)| (idx, page_keystone_of(&img, s.dpi)))
        .collect()
}

fn page_keystone_of(img: &RgbImage, dpi: u32) -> [f32; 2] {
    let a = analyse(&transform::gray_of(img), dpi);
    let ink = &a.ink;
    if ink.w < 40 || ink.h < 60 {
        return [0.0; 2];
    }
    // the upper and the lower part of the page, leaving the margins and the edges out
    let band = |from: f32, to: f32| -> BitImage {
        let (y0, y1) = ((ink.h as f32 * from) as u32, (ink.h as f32 * to) as u32);
        let mut b = BitImage::new(ink.w, y1 - y0);
        for y in y0..y1 {
            for x in 0..ink.w {
                if ink.get(x, y) {
                    b.set(x, y - y0, true);
                }
            }
        }
        b
    };
    let (top, bottom) = (band(0.12, 0.40), band(0.60, 0.88));
    // horizontal: lines tilt by +-c/W at 1/6 and 5/6 of the height when the left edge is c shorter
    // at each end; deskew's answer is the clockwise turn that levels them
    let h = match (
        deskew::line_angle(&top, 8.0),
        deskew::line_angle(&bottom, 8.0),
    ) {
        (Some(at), Some(ab)) => {
            let c = 0.75 * ink.w as f32 * (at - ab);
            200.0 * c / ink.h as f32
        }
        _ => 0.0,
    };
    // vertical: where the text block starts and ends in each band. Real text is ragged (short
    // lines, headings, pictures), so the margins are read from the lines themselves: the left
    // margin is the 20th percentile of the line starts, the right one the 80th of the line ends.
    // A keystone moves the two margins in opposite directions (the block narrows); a shift or a
    // turn moves both the same way, and a ragged block moves them at random: only a clear,
    // mirrored drift of both is believed.
    let edges = |b: &BitImage| -> Option<(f32, f32)> {
        let b = crate::orient::without_long_runs(b, 150);
        let (mut lefts, mut rights) = (Vec::new(), Vec::new());
        for y in 0..b.h {
            let (mut first, mut last, mut n) = (None, 0u32, 0u32);
            for x in 0..b.w {
                if b.get(x, y) {
                    first.get_or_insert(x);
                    last = x;
                    n += 1;
                }
            }
            if let (Some(f), true) = (first, n >= 8) {
                lefts.push(f as f32);
                rights.push(last as f32);
            }
        }
        if lefts.len() < 40 {
            return None;
        }
        let pick = |v: &mut Vec<f32>, q: f32| {
            v.sort_by(|a, b| a.total_cmp(b));
            v[((v.len() - 1) as f32 * q) as usize]
        };
        Some((pick(&mut lefts, 0.2), pick(&mut rights, 0.8)))
    };
    let v = match (edges(&top), edges(&bottom)) {
        (Some((lt, rt)), Some((lb, rb))) => {
            let (dl, dr) = (lb - lt, rb - rt);
            let narrow = dr - dl; // the block is this much narrower (<0) or wider at the bottom
            let w = ink.w as f32;
            let mirrored = (dl + dr).abs() <= 0.5 * narrow.abs();
            let both = dl.abs() >= 0.004 * w && dr.abs() >= 0.004 * w;
            let v = 200.0 * narrow / w;
            // a drift beyond 6 % is no keystone of a photographed page: it is a picture, a table
            // or a heading skewing the margins, so it is not believed either
            if mirrored && both && (1.5..=6.0).contains(&v.abs()) {
                v
            } else {
                0.0
            }
        }
        _ => 0.0,
    };
    let round = |x: f32| (x.clamp(-15.0, 15.0) * 10.0).round() / 10.0;
    let (v, h) = (round(v), round(h));
    // below half a percent a correction does more harm (resampling) than good
    [
        if v.abs() >= 0.5 { v } else { 0.0 },
        if h.abs() >= 0.5 { h } else { 0.0 },
    ]
}

/// Where a point of an `w` x `h` image lands after [`transform::rotate_cw`] by `rad` (same
/// centre mapping as the resampling there, on the enlarged canvas).
fn turn_point(p: (f32, f32), w: u32, h: u32, rad: f32) -> (f32, f32) {
    let (s, c) = (rad.sin(), rad.cos());
    let nw = (w as f32 * c.abs() + h as f32 * s.abs()).ceil().max(1.0);
    let nh = (w as f32 * s.abs() + h as f32 * c.abs()).ceil().max(1.0);
    let (dx, dy) = (p.0 - w as f32 / 2.0, p.1 - h as f32 / 2.0);
    (nw / 2.0 + dx * c - dy * s, nh / 2.0 + dx * s + dy * c)
}

/// Where the user's cut line (a fraction `f` of the loaded sheet's width, or of its height for a
/// sheet turned by a quarter) falls on the sheet as it is now: through the middle of the line when
/// the sheet was turned by a fine angle, plain `f * size` otherwise.
/// The gutter of a two-page spread found on the ink, in pixels of `rgb` (None: no clear gutter).
fn auto_gutter(rgb: &RgbImage, s: &Settings) -> Option<u32> {
    let a = analyse(&transform::gray_of(rgb), s.dpi);
    // a spread scanned crooked has a leaning gutter: look for it on the levelled ink
    let ink = match crate::deskew::detect_skew(&a.ink, s.max_skew_deg) {
        Some(ang) if ang.abs() > 0.1f32.to_radians() => split::level(&a.ink, ang),
        _ => a.ink,
    };
    split::find_gutter(&ink).map(|x| (x * a.factor).min(rgb.width().saturating_sub(1)))
}

fn cut_coordinate(f: f32, along_x: bool, size_now: u32, turned: Option<(u32, u32, f32)>) -> f32 {
    match turned {
        Some((w, h, rad)) if along_x => turn_point((f * w as f32, h as f32 / 2.0), w, h, rad).0,
        Some((w, h, rad)) => turn_point((w as f32 / 2.0, f * h as f32), w, h, rad).1,
        None => f * size_now as f32,
    }
}

fn turn_rect(z: &mut [f32; 5], w: u32, h: u32, rad: f32) {
    let corners = [
        (z[0], z[1]),
        (z[0] + z[2], z[1]),
        (z[0], z[1] + z[3]),
        (z[0] + z[2], z[1] + z[3]),
    ]
    .map(|q| turn_point(q, w, h, rad));
    let (x0, x1) = corners
        .iter()
        .fold((f32::MAX, f32::MIN), |a, q| (a.0.min(q.0), a.1.max(q.0)));
    let (y0, y1) = corners
        .iter()
        .fold((f32::MAX, f32::MIN), |a, q| (a.0.min(q.1), a.1.max(q.1)));
    *z = [x0, y0, x1 - x0, y1 - y0, z[4]];
}

fn split_sheet(src: &DynamicImage, s: &Settings) -> Vec<SheetPart> {
    let mut parts = split_sheet_left_first(src, s);
    if s.right_to_left && parts.len() == 2 {
        parts.reverse();
    }
    parts
}

fn split_sheet_left_first(src: &DynamicImage, s: &Settings) -> Vec<SheetPart> {
    let base = crate::stage("sheet/to-rgb", || src.to_rgb8());
    let (w0, h0) = base.dimensions();
    let px = |mm: f32| mm / 25.4 * s.dpi as f32;
    let mut zones: Vec<[f32; 5]> = s
        .sheet_picture_zones
        .iter()
        .map(|z| [px(z[0]), px(z[1]), px(z[2]), px(z[3]), 0.0])
        .chain(
            s.sheet_no_picture_zones
                .iter()
                .map(|z| [px(z[0]), px(z[1]), px(z[2]), px(z[3]), 1.0]),
        )
        .collect();
    rot90_rects(&mut zones, w0, h0, s.rotate_quarters);
    // mouse-drawn dewarp guides: fractions of the sheet as loaded -> pixels, then followed
    let mut guides: Guides = s
        .sheet_dewarp_guides
        .iter()
        .map(|g| {
            g.iter()
                .map(|p| (p.0 * w0 as f32, p.1 * h0 as f32))
                .collect()
        })
        .collect();
    rot90_points(&mut guides, w0, h0, s.rotate_quarters);
    let mut rgb = if s.rotate_quarters.is_multiple_of(4) {
        base // nothing turned: no copy at all
    } else {
        transform::rot90(&base, s.rotate_quarters)
    };
    // (width, height, angle) of the sheet before the fine turn: the cut line the user dragged on the
    // original is placed through this
    let mut turned: Option<(u32, u32, f32)> = None;
    let turn_deg = if s.sheet_turn_deg.abs() < 0.01 && s.auto_sheet_turn {
        crate::stage("sheet/auto-turn", || level_turn(&rgb, s.dpi)).unwrap_or(0.0)
    } else {
        s.sheet_turn_deg
    };
    if turn_deg.abs() >= 0.01 {
        let rad = turn_deg.to_radians();
        let (w, h) = rgb.dimensions();
        if transform::rotation_fits(w, h, rad) {
            turned = Some((w, h, rad));
            let fill = transform::estimate_background(&rgb);
            rgb = crate::stage("sheet/fine-turn", || transform::rotate_cw(&rgb, rad, fill));
            for z in zones.iter_mut() {
                turn_rect(z, w, h, rad);
            }
            for g in guides.iter_mut() {
                for p in g.iter_mut() {
                    *p = turn_point(*p, w, h, rad);
                }
            }
        }
    }
    if s.sheet_keystone.iter().any(|k| k.abs() >= 0.05) {
        let mut moved: Guides = guides.clone();
        if let Some(flat) = crate::stage("sheet/keystone", || {
            crate::perspective::keystone(&rgb, s.sheet_keystone[0], s.sheet_keystone[1], &mut moved)
        }) {
            rgb = flat;
            zones.clear();
            guides = moved;
        }
    }
    if s.perspective {
        // guide points are carried through the projective warp; zones are not followed
        let mut moved: Guides = guides.clone();
        if let Some(flat) = crate::stage("sheet/perspective", || {
            crate::perspective::correct_tracking(&rgb, &mut moved)
        }) {
            rgb = flat;
            zones.clear();
            guides = moved;
        }
    }

    // a sheet the user turned by hand is not turned again: the automatic check would take the
    // sideways result for a mistake and add a second quarter turn (90 + 90 = upside down)
    if s.auto_orient && s.rotate_quarters.is_multiple_of(4) && !s.sheet_orient_locked {
        let a = crate::stage("sheet/orient", || analyse(&transform::gray_of(&rgb), s.dpi));
        if orient::needs_quarter_turn(&a.ink, a.dpi) {
            rot90_rects(&mut zones, rgb.width(), rgb.height(), 1);
            rot90_points(&mut guides, rgb.width(), rgb.height(), 1);
            rgb = transform::rot90(&rgb, 1);
        }
    }

    // a sheet turned by 90 or 270 degrees: the line the user dragged on the original (vertical
    // there) is a horizontal line on the turned sheet, and the two pages lie one above the other.
    // The page that was on the left of the original comes first.
    if s.split != SplitMode::Off && !s.rotate_quarters.is_multiple_of(2) {
        let cut_y = s
            .sheet_split_frac
            .filter(|f| f.is_finite() && *f > 0.0 && *f < 1.0)
            .map(|f| {
                let fy = if s.rotate_quarters % 4 == 1 {
                    f
                } else {
                    1.0 - f
                };
                cut_coordinate(fy, false, rgb.height(), turned).round() as u32
            })
            .filter(|&y| y > 0 && y < rgb.height());
        if let Some(y) = cut_y {
            let (w, h) = (rgb.width(), rgb.height());
            let top = imageops::crop_imm(&rgb, 0, 0, w, y).to_image();
            let bottom = imageops::crop_imm(&rgb, 0, y, w, h - y).to_image();
            let yf = y as f32;
            let clip = |z: &[f32; 5], y0: f32, y1: f32| {
                let (a, b) = (z[1].max(y0), (z[1] + z[3]).min(y1));
                (b > a).then_some([z[0], a - y0, z[2], b - a, z[4]])
            };
            let tz: Vec<[f32; 5]> = zones.iter().filter_map(|z| clip(z, 0.0, yf)).collect();
            let bz: Vec<[f32; 5]> = zones.iter().filter_map(|z| clip(z, yf, h as f32)).collect();
            let part = |y0: f32, y1: f32| -> Guides {
                guides
                    .iter()
                    .map(|g| {
                        g.iter()
                            .filter(|p| p.1 >= y0 && p.1 < y1)
                            .map(|p| (p.0, p.1 - y0))
                            .collect::<Vec<_>>()
                    })
                    .filter(|g| g.len() >= 2)
                    .collect()
            };
            let (tg, bg) = (part(0.0, yf), part(yf, h as f32));
            return if s.rotate_quarters % 4 == 1 {
                vec![(top, Some(0), tz, tg), (bottom, Some(1), bz, bg)]
            } else {
                vec![(bottom, Some(0), bz, bg), (top, Some(1), tz, tg)]
            };
        }
    }

    let mut cut_at = None;
    // tangent of the lean of a manual cut line (None: straight cut)
    let mut slant: Option<f32> = None;
    if s.split != SplitMode::Off {
        // a line the user dragged on the original wins over the automatic cut (also on sheets turned by a quarter: the cut is then horizontal)
        let manual = s
            .sheet_split_frac
            .filter(|f| f.is_finite() && *f > 0.0 && *f < 1.0)
            .and_then(|f| match s.rotate_quarters % 4 {
                0 => Some(f),
                2 => Some(1.0 - f),
                _ => None,
            });
        let cut = match s.split {
            _ if manual.is_some() => {
                manual.map(|f| cut_coordinate(f, true, rgb.width(), turned).round() as u32)
            }
            SplitMode::Middle => (rgb.width() as f32 >= 1.15 * rgb.height() as f32).then(|| {
                // the middle, nudged into the gutter when one lies close by: a spread whose spine
                // is a little off-centre would otherwise lose the beginnings of the right page's lines
                let mid = rgb.width() / 2;
                match auto_gutter(&rgb, s) {
                    Some(x) if x.abs_diff(mid) as f32 <= 0.10 * rgb.width() as f32 => x,
                    _ => mid,
                }
            }),
            _ => auto_gutter(&rgb, s),
        };
        cut_at = cut.filter(|&x| x > 0 && x < rgb.width());
        if manual.is_some() && s.sheet_split_angle_deg.abs() >= 0.05 {
            slant = Some(s.sheet_split_angle_deg.to_radians().tan());
        }
    }
    match cut_at {
        Some(x) if slant.is_some() => {
            let t = slant.unwrap_or(0.0);
            let (w, h) = (rgb.width(), rgb.height());
            let fill = transform::estimate_background(&rgb);
            // x of the cut line at row y: leans clockwise, so the top is further right for a
            // positive angle
            let line = |y: f32| x as f32 + (h as f32 / 2.0 - y) * t;
            let reach = (h as f32 / 2.0 * t.abs()).ceil() as u32;
            let x_hi = (x + reach).min(w);
            let x_lo = x.saturating_sub(reach);
            let mut l = imageops::crop_imm(&rgb, 0, 0, x_hi, h).to_image();
            for (px, py, p) in l.enumerate_pixels_mut() {
                if px as f32 + 0.5 > line(py as f32 + 0.5) {
                    *p = fill;
                }
            }
            let mut r = imageops::crop_imm(&rgb, x_lo, 0, w - x_lo, h).to_image();
            for (px, py, p) in r.enumerate_pixels_mut() {
                if ((px + x_lo) as f32 + 0.5) < line(py as f32 + 0.5) {
                    *p = fill;
                }
            }
            let clip = |z: &[f32; 5], x0: f32, x1: f32| {
                let (a, b) = (z[0].max(x0), (z[0] + z[2]).min(x1));
                (b > a).then_some([a - x0, z[1], b - a, z[3], z[4]])
            };
            let lz = zones
                .iter()
                .filter_map(|z| clip(z, 0.0, x_hi as f32))
                .collect();
            let rz = zones
                .iter()
                .filter_map(|z| clip(z, x_lo as f32, w as f32))
                .collect();
            // a guide point belongs to the page on whose side of the slanted line it lies
            let part = |left: bool| -> Guides {
                let x0 = if left { 0.0 } else { x_lo as f32 };
                guides
                    .iter()
                    .map(|g| {
                        g.iter()
                            .filter(|p| (p.0 < line(p.1)) == left)
                            .map(|p| (p.0 - x0, p.1))
                            .collect::<Vec<_>>()
                    })
                    .filter(|g| g.len() >= 2)
                    .collect()
            };
            vec![(l, Some(0), lz, part(true)), (r, Some(1), rz, part(false))]
        }
        Some(x) => {
            let l = imageops::crop_imm(&rgb, 0, 0, x, rgb.height()).to_image();
            let r = imageops::crop_imm(&rgb, x, 0, rgb.width() - x, rgb.height()).to_image();
            let clip = |z: &[f32; 5], x0: f32, x1: f32| {
                let (a, b) = (z[0].max(x0), (z[0] + z[2]).min(x1));
                (b > a).then_some([a - x0, z[1], b - a, z[3], z[4]])
            };
            let xf = x as f32;
            let lz = zones.iter().filter_map(|z| clip(z, 0.0, xf)).collect();
            let rz = zones
                .iter()
                .filter_map(|z| clip(z, xf, rgb.width() as f32))
                .collect();
            // keep the points that fall on each half (a guide needs two of them)
            let part = |x0: f32, x1: f32| -> Guides {
                guides
                    .iter()
                    .map(|g| {
                        g.iter()
                            .filter(|p| p.0 >= x0 && p.0 < x1)
                            .map(|p| (p.0 - x0, p.1))
                            .collect::<Vec<_>>()
                    })
                    .filter(|g| g.len() >= 2)
                    .collect()
            };
            let (lg, rg) = (part(0.0, xf), part(xf, rgb.width() as f32));
            vec![(l, Some(0), lz, lg), (r, Some(1), rz, rg)]
        }
        None => vec![(rgb, None, zones, guides)],
    }
}

/// Run the whole pipeline on one scanned sheet. A two-page spread yields two pages.
/// The sheet with its hand-drawn erase zones painted over (borrowed when there are none).
fn erase_on_sheet<'a>(src: &'a DynamicImage, s: &Settings) -> std::borrow::Cow<'a, DynamicImage> {
    if s.sheet_erase_zones.is_empty() && s.sheet_work_mm.is_none() {
        return std::borrow::Cow::Borrowed(src);
    }
    let mut rgb = src.to_rgb8();
    let paper = transform::estimate_background(&rgb);
    let mut zones = s.sheet_erase_zones.clone();
    if let Some(w) = s.sheet_work_mm {
        zones.extend(outside_work_area(w, rgb.width(), rgb.height(), s.dpi));
    }
    cleanup::erase_zones(&mut rgb, s.dpi, &zones, paper);
    std::borrow::Cow::Owned(DynamicImage::ImageRgb8(rgb))
}

/// The four strips of a `w` x `h` px sheet that lie outside the working rectangle `work`
/// (x, y, w, h in mm), as erase zones in mm. A rectangle that does not overlap the sheet leaves the
/// whole sheet erased, so a nonsensical one is ignored instead (no zones).
fn outside_work_area(work: [f32; 4], w: u32, h: u32, dpi: u32) -> Vec<[f32; 4]> {
    let mm = 25.4 / dpi.max(1) as f32;
    let (sw, sh) = (w as f32 * mm, h as f32 * mm);
    let x0 = work[0].clamp(0.0, sw);
    let y0 = work[1].clamp(0.0, sh);
    let x1 = (work[0] + work[2]).clamp(0.0, sw);
    let y1 = (work[1] + work[3]).clamp(0.0, sh);
    if !(work.iter().all(|v| v.is_finite())) || x1 - x0 < 1.0 || y1 - y0 < 1.0 {
        return Vec::new();
    }
    let mut z = Vec::new();
    if y0 > 0.0 {
        z.push([0.0, 0.0, sw, y0]);
    }
    if y1 < sh {
        z.push([0.0, y1, sw, sh - y1]);
    }
    if x0 > 0.0 {
        z.push([0.0, y0, x0, y1 - y0]);
    }
    if x1 < sw {
        z.push([x1, y0, sw - x1, y1 - y0]);
    }
    z
}

/// With `smooth_glyphs`: the scan enlarged by smooth interpolation and the settings for it
/// (dpi times the factor). `None` when it does not apply.
fn smoothed(src: &DynamicImage, s: &Settings) -> Option<(DynamicImage, Settings)> {
    let k = s.smooth_glyphs as u32;
    if k < 2
        || !matches!(
            s.mode,
            OutputMode::BlackWhite | OutputMode::Mixed | OutputMode::Hybrid
        )
        || s.dpi * k > 1200
        || (src.width() as u64 * src.height() as u64).saturating_mul((k * k) as u64) > 150_000_000
    {
        return None;
    }
    let big = src.resize_exact(
        src.width() * k,
        src.height() * k,
        image::imageops::FilterType::CatmullRom,
    );
    let mut s2 = s.clone();
    s2.dpi *= k;
    s2.smooth_glyphs = 0;
    for p in s2.part_settings.iter_mut().flatten() {
        p.dpi *= k;
        p.smooth_glyphs = 0;
    }
    Some((big, s2))
}

/// The settings that apply to one half of a cut sheet: its own when it has them, else the sheet's.
fn for_part(s: &Settings, idx: Option<u8>) -> &Settings {
    // a sheet that is not cut has one page: it takes the settings of the first
    s.part_settings
        .get(idx.unwrap_or(0) as usize)
        .and_then(|p| p.as_deref())
        .unwrap_or(s)
}

pub fn process_page(src: &DynamicImage, s: &Settings) -> Vec<Page> {
    let s = &s.sanitized();
    if let Some((big, s2)) = smoothed(src, s) {
        return process_page(&big, &s2);
    }
    let src = &*erase_on_sheet(src, s);
    split_sheet(src, s)
        .into_iter()
        .map(|(img, idx, zones, guides)| {
            let sp = for_part(s, idx);
            {
                let pr = crate::stage("page/prepare", || prepare(img, sp, zones, guides));
                crate::stage("page/render", || render(pr, idx, sp))
            }
        })
        .collect()
}

/// Size in millimetres (content + margins) of every page the sheet yields, or `None`
/// for a blank page. Used to make all pages of a book the same size without keeping
/// them in memory: measure first, render second.
pub fn measure_page(src: &DynamicImage, s: &Settings) -> Vec<Option<(f32, f32)>> {
    let s = &s.sanitized();
    if let Some((big, s2)) = smoothed(src, s) {
        return measure_page(&big, &s2);
    }
    let src = &*erase_on_sheet(src, s);
    split_sheet(src, s)
        .into_iter()
        .map(|(img, idx, zones, guides)| {
            let s = for_part(s, idx);
            let p = prepare(img, s, zones, guides);
            p.content.map(|r| {
                let [ml, mt, mr, mb] = s.margins_mm;
                let mm = |px: u32| px as f32 * 25.4 / s.dpi as f32;
                (mm(r.w) + ml + mr, mm(r.h) + mt + mb)
            })
        })
        .collect()
}

/// A deskewed (and optionally dewarped) page plus where its content is.
struct Prepared {
    img: RgbImage,
    /// Paper colour estimate.
    bg: Rgb<u8>,
    skew_deg: f32,
    /// Content box in `img` coordinates, after the per-page adjustment.
    content: Option<Rect>,
    /// Hand-marked picture zones (x, y, w, h) in `img` pixels: typed ones and mouse-drawn ones.
    pictures: Vec<[f32; 4]>,
    /// Rectangles in `img` pixels where the automatic picture detector is overruled.
    vetoes: Vec<[f32; 4]>,
}

fn prepare(
    mut img: RgbImage,
    s: &Settings,
    mut pictures: Vec<[f32; 5]>,
    mut guides: Guides,
) -> Prepared {
    // --- keystone of this page (before anything else looks at it) ------------
    if s.page_keystone.iter().any(|k| k.abs() >= 0.05) {
        // the guide lines and the corners of the hand-marked zones are carried along with the
        // picture, so they stay where they were drawn
        let n = guides.len();
        let mut follow: Vec<Vec<(f32, f32)>> = guides.clone();
        for z in &pictures {
            let (x, y, w, h) = (z[0], z[1], z[2], z[3]);
            follow.push(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)]);
        }
        if let Some(flat) = crate::stage("page/keystone", || {
            crate::perspective::keystone(&img, s.page_keystone[0], s.page_keystone[1], &mut follow)
        }) {
            img = flat;
            guides = follow[..n].to_vec();
            for (z, c) in pictures.iter_mut().zip(&follow[n..]) {
                let xs = c.iter().map(|p| p.0);
                let ys = c.iter().map(|p| p.1);
                let (x0, x1) = (
                    xs.clone().fold(f32::MAX, f32::min),
                    xs.fold(f32::MIN, f32::max),
                );
                let (y0, y1) = (
                    ys.clone().fold(f32::MAX, f32::min),
                    ys.fold(f32::MIN, f32::max),
                );
                if x0.is_finite() && x1.is_finite() && y0.is_finite() && y1.is_finite() {
                    *z = [x0, y0, x1 - x0, y1 - y0, z[4]];
                } else {
                    z[2] = 0.0;
                    z[3] = 0.0;
                }
            }
        }
    }
    // --- clean-up: fixes that make every later stage's job easier ----------
    if s.auto_invert {
        crate::stage("clean-up/invert-check", || {
            cleanup::invert_if_negative(&mut img)
        });
    }
    if s.auto_levels {
        crate::stage("clean-up/auto-levels", || cleanup::auto_levels(&mut img));
    }
    if s.dropout != Dropout::Off {
        let paper = transform::estimate_background(&img);
        cleanup::dropout(&mut img, s.dropout, paper);
    }
    if s.descreen {
        cleanup::descreen(&mut img, s.dpi);
    }
    if s.fold_shadow {
        crate::stage("clean-up/fold-shadow", || {
            cleanup::flatten_fold_shadow(&mut img)
        });
    }
    if s.show_through {
        let paper = transform::estimate_background(&img);
        img = cleanup::show_through(&img, s.dpi, paper);
    }
    if !s.erase_zones.is_empty() {
        let paper = s
            .fill_color
            .map(Rgb)
            .unwrap_or_else(|| transform::estimate_background(&img));
        cleanup::erase_zones(&mut img, s.dpi, &s.erase_zones, paper);
    }
    if s.punch_holes {
        cleanup::remove_punch_holes(&mut img, s.dpi);
    }
    if s.fingers {
        let paper = transform::estimate_background(&img);
        crate::stage("clean-up/fingers", || {
            cleanup::remove_fingers(&mut img, s.dpi, paper)
        });
    }
    let bg = crate::stage("clean-up/background", || {
        transform::estimate_background(&img)
    });
    let mut skew_deg = 0.0;

    // --- deskew ---------------------------------------------------------
    let angle = match s.manual_skew_deg {
        Some(deg) => Some(deg.to_radians()),
        None if s.deskew => {
            let gray = crate::stage("deskew/grayscale", || transform::gray_of(&img));
            // the ink map and the picture search read the same grey image and do not depend
            // on each other: they run side by side
            let (mut a, zones) = rayon::join(
                || crate::stage("deskew/analyse", || analyse(&gray, s.dpi)),
                || {
                    crate::stage("deskew/pictures", || {
                        pictures::detect(&gray, s.dpi, s.picture_sensitivity)
                    })
                },
            );
            // Photographs have no text lines: their edges and tones would steer the estimate
            // (a mounted photo on a straight page came out rotated by 4°). Judge the skew
            // from what is left outside the picture zones.
            let f = a.factor.max(1);
            for z in zones {
                let pad = (z.rect.w.min(z.rect.h) / 25).max(f);
                let x0 = z.rect.x.saturating_sub(pad) / f;
                let y0 = z.rect.y.saturating_sub(pad) / f;
                let x1 = ((z.rect.x + z.rect.w + pad) / f + 1).min(a.ink.w);
                let y1 = ((z.rect.y + z.rect.h + pad) / f + 1).min(a.ink.h);
                for y in y0..y1 {
                    for x in x0..x1 {
                        a.ink.data[(y * a.ink.w + x) as usize] = 0;
                    }
                }
            }
            crate::stage("deskew/detect", || {
                deskew::detect_skew(&a.ink, s.max_skew_deg)
            })
        }
        None => None,
    };
    if let Some(a) = angle {
        // (an image too large to turn is left as it is, and nothing records a skew correction)
        if a.abs() > 0.05f32.to_radians() && transform::rotation_fits(img.width(), img.height(), a)
        {
            let (w, h) = img.dimensions();
            img = crate::stage("deskew/rotate", || transform::rotate_cw(&img, a, bg));
            skew_deg = a.to_degrees();
            // follow the zones through the rotation (bounding box of the rotated corners)
            let (sn, cs) = (a.sin(), a.cos());
            let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
            let (ncx, ncy) = (img.width() as f32 / 2.0, img.height() as f32 / 2.0);
            for z in pictures.iter_mut() {
                let pts = [
                    (z[0], z[1]),
                    (z[0] + z[2], z[1]),
                    (z[0], z[1] + z[3]),
                    (z[0] + z[2], z[1] + z[3]),
                ]
                .map(|(x, y)| {
                    let (dx, dy) = (x - cx, y - cy);
                    (ncx + dx * cs - dy * sn, ncy + dx * sn + dy * cs)
                });
                let x0 = pts.iter().map(|p| p.0).fold(f32::MAX, f32::min);
                let x1 = pts.iter().map(|p| p.0).fold(f32::MIN, f32::max);
                let y0 = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min);
                let y1 = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max);
                *z = [x0, y0, x1 - x0, y1 - y0, z[4]];
            }
            for p in guides.iter_mut().flat_map(|g| g.iter_mut()) {
                let (dx, dy) = (p.0 - cx, p.1 - cy);
                *p = (ncx + dx * cs - dy * sn, ncy + dx * sn + dy * cs);
            }
        }
    }

    // grey picture and ink map of the page as it stands, valid only while `img` is untouched
    let mut same_view: Option<(GrayImage, Analysis)> = None;
    // --- upside down? --------------------------------------------------------
    // a page photographed or scanned the wrong way up: more ink below the x-height core of its
    // text lines than above it. Only for a sheet nobody turned by hand, and only on a clear
    // verdict (see orient::is_upside_down).
    if s.auto_orient && s.rotate_quarters.is_multiple_of(4) && !s.sheet_orient_locked {
        let g = transform::gray_of(&img);
        let a = crate::stage("page/upside-down", || analyse(&g, s.dpi));
        let upside_down = orient::is_upside_down(&a.ink, a.dpi);
        if !upside_down {
            // kept for the content step when nothing changes the picture before it
            same_view = Some((g, a));
        }
        if upside_down {
            let (w, h) = (img.width() as f32, img.height() as f32);
            for z in pictures.iter_mut() {
                *z = [w - z[0] - z[2], h - z[1] - z[3], z[2], z[3], z[4]];
            }
            for p in guides.iter_mut().flat_map(|g| g.iter_mut()) {
                *p = (w - p.0, h - p.1);
            }
            img = transform::rot90(&img, 2);
        }
    }

    // --- dewarp -----------------------------------------------------------
    // typed guides are fractions of the deskewed page, drawn ones follow the sheet to here
    let (iw, ih) = (img.width().max(1) as f32, img.height().max(1) as f32);
    let mut all: Guides = s.dewarp_guides.clone();
    all.extend(guides.iter().map(|g| {
        g.iter()
            .map(|p| ((p.0 / iw).clamp(0.0, 1.0), (p.1 / ih).clamp(0.0, 1.0)))
            .collect()
    }));
    // unusable guides (straight, too short, junk) leave the automatic estimate in charge
    let mut guided = false;
    if !all.is_empty() {
        if let Some(flat) = dewarp::dewarp_guides(&img, &all, bg) {
            img = flat;
            guided = true;
            same_view = None;
        }
    }
    if !guided && s.dewarp {
        if let Some(flat) = dewarp::dewarp(&img, s.dpi, bg) {
            img = flat;
            same_view = None;
        }
    }

    if s.dewarp_margin {
        if let Some(flat) = crate::stage("clean-up/margin-dewarp", || {
            dewarp::straighten_margins(&img, s.dpi, bg)
        }) {
            img = flat;
            same_view = None;
        }
    }

    // photographed pages: what the levelled page still shows of the table or bag around it
    // is painted over (it would count as print for the content box, layout and OCR)
    if s.trim_background {
        let paper = transform::estimate_background(&img);
        crate::stage("clean-up/trim", || {
            cleanup::trim_to_paper(&mut img, s.dpi, paper)
        });
        same_view = None;
    }

    // --- content ----------------------------------------------------------
    let (gray_full, mut a) = match same_view.take() {
        Some(v) => v,
        None => {
            let g = crate::stage("content/grayscale", || transform::gray_of(&img));
            let a = crate::stage("content/analyse", || analyse(&g, s.dpi));
            (g, a)
        }
    };
    let mut found = crate::stage("content/detect", || content::detect_content(&a.ink, a.dpi));
    if found.is_none() {
        // a page that looks blank may carry very faint writing: look again with a gentler test
        let small = transform::downscale_gray(&gray_full, a.factor);
        let faint = faint_ink(&small);
        if let Some(r) = content::detect_content(&faint, a.dpi) {
            a.ink = faint;
            found = Some(r);
        }
    }
    let content = found.map(|r| {
        // back to full resolution, grown by the analysis step so no ink is shaved
        let f = a.factor;
        let (x0, y0) = ((r.x * f).saturating_sub(f), (r.y * f).saturating_sub(f));
        let (x1, y1) = (
            ((r.x + r.w) * f + f).min(img.width()),
            ((r.y + r.h) * f + f).min(img.height()),
        );
        let mut rect = Rect {
            x: x0,
            y: y0,
            w: x1.saturating_sub(x0).max(1),
            h: y1.saturating_sub(y0).max(1),
        };
        // per-page manual correction
        let [al, at, ar, ab] = s
            .content_adjust_mm
            .map(|mm| (mm / 25.4 * s.dpi as f32).round() as i64);
        let nx0 = (rect.x as i64 - al).clamp(0, img.width() as i64 - 1);
        let ny0 = (rect.y as i64 - at).clamp(0, img.height() as i64 - 1);
        let nx1 = ((rect.x + rect.w) as i64 + ar).clamp(nx0 + 1, img.width() as i64);
        let ny1 = ((rect.y + rect.h) as i64 + ab).clamp(ny0 + 1, img.height() as i64);
        rect = Rect {
            x: nx0 as u32,
            y: ny0 as u32,
            w: (nx1 - nx0) as u32,
            h: (ny1 - ny0) as u32,
        };
        rect
    });
    // typed zones are in millimetres of the deskewed page
    let mm_px = |mm: f32| mm / 25.4 * s.dpi as f32;
    let (mut hand, mut vetoes) = (Vec::new(), Vec::new());
    for z in &pictures {
        let r = [z[0], z[1], z[2], z[3]];
        if z[4] > 0.5 {
            vetoes.push(r);
        } else {
            hand.push(r);
        }
    }
    let typed = |v: &[[f32; 4]]| -> Vec<[f32; 4]> {
        v.iter()
            .map(|z| [mm_px(z[0]), mm_px(z[1]), mm_px(z[2]), mm_px(z[3])])
            .collect()
    };
    hand.extend(typed(&s.picture_zones));
    vetoes.extend(typed(&s.no_picture_zones));
    Prepared {
        img,
        bg,
        skew_deg,
        content,
        pictures: hand,
        vetoes,
    }
}

/// Where the content window lands on the output canvas (all in source pixels).
struct Layout {
    /// Canvas size.
    cw: u32,
    ch: u32,
    /// Source-pixel position of the canvas's top-left corner.
    cx: i64,
    cy: i64,
}

fn layout(r: Rect, s: &Settings) -> Layout {
    let [ml, mt, mr, mb] = s.margins_mm.map(|m| mm_to_px(m, s.dpi));
    let (inner_w, inner_h) = (r.w + ml + mr, r.h + mt + mb);
    let (mut cw, mut ch) = (inner_w, inner_h);
    if let Some((pw, ph)) = s.page_size_mm {
        // ceil with a tiny tolerance: a size measured in mm must come back as the same pixels
        let px = |mm: f32| ((mm as f64 / 25.4 * s.dpi as f64) - 0.01).ceil().max(0.0) as u32;
        cw = cw.max(px(pw));
        ch = ch.max(px(ph));
    }
    let (extra_w, extra_h) = (cw - inner_w, ch - inner_h);
    let dx = match s.align.0 {
        HAlign::Left => 0,
        HAlign::Center => extra_w / 2,
        HAlign::Right => extra_w,
    };
    let dy = match s.align.1 {
        VAlign::Top => 0,
        VAlign::Center => extra_h / 2,
        VAlign::Bottom => extra_h,
    };
    Layout {
        cw,
        ch,
        cx: r.x as i64 - ml as i64 - dx as i64,
        cy: r.y as i64 - mt as i64 - dy as i64,
    }
}

/// Scale a 1-bit image by `f` (< 1) the way a scanner driver would: average, then re-threshold.
fn scale_bw(b: &BitImage, nw: u32, nh: u32) -> BitImage {
    let g = imageops::resize(
        &b.to_gray(),
        nw.max(1),
        nh.max(1),
        imageops::FilterType::Triangle,
    );
    // a 1-px rule or hairline serif averages to well above mid-grey when shrunk: threshold at
    // 200 so that anything with a quarter of its coverage left is still ink
    binarize::global(&g, 200)
}

/// Paper left at each side when content is fitted to the page width/height.
pub const FIT_MARGIN_PX: u32 = 8;

/// Scale the deskewed page so its content box fills the fixed page (see `Settings::fit_width`).
/// Returns the page unchanged when nothing applies. The configured margins are replaced by
/// `FIT_MARGIN_PX` on the fitted axes.
fn fit_to_page(p: Prepared, s: &Settings) -> (Prepared, Option<Settings>) {
    let (Some((pw, ph)), Some(r)) = (s.page_size_mm, p.content) else {
        return (p, None);
    };
    if !(s.fit_width || s.fit_height) || r.w == 0 || r.h == 0 {
        return (p, None);
    }
    let px = |mm: f32| ((mm as f64 / 25.4 * s.dpi as f64) - 0.01).ceil().max(0.0) as f32;
    let m = 2.0 * FIT_MARGIN_PX as f32;
    let kw = (px(pw) - m).max(1.0) / r.w as f32;
    let kh = (px(ph) - m).max(1.0) / r.h as f32;
    let k = match (s.fit_width, s.fit_height) {
        (true, true) => kw.min(kh),
        (true, false) => kw,
        _ => kh,
    }
    .clamp(0.1, 8.0);
    if (k - 1.0).abs() < 0.002 {
        return (p, None);
    }
    let (nw, nh) = (
        ((p.img.width() as f32 * k).round() as u32).max(1),
        ((p.img.height() as f32 * k).round() as u32).max(1),
    );
    let img = crate::stage("fit/resize", || transform::resize_triangle(&p.img, nw, nh));
    let sc = |v: u32| (v as f32 * k).round() as u32;
    let content = Some(Rect {
        x: sc(r.x),
        y: sc(r.y),
        w: sc(r.w).max(1),
        h: sc(r.h).max(1),
    });
    let pictures = p.pictures.iter().map(|z| z.map(|v| v * k)).collect();
    let vetoes = p.vetoes.iter().map(|z| z.map(|v| v * k)).collect();
    let mut s2 = s.clone();
    // content already fills the fitted axis: only the 8 px margin remains around it
    if s.fit_width {
        s2.margins_mm[0] = 0.0;
        s2.margins_mm[2] = 0.0;
    }
    if s.fit_height {
        s2.margins_mm[1] = 0.0;
        s2.margins_mm[3] = 0.0;
    }
    s2.fit_width = false;
    s2.fit_height = false;
    (
        Prepared {
            img,
            content,
            pictures,
            vetoes,
            ..p
        },
        Some(s2),
    )
}

fn render(p: Prepared, split_index: Option<u8>, s: &Settings) -> Page {
    let (p, fitted) = fit_to_page(p, s);
    let s = fitted.as_ref().unwrap_or(s);
    let Prepared {
        img,
        bg,
        skew_deg,
        content,
        pictures,
        vetoes,
    } = p;
    let blank = content.is_none();
    // Output resolution: only ever *down*-sampled.
    let (out_dpi, f) = match s.output_dpi {
        Some(o) if o < s.dpi => (o, o as f32 / s.dpi as f32),
        _ => (s.dpi, 1.0),
    };
    let scaled = |v: u32| {
        if f == 1.0 {
            v
        } else {
            ((v as f32 * f).round() as u32).max(1)
        }
    };
    let paper = if s.remove_bg
        || matches!(
            s.mode,
            OutputMode::Gray | OutputMode::BlackWhite | OutputMode::Mixed
        ) {
        Rgb([255, 255, 255])
    } else {
        bg
    };

    // Window taken from the scan: the content box plus a hair of safety. Everything
    // else — margins, scanner bed, edge shadows — becomes paper.
    let pad = (s.dpi / 100).max(2) as i64;
    // A blank sheet with a fixed page size becomes an empty page of exactly that size (so a PDF
    // keeps uniform pages); without one it stays the whole scan, as before.
    let blank_canvas = blank && s.page_size_mm.is_some();
    let (lay, win) = match content {
        None if blank_canvas => (
            layout(
                Rect {
                    x: 0,
                    y: 0,
                    w: 0,
                    h: 0,
                },
                s,
            ),
            (0i64, 0i64, 0u32, 0u32),
        ),
        None => (
            Layout {
                cw: img.width(),
                ch: img.height(),
                cx: 0,
                cy: 0,
            },
            (0i64, 0i64, img.width(), img.height()),
        ),
        Some(r) => (
            layout(r, s),
            (
                r.x as i64 - pad,
                r.y as i64 - pad,
                r.w + 2 * pad as u32,
                r.h + 2 * pad as u32,
            ),
        ),
    };
    let (cw, ch) = (scaled(lay.cw), scaled(lay.ch));
    let (wx_out, wy_out) = (
        ((win.0 - lay.cx) as f32 * f).round() as i64,
        ((win.1 - lay.cy) as f32 * f).round() as i64,
    );
    let (ww_out, wh_out) = (scaled(win.2), scaled(win.3));

    // 1-bit ink layer for BW / Mixed / Hybrid: binarise the WHOLE deskewed scan first,
    // then cut (a window thresholded on a flat canvas gets a black frame on uneven paper).
    let wants_mask = matches!(
        s.mode,
        OutputMode::BlackWhite | OutputMode::Mixed | OutputMode::Hybrid
    );
    let mask: Option<BitImage> = wants_mask.then(|| {
        let g = transform::gray_of(&img);
        let mut bw = crate::stage("output/binarize", || {
            binarize::threshold(&g, s.threshold, (s.dpi / 3) | 1, s.sauvola_k)
        });
        if s.despeckle {
            let min_px =
                ((s.dpi as f32 / 300.0).powi(2) * 6.0 * s.despeckle_strength).round() as u32;
            bw.despeckle(min_px.max(2));
        }
        if s.remove_lines {
            cleanup::remove_lines(&mut bw, s.dpi);
        }
        let mut canvas = BitImage::new(cw, ch);
        if blank_canvas {
            return canvas; // empty page of the requested size
        }
        if blank {
            return if f == 1.0 { bw } else { scale_bw(&bw, cw, ch) };
        }
        let mut window = BitImage::new(win.2, win.3);
        window.paste_region(&bw, (win.0, win.1, win.2, win.3), (0, 0));
        let window = if f == 1.0 {
            window
        } else {
            scale_bw(&window, ww_out, wh_out)
        };
        canvas.paste_region(&window, (0, 0, window.w, window.h), (wx_out, wy_out));
        canvas
    });

    // Colour/gray window (also the source of picture patches and the hybrid background).
    let wants_colour = !matches!(s.mode, OutputMode::BlackWhite);
    let canvas_rgb: Option<RgbImage> = wants_colour.then(|| {
        crate::stage("output/colour-window", || {
            if blank_canvas {
                return RgbImage::from_pixel(cw, ch, paper);
            }
            // the strip beyond the scan's edge is paper, not (possibly tinted) page colour
            let mut window = transform::crop_pad(&img, win.0, win.1, win.2, win.3, paper);
            if (s.normalize_bg || s.remove_bg) && window.width() > 8 && window.height() > 8 {
                let target = if s.mode == OutputMode::Gray || s.remove_bg {
                    Rgb([255, 255, 255])
                } else {
                    bg
                };
                window = crate::stage("output/normalize", || {
                    transform::normalize_background(&window, s.dpi, target)
                });
                if s.remove_bg {
                    cleanup::whiten_paper(&mut window);
                }
            }
            if s.denoise > 0.0 {
                window = crate::stage("output/denoise", || {
                    cleanup::denoise(&window, s.dpi, s.denoise)
                });
            }
            if s.deblur > 0.0 {
                window = crate::stage("output/deblur", || {
                    cleanup::deblur(&window, s.dpi, s.deblur)
                });
            }
            if s.sharpen > 0.0 {
                window = crate::stage("output/sharpen", || {
                    cleanup::sharpen(&window, s.dpi, s.sharpen)
                });
            }
            if f != 1.0 {
                window = crate::stage("output/resize", || {
                    transform::resize_triangle(&window, ww_out, wh_out)
                });
            }
            let mut canvas = RgbImage::from_pixel(cw, ch, paper);
            imageops::replace(&mut canvas, &window, wx_out, wy_out);
            canvas
        })
    });

    let (image, layers) = match s.mode {
        OutputMode::BlackWhite => (PageImage::Bw(mask.expect("mask")), None),
        OutputMode::Color => (PageImage::Rgb(canvas_rgb.expect("rgb")), None),
        OutputMode::Gray => (
            PageImage::Gray(transform::gray_of(&canvas_rgb.expect("rgb"))),
            None,
        ),
        OutputMode::Mixed | OutputMode::Hybrid => {
            let (rgb, mut mask) = (canvas_rgb.expect("rgb"), mask.expect("mask"));
            if blank {
                (PageImage::Bw(mask), None)
            } else {
                let gray = transform::gray_of(&rgb);
                let mut zones = if s.auto_pictures {
                    pictures::detect(&gray, out_dpi, s.picture_sensitivity)
                } else {
                    Vec::new()
                };
                // Rectangles that overrule the detector: cut out of what it found (hand-marked
                // pictures, added next, are not touched).
                let cut: Vec<Rect> = vetoes
                    .iter()
                    .filter_map(|z| {
                        let to = |v: f32, o: i64| ((v - o as f32) * f).round() as i64;
                        let x0 = to(z[0], lay.cx).max(0);
                        let y0 = to(z[1], lay.cy).max(0);
                        let x1 = to(z[0] + z[2], lay.cx).min(cw as i64);
                        let y1 = to(z[1] + z[3], lay.cy).min(ch as i64);
                        (x1 > x0 && y1 > y0).then_some(Rect {
                            x: x0 as u32,
                            y: y0 as u32,
                            w: (x1 - x0) as u32,
                            h: (y1 - y0) as u32,
                        })
                    })
                    .collect();
                if !cut.is_empty() {
                    zones = pictures::subtract(zones, &cut, (out_dpi / 12).max(4));
                }
                // Hand-marked pictures: pixels of the deskewed page -> canvas pixels.
                for z in &pictures {
                    let to = |v: f32, o: i64| ((v - o as f32) * f).round() as i64;
                    let x0 = to(z[0], lay.cx).max(0);
                    let y0 = to(z[1], lay.cy).max(0);
                    let x1 = to(z[0] + z[2], lay.cx).min(cw as i64);
                    let y1 = to(z[1] + z[3], lay.cy).min(ch as i64);
                    if x1 > x0 && y1 > y0 {
                        zones.push(pictures::Zone {
                            rect: Rect {
                                x: x0 as u32,
                                y: y0 as u32,
                                w: (x1 - x0) as u32,
                                h: (y1 - y0) as u32,
                            },
                        });
                    }
                }
                let mut patches = Vec::new();
                for z in &zones {
                    let r = z.rect;
                    patches.push(Patch {
                        x: r.x,
                        y: r.y,
                        img: imageops::crop_imm(&rgb, r.x, r.y, r.w, r.h).to_image(),
                    });
                    for y in r.y..(r.y + r.h).min(mask.h) {
                        for x in r.x..(r.x + r.w).min(mask.w) {
                            mask.set(x, y, false); // the picture patch already shows these pixels
                        }
                    }
                }
                if s.mode == OutputMode::Mixed {
                    if patches.is_empty() {
                        (PageImage::Bw(mask), None)
                    } else {
                        let l = Layers {
                            mask,
                            fg: [0, 0, 0],
                            bg: None,
                            patches,
                        };
                        (PageImage::Rgb(l.compose()), Some(l))
                    }
                } else {
                    let fg = layers::ink_colour(&rgb, &mask);
                    let down = (out_dpi / s.hybrid_bg_dpi.max(1)).max(1);
                    let bg_img = layers::build_background(&rgb, &layers::dilate(&mask), down);
                    let l = Layers {
                        mask,
                        fg,
                        bg: Some(layers::Background {
                            img: bg_img,
                            dpi: out_dpi / down,
                        }),
                        patches,
                    };
                    (PageImage::Rgb(l.compose()), Some(l))
                }
            }
        }
    };
    let content_box = content.map(|r| {
        let px = |v: i64| ((v as f32) * f).round().max(0.0) as u32;
        [
            px(r.x as i64 - lay.cx),
            px(r.y as i64 - lay.cy),
            px(r.w as i64).max(1),
            px(r.h as i64).max(1),
        ]
    });
    Page {
        image,
        dpi: out_dpi,
        skew_deg,
        blank,
        split_index,
        content_box,
        layers,
    }
}

#[cfg(test)]
pub(crate) mod testutil {
    use image::{GrayImage, Luma, RgbImage};

    /// Fake "text page": dark word-blocks of irregular width on paper, ragged
    /// like real text (deterministic LCG), so columns do not line up.
    pub fn text_page(w: u32, h: u32, x0: u32, x1: u32) -> GrayImage {
        let mut g = GrayImage::from_pixel(w, h, Luma([235]));
        let mut seed: u32 = 12345;
        let mut rnd = move |m: u32| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 16) % m
        };
        let mut y = h / 8;
        while y + 20 < h * 7 / 8 {
            let mut x = x0 + rnd(6);
            loop {
                let bw = 14 + rnd(40);
                if x + bw >= x1 {
                    break;
                }
                for yy in y..y + 14 {
                    for xx in x..x + bw {
                        g.put_pixel(xx, yy, Luma([30]));
                    }
                }
                x += bw + 8 + rnd(10);
            }
            y += 34;
        }
        g
    }

    pub fn to_rgb(g: &GrayImage) -> RgbImage {
        image::DynamicImage::ImageLuma8(g.clone()).to_rgb8()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn auto_sheet_turn_levels_each_sheet_but_leaves_a_manual_turn_alone() {
        let mut flat = RgbImage::from_pixel(1200, 800, Rgb([240, 240, 240]));
        for (x0, x1) in [(100u32, 560u32), (640, 1100)] {
            for y in (100..700).step_by(24) {
                for x in x0..x1 {
                    for dy in 0..8 {
                        if (x / 6) % 4 != 0 {
                            flat.put_pixel(x, y + dy, Rgb([20, 20, 20]));
                        }
                    }
                }
            }
        }
        let img = DynamicImage::ImageRgb8(transform::rotate_cw(
            &flat,
            7f32.to_radians(),
            Rgb([240; 3]),
        ));
        let base = Settings {
            split: SplitMode::Auto,
            auto_sheet_turn: true,
            ..Settings::default()
        };
        // automatic: two pages cut at the gutter, like the manual -7 degrees
        let auto = split_sheet(&img, &base.clone().sanitized());
        assert_eq!(auto.len(), 2);
        let by_hand = split_sheet(
            &img,
            &Settings {
                sheet_turn_deg: -7.0,
                auto_sheet_turn: false,
                ..base.clone()
            }
            .sanitized(),
        );
        assert_eq!(by_hand.len(), 2);
        let diff = auto[0].0.width() as i32 - by_hand[0].0.width() as i32;
        assert!(
            diff.abs() < 30,
            "automatic {} vs by hand {}",
            auto[0].0.width(),
            by_hand[0].0.width()
        );
        // a turn set by hand is not replaced
        let manual = split_sheet(
            &img,
            &Settings {
                sheet_turn_deg: 3.0,
                ..base
            }
            .sanitized(),
        );
        let same = split_sheet(
            &img,
            &Settings {
                sheet_turn_deg: 3.0,
                auto_sheet_turn: false,
                split: SplitMode::Auto,
                ..Settings::default()
            }
            .sanitized(),
        );
        assert_eq!(manual[0].0.dimensions(), same[0].0.dimensions());
    }

    #[test]
    fn the_sheet_turn_is_found_and_levels_the_sheet() {
        let mut flat = RgbImage::from_pixel(1200, 800, Rgb([240, 240, 240]));
        for (x0, x1) in [(100u32, 560u32), (640, 1100)] {
            for y in (100..700).step_by(24) {
                for x in x0..x1 {
                    for dy in 0..8 {
                        if (x / 6) % 4 != 0 {
                            flat.put_pixel(x, y + dy, Rgb([20, 20, 20]));
                        }
                    }
                }
            }
        }
        for deg in [-9.0f32, 4.5, 14.0] {
            let crooked = transform::rotate_cw(&flat, deg.to_radians(), Rgb([240, 240, 240]));
            let img = DynamicImage::ImageRgb8(crooked);
            let found = detect_sheet_turn(&img, &Settings::default()).expect("a turn");
            assert!((found + deg).abs() <= 0.6, "turned {deg}, found {found}");
        }
        // a level sheet and a blank one give nothing
        assert_eq!(
            detect_sheet_turn(&DynamicImage::ImageRgb8(flat), &Settings::default()),
            None
        );
        let blank = DynamicImage::ImageRgb8(RgbImage::from_pixel(600, 400, Rgb([240; 3])));
        assert_eq!(detect_sheet_turn(&blank, &Settings::default()), None);
    }

    #[test]
    fn the_cut_line_follows_the_fine_turn() {
        let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(1200, 800, Rgb([240, 240, 240])));
        let base = Settings {
            split: SplitMode::Auto,
            sheet_split_frac: Some(0.4),
            ..Settings::default()
        };
        // no turn: 40 % of the width, as always
        let plain = split_sheet(&img, &base.clone().sanitized());
        assert_eq!(plain[0].0.width(), 480);
        // turned by 8 degrees: the cut is where the middle of the dragged line has gone
        let s = Settings {
            sheet_turn_deg: 8.0,
            ..base
        }
        .sanitized();
        let rad = 8f32.to_radians();
        let want = turn_point((480.0, 400.0), 1200, 800, rad).0.round() as u32;
        let parts = split_sheet(&img, &s);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].0.width(), want);
        assert_ne!(
            want,
            (0.4 * parts[0].0.width() as f32 + 0.4 * parts[1].0.width() as f32) as u32
        );
    }

    #[test]
    fn middle_cut_moves_into_a_gutter_that_is_a_little_off_centre() {
        // the spine lies at 44 % of the width: lines of the right page start at x = 560
        let mut flat = RgbImage::from_pixel(1200, 800, Rgb([240, 240, 240]));
        for (x0, x1) in [(80u32, 470u32), (560, 1120)] {
            for y in (100..700).step_by(24) {
                for x in x0..x1 {
                    for dy in 0..8 {
                        if (x / 6) % 4 != 0 {
                            flat.put_pixel(x, y + dy, Rgb([20, 20, 20]));
                        }
                    }
                }
            }
        }
        let img = DynamicImage::ImageRgb8(flat);
        let s = Settings {
            split: SplitMode::Middle,
            ..Settings::default()
        }
        .sanitized();
        let parts = split_sheet(&img, &s);
        assert_eq!(parts.len(), 2);
        // the cut falls in the empty strip 470..560, not at 600 (inside the right page's text)
        let w = parts[0].0.width();
        assert!((470..=560).contains(&w), "cut at {w}");
    }

    #[test]
    fn right_to_left_gives_the_right_hand_page_first() {
        // text only on the left half
        let mut flat = RgbImage::from_pixel(800, 400, Rgb([240, 240, 240]));
        for y in (60..340).step_by(20) {
            for x in 60..340 {
                for dy in 0..6 {
                    flat.put_pixel(x, y + dy, Rgb([20, 20, 20]));
                }
            }
        }
        let img = DynamicImage::ImageRgb8(flat);
        let dark = |p: &SheetPart| p.0.pixels().filter(|q| q.0[0] < 100).count();
        let base = Settings {
            split: SplitMode::Middle,
            ..Settings::default()
        };
        let ltr = split_sheet(&img, &base.clone().sanitized());
        assert_eq!(ltr.len(), 2);
        assert!(dark(&ltr[0]) > 1000 && dark(&ltr[1]) == 0);
        let rtl = split_sheet(
            &img,
            &Settings {
                right_to_left: true,
                ..base
            }
            .sanitized(),
        );
        assert!(dark(&rtl[0]) == 0 && dark(&rtl[1]) > 1000);
    }

    #[test]
    fn a_crooked_spread_turned_back_is_cut_at_its_gutter() {
        // two text-like columns with a gutter between them, scanned 6 degrees crooked
        let mut flat = RgbImage::from_pixel(1200, 800, Rgb([240, 240, 240]));
        for (x0, x1) in [(100u32, 560u32), (640, 1100)] {
            for y in (100..700).step_by(24) {
                for x in x0..x1 {
                    for dy in 0..8 {
                        if (x / 6) % 4 != 0 {
                            flat.put_pixel(x, y + dy, Rgb([20, 20, 20]));
                        }
                    }
                }
            }
        }
        let crooked = transform::rotate_cw(&flat, 6f32.to_radians(), Rgb([240, 240, 240]));
        let img = DynamicImage::ImageRgb8(crooked.clone());
        let s = Settings {
            split: SplitMode::Auto,
            sheet_turn_deg: -6.0,
            ..Settings::default()
        };
        let parts = split_sheet(&img, &s.sanitized());
        assert_eq!(parts.len(), 2, "the turned sheet should be cut in two");
        let total: u32 = parts.iter().map(|p| p.0.width()).sum();
        let left = parts[0].0.width() as f32 / total as f32;
        assert!((0.4..0.6).contains(&left), "cut at {left}");
    }

    #[test]
    fn a_fine_turn_of_the_sheet_levels_it_before_the_cut() {
        // a 300 x 200 px sheet: a point on the left edge's middle goes where the turn puts it
        let (x, y) = turn_point((0.0, 100.0), 300, 200, 10f32.to_radians());
        let (nw, nh) = (
            (300.0 * 10f32.to_radians().cos() + 200.0 * 10f32.to_radians().sin()).ceil(),
            (300.0 * 10f32.to_radians().sin() + 200.0 * 10f32.to_radians().cos()).ceil(),
        );
        // the centre stays the centre of the larger canvas
        let c = turn_point((150.0, 100.0), 300, 200, 10f32.to_radians());
        assert!((c.0 - nw / 2.0).abs() < 0.01 && (c.1 - nh / 2.0).abs() < 0.01);
        assert!(x > 0.0 && y > 0.0, "{x} {y}");
        // a zone turned by 10 degrees is boxed by its turned corners, never smaller than before
        let mut z = [100.0, 50.0, 80.0, 40.0, 0.0];
        turn_rect(&mut z, 300, 200, 10f32.to_radians());
        assert!(z[2] > 80.0 && z[3] > 40.0, "{z:?}");
        // through the whole pipeline: a turned sheet makes a larger canvas, 0 degrees changes nothing
        let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(300, 200, Rgb([240, 240, 240])));
        let base = Settings {
            split: SplitMode::Off,
            ..Settings::default()
        };
        let plain = split_sheet(&img, &base.sanitized());
        let turned = split_sheet(
            &img,
            &Settings {
                sheet_turn_deg: 10.0,
                ..base.clone()
            }
            .sanitized(),
        );
        assert_eq!(plain[0].0.dimensions(), (300, 200));
        assert!(turned[0].0.width() > 300 && turned[0].0.height() > 200);
        let nan = split_sheet(
            &img,
            &Settings {
                sheet_turn_deg: f32::NAN,
                ..base
            }
            .sanitized(),
        );
        assert_eq!(nan[0].0.dimensions(), (300, 200));
    }

    use super::testutil::*;

    #[test]
    fn drawn_guide_points_follow_quarter_turns_like_pixels() {
        for turns in 1..4u8 {
            let mut img = RgbImage::from_pixel(40, 24, Rgb([255, 255, 255]));
            img.put_pixel(7, 5, Rgb([0, 0, 0]));
            let mut g: Guides = vec![vec![(7.5, 5.5), (7.5, 5.5)]];
            rot90_points(&mut g, 40, 24, turns);
            let turned = transform::rot90(&img, turns);
            let (x, y) = (g[0][0].0.floor() as u32, g[0][0].1.floor() as u32);
            assert_eq!(turned.get_pixel(x, y)[0], 0, "turns {turns}: ({x},{y})");
        }
    }

    #[test]
    fn faint_pencil_is_not_blank_but_noisy_paper_is() {
        let mut seed = 99u64;
        let mut noise = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % 7) as i32 - 3
        };
        let mut mk = |strokes: bool| {
            let mut g = image::GrayImage::new(900, 1200);
            let mut n = 0;
            for y in 0..1200u32 {
                for x in 0..900u32 {
                    let mut v = 236 + noise();
                    // pale pencil lines of text-like bars
                    if strokes && (y / 40) % 2 == 1 && (150..750).contains(&x) && (x / 13) % 3 != 2
                    {
                        v -= 26;
                        n += 1;
                    }
                    g.put_pixel(x, y, image::Luma([v.clamp(0, 255) as u8]));
                }
            }
            let _ = n;
            image::DynamicImage::ImageRgb8(image::DynamicImage::ImageLuma8(g).to_rgb8())
        };
        let s = Settings::default();
        let blank = process_page(&mk(false), &s);
        assert!(blank[0].blank, "noisy paper must stay blank");
        let pencil = process_page(&mk(true), &s);
        assert!(!pencil[0].blank, "faint pencil must not count as blank");
    }

    #[test]
    fn sheet_guides_straighten_after_rotation_and_junk_is_ignored() {
        let bend = |u: f32| 26.0 * (u - 0.5) * (u - 0.5) * 4.0 - 8.0 * (u - 0.5);
        let mut page = RgbImage::from_pixel(900, 1200, Rgb([238, 238, 238]));
        for k in 0..10 {
            let y0 = 120.0 + k as f32 * 100.0;
            for x in (60..840).step_by(21) {
                let dy = bend(x as f32 / 900.0);
                for yy in 0..13 {
                    for xx in 0..14 {
                        page.put_pixel(x + xx, (y0 + dy) as u32 + yy, Rgb([25, 25, 25]));
                    }
                }
            }
        }
        let src = DynamicImage::ImageRgb8(page);
        let guide: Vec<(f32, f32)> = (0..=10)
            .map(|i| {
                let u = i as f32 / 10.0;
                (u, (126.0 + bend(u)) / 1200.0)
            })
            .collect();
        let base = Settings {
            split: SplitMode::Off,
            deskew: false,
            ..Settings::default()
        };
        let with = Settings {
            sheet_dewarp_guides: vec![guide, vec![(f32::NAN, 0.5), (0.2, 9.0)]],
            ..base.clone()
        };
        let a = process_page(&src, &base);
        let b = process_page(&src, &with);
        assert_eq!((a.len(), b.len()), (1, 1));
        let (PageImage::Rgb(x), PageImage::Rgb(y)) = (&a[0].image, &b[0].image) else {
            panic!("colour output expected");
        };
        assert_ne!(x.as_raw(), y.as_raw(), "guides had no effect");
    }
    use super::*;
    use crate::{binarize, content, deskew, orient, split, transform};
    use image::{imageops, Rgb};

    const DPI: u32 = 300;

    #[test]
    fn fit_width_fills_the_page_with_an_8px_margin() {
        let mut img = RgbImage::from_pixel(400, 400, Rgb([255, 255, 255]));
        for y in 150..250 {
            for x in 100..300 {
                img.put_pixel(x, y, Rgb([0, 0, 0]));
            }
        }
        let s = Settings {
            dpi: 100,
            page_size_mm: Some((254.0, 254.0)), // 1000 x 1000 px
            fit_width: true,
            ..Settings::default()
        };
        let p = Prepared {
            img,
            bg: Rgb([255, 255, 255]),
            skew_deg: 0.0,
            content: Some(Rect {
                x: 100,
                y: 150,
                w: 200,
                h: 100,
            }),
            pictures: vec![],
            vetoes: vec![],
        };
        let (q, s2) = fit_to_page(p, &s);
        let r = q.content.unwrap();
        assert_eq!(r.w, 984);
        assert!(s2.is_some());
    }

    #[test]
    fn a_manual_quarter_turn_is_not_turned_again_by_auto_orient() {
        // portrait page of horizontal text lines
        let src = image::DynamicImage::ImageRgb8(to_rgb(&text_page(600, 800, 60, 540)));
        let base = Settings {
            dpi: 150,
            deskew: false,
            split: SplitMode::Off,
            auto_orient: true,
            ..Settings::default()
        };
        let upright = &process_page(&src, &base)[0];
        assert!(
            upright.image.height() > upright.image.width(),
            "left alone it stays portrait"
        );
        let turned = Settings {
            rotate_quarters: 1,
            ..base
        };
        let p = &process_page(&src, &turned)[0];
        assert!(
            p.image.width() > p.image.height(),
            "the user's turn must stay: {}x{}",
            p.image.width(),
            p.image.height()
        );
    }

    #[test]
    fn a_sheet_turned_by_hand_back_to_zero_is_not_turned_by_auto_orient() {
        // text lines running vertically: auto-orient turns this sheet by itself...
        let sideways = imageops::rotate90(&text_page(800, 600, 60, 740));
        let src = image::DynamicImage::ImageRgb8(to_rgb(&sideways));
        let base = Settings {
            dpi: 150,
            deskew: false,
            split: SplitMode::Off,
            auto_orient: true,
            ..Settings::default()
        };
        let auto = &process_page(&src, &base)[0];
        assert!(
            auto.image.width() > auto.image.height(),
            "auto-orient turned it to landscape"
        );
        // ...but once the user has set the rotation (even to 0) it is left exactly as asked
        let locked = Settings {
            sheet_orient_locked: true,
            ..base
        };
        let p = &process_page(&src, &locked)[0];
        assert!(
            p.image.height() > p.image.width(),
            "locked at 0: {}x{}",
            p.image.width(),
            p.image.height()
        );
    }

    #[test]
    fn blank_sheet_with_a_page_size_becomes_an_empty_page_of_that_size() {
        let blank = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            900,
            1300,
            Rgb([240, 240, 240]),
        ));
        for mode in [OutputMode::BlackWhite, OutputMode::Color, OutputMode::Gray] {
            let s = Settings {
                dpi: DPI,
                mode,
                page_size_mm: Some((100.0, 150.0)),
                ..Settings::default()
            };
            let pages = process_page(&blank, &s);
            assert_eq!(pages.len(), 1);
            let (w, h) = (pages[0].image.width(), pages[0].image.height());
            // 100 × 150 mm at 300 dpi
            assert!(
                (1180..=1182).contains(&w) && (1771..=1773).contains(&h),
                "{mode:?}: {w}x{h}"
            );
            assert!(pages[0].blank);
        }
    }

    #[test]
    fn shrinking_a_bilevel_page_keeps_one_pixel_rules() {
        let mut b = BitImage::new(400, 400);
        for x in 20..380 {
            b.set(x, 200, true); // a 1-px horizontal rule
        }
        let small = scale_bw(&b, 200, 200);
        let ink: u32 = (0..200)
            .map(|x| small.get(x, 100) as u32 + small.get(x, 99) as u32)
            .sum();
        assert!(ink > 120, "the rule must survive halving, kept {ink} px");
    }

    #[test]
    fn sauvola_finds_text_on_uneven_light() {
        let mut g = text_page(600, 500, 80, 520);
        // strong illumination gradient across the page
        for (x, _y, p) in g.enumerate_pixels_mut() {
            let k = 1.0 - 0.35 * (x as f32 / 600.0);
            p.0[0] = (p.0[0] as f32 * k) as u8;
        }
        let bw = binarize::sauvola(&g, 51, 0.3);
        let ink = bw.count_ink() as f32 / (600.0 * 500.0);
        assert!(ink > 0.08 && ink < 0.45, "ink fraction {ink}");
        assert!(!bw.get(5, 5), "paper must stay white");
    }

    #[test]
    fn deskew_recovers_known_angle() {
        let g = text_page(1200, 900, 100, 1100);
        for deg in [-3.0f32, -0.8, 1.7, 4.2] {
            let rot = transform::rotate_cw(&to_rgb(&g), deg.to_radians(), Rgb([235; 3]));
            let ink = binarize::sauvola(&transform::gray_of(&rot), 41, 0.3);
            let found = deskew::detect_skew(&ink, 7.0).unwrap().to_degrees();
            // we rotated clockwise by `deg`; correction must be the opposite
            assert!((found + deg).abs() < 0.15, "deg {deg}: found {found}");
        }
    }

    #[test]
    fn hand_marked_picture_zone_becomes_a_colour_patch() {
        let g = text_page(1200, 900, 100, 1100);
        let mut rgb = to_rgb(&g);
        // a flat colour block the automatic detector has no reason to call a picture
        for y in 700..800 {
            for x in 150..400 {
                rgb.put_pixel(x, y, Rgb([200, 40, 40]));
            }
        }
        let src = image::DynamicImage::ImageRgb8(rgb);
        let base = Settings {
            mode: OutputMode::Mixed,
            dpi: 300,
            deskew: false,
            auto_orient: false,
            ..Settings::default()
        };
        let none = &process_page(&src, &base)[0];
        let n0 = none.layers.as_ref().map_or(0, |l| l.patches.len());
        let forced = Settings {
            // 300 dpi: 25.4 mm = 300 px. Zone covers x 100..450, y 650..850 px.
            picture_zones: vec![[8.5, 55.0, 30.0, 17.0]],
            ..base.clone()
        };
        let page = &process_page(&src, &forced)[0];
        let l = page
            .layers
            .as_ref()
            .expect("layers when a picture is forced");
        assert!(l.patches.len() > n0, "{} patches vs {n0}", l.patches.len());
    }

    #[test]
    fn automatic_pictures_can_be_vetoed_or_switched_off_and_hand_marked_ones_stay() {
        let g = text_page(1200, 900, 100, 1100);
        let mut rgb = to_rgb(&g);
        // a dark photo the automatic detector finds: x 200..700, y 600..900 px at 300 dpi
        for y in 600..900u32 {
            for x in 200..700u32 {
                let v = if (x * 31 + y * 17) % 97 == 0 { 200 } else { 8 };
                rgb.put_pixel(x, y, Rgb([v, v, v]));
            }
        }
        let src = image::DynamicImage::ImageRgb8(rgb);
        let base = Settings {
            mode: OutputMode::Mixed,
            dpi: 300,
            deskew: false,
            auto_orient: false,
            ..Settings::default()
        };
        let patches = |s: &Settings| {
            process_page(&src, s)[0]
                .layers
                .as_ref()
                .map_or(0, |l| l.patches.len())
        };
        assert!(patches(&base) >= 1, "the photo must be found automatically");
        // 300 dpi: 1 mm = 11.81 px. A page-frame veto over the whole photo (mm)
        let veto = Settings {
            no_picture_zones: vec![[10.0, 45.0, 55.0, 30.0]],
            ..base.clone()
        };
        assert_eq!(patches(&veto), 0);
        // the same drawn on the sheet as loaded
        let sheet = Settings {
            sheet_no_picture_zones: vec![[10.0, 45.0, 55.0, 30.0]],
            ..base.clone()
        };
        assert_eq!(patches(&sheet), 0);
        // a veto elsewhere changes nothing
        let away = Settings {
            no_picture_zones: vec![[100.0, 5.0, 20.0, 10.0]],
            ..base.clone()
        };
        assert_eq!(patches(&away), patches(&base));
        // detector off: nothing, until a picture is marked by hand
        let off = Settings {
            auto_pictures: false,
            ..base.clone()
        };
        assert_eq!(patches(&off), 0);
        let hand = Settings {
            picture_zones: vec![[18.0, 52.0, 40.0, 20.0]],
            ..off.clone()
        };
        assert_eq!(patches(&hand), 1);
        // a hand-marked picture inside a veto is kept (the veto only overrules the detector)
        let both = Settings {
            no_picture_zones: vec![[10.0, 45.0, 55.0, 30.0]],
            ..hand.clone()
        };
        assert_eq!(patches(&both), 1);
    }

    fn red_share(p: &Page) -> Option<f32> {
        let l = p.layers.as_ref()?;
        let (mut red, mut n) = (0u64, 0u64);
        for pt in &l.patches {
            for px in pt.img.pixels() {
                n += 1;
                if px[0] > 150 && px[1] < 90 {
                    red += 1;
                }
            }
        }
        (n > 0).then_some(red as f32 / n as f32)
    }

    #[test]
    fn mouse_drawn_zone_follows_the_picture_through_rotation_and_skew() {
        let g = text_page(1200, 900, 100, 1100);
        let mut rgb = to_rgb(&g);
        // red block at x 150..400, y 700..800 of the loaded sheet
        for y in 700..800 {
            for x in 150..400 {
                rgb.put_pixel(x, y, Rgb([200, 40, 40]));
            }
        }
        let src = image::DynamicImage::ImageRgb8(rgb);
        let mm = |px: f32| px / 300.0 * 25.4;
        for (quarters, skew) in [
            (0u8, None),
            (1, None),
            (3, None),
            (0, Some(3.0f32)),
            (1, Some(-4.0)),
        ] {
            let s = Settings {
                mode: OutputMode::Mixed,
                dpi: 300,
                deskew: false,
                manual_skew_deg: skew,
                auto_orient: false,
                rotate_quarters: quarters,
                sheet_picture_zones: vec![[mm(140.0), mm(690.0), mm(270.0), mm(120.0)]],
                ..Settings::default()
            };
            let page = &process_page(&src, &s)[0];
            let share = red_share(page).unwrap_or(0.0);
            assert!(
                share > 0.5,
                "quarters {quarters}, skew {skew:?}: only {share} of the patch is the block"
            );
        }
    }

    #[test]
    fn a_dragged_cut_line_splits_the_sheet_where_it_was_put() {
        // 2400 x 900 px sheet at 300 dpi; the cut is asked at 25 % of the width, not in the middle
        let g = text_page(2400, 900, 100, 2300);
        let src = image::DynamicImage::ImageRgb8(to_rgb(&g));
        let mut s = Settings {
            dpi: 300,
            deskew: false,
            auto_orient: false,
            split: SplitMode::Middle,
            sheet_split_frac: Some(0.25),
            ..Settings::default()
        };
        let sizes = |s: &Settings| -> Vec<u32> {
            split_sheet(&src, s).iter().map(|p| p.0.width()).collect()
        };
        assert_eq!(sizes(&s), vec![600, 1800]);
        // turned half a turn, the line is measured from the other edge
        s.rotate_quarters = 2;
        assert_eq!(sizes(&s), vec![1800, 600]);
        // splitting off: the line is not used
        s.rotate_quarters = 0;
        s.split = SplitMode::Off;
        assert_eq!(sizes(&s), vec![2400]);
        // a nonsense fraction falls back to the normal cut
        s.split = SplitMode::Middle;
        s.sheet_split_frac = Some(1.5);
        assert_eq!(sizes(&s), vec![1200, 1200]);
    }

    /// A page of text bars (1200 x 1600 px, read at 150 dpi) bent by the opposite of a keystone
    /// correction, as a page photographed at an angle would be.
    fn bent_page(v: f32, h: f32) -> image::DynamicImage {
        let mut g = image::RgbImage::from_pixel(1200, 1600, image::Rgb([255, 255, 255]));
        for y in (150..1450).step_by(40) {
            // words of 55 px with 12 px gaps (an unbroken bar would count as a ruled line)
            for x in 150..1050 {
                if (x - 150) % 67 < 55 {
                    for dy in 0..12 {
                        g.put_pixel(x, y + dy, image::Rgb([0, 0, 0]));
                    }
                }
            }
        }
        let bent = crate::perspective::keystone(&g, -v, -h, &mut []).unwrap_or(g);
        image::DynamicImage::ImageRgb8(bent)
    }

    fn guess(img: &image::DynamicImage) -> [f32; 2] {
        let s = Settings {
            dpi: 150,
            split: SplitMode::Off,
            auto_orient: false,
            ..Settings::default()
        };
        detect_page_keystone(img, &s)[0].1
    }

    #[test]
    fn auto_keystone_finds_the_bend_and_correcting_it_leaves_less() {
        for (v, h) in [(0.0, 8.0), (0.0, -8.0), (4.0, 0.0), (-4.0, 0.0)] {
            let img = bent_page(v, h);
            let k = guess(&img);
            // the estimate has the sign of the correction that straightens the page
            assert!(
                (v == 0.0 || k[0] * v > 0.0) && (h == 0.0 || k[1] * h > 0.0),
                "bent by {v},{h}: guessed {k:?}"
            );
            // and applying it leaves less to correct than before
            let fixed = crate::perspective::keystone(&img.to_rgb8(), k[0], k[1], &mut [])
                .map(image::DynamicImage::ImageRgb8)
                .unwrap_or(img.clone());
            let after = guess(&fixed);
            assert!(
                after[0].abs() + after[1].abs() < k[0].abs() + k[1].abs(),
                "bent by {v},{h}: guessed {k:?}, still {after:?}"
            );
        }
        // a straight page gets nothing
        assert_eq!(guess(&bent_page(0.0, 0.0)), [0.0, 0.0]);
    }

    #[test]
    fn a_slanted_cut_line_gives_each_page_its_side_of_the_line() {
        // 400 x 200 white sheet, cut at x = 200 leaning 10 degrees clockwise: at the top the
        // line lies right of 200 (about 216), at the bottom left of it (about 183)
        let mut img = image::RgbImage::from_pixel(400, 200, image::Rgb([255, 255, 255]));
        for y in (0..10).chain(190..200) {
            for x in 205..215 {
                img.put_pixel(x, y, image::Rgb([0, 0, 0]));
            }
        }
        let src = image::DynamicImage::ImageRgb8(img);
        let s = Settings {
            dpi: 300,
            deskew: false,
            auto_orient: false,
            split: SplitMode::Middle,
            sheet_split_frac: Some(0.5),
            sheet_split_angle_deg: 10.0,
            ..Settings::default()
        };
        let parts = split_sheet(&src, &s);
        assert_eq!(parts.len(), 2);
        let (l, r) = (&parts[0].0, &parts[1].0);
        let reach = (100.0 * 10f32.to_radians().tan()).ceil() as u32;
        assert_eq!(l.width(), 200 + reach);
        assert_eq!(r.width(), 200 + reach);
        let x_lo = 200 - reach;
        // the block at the top is left of the line: the left page keeps it, the right page not
        assert_eq!(l.get_pixel(210, 5)[0], 0);
        assert_eq!(r.get_pixel(210 - x_lo, 5)[0], 255);
        // the block at the bottom is right of the line: the other way round
        assert_eq!(l.get_pixel(210, 195)[0], 255);
        assert_eq!(r.get_pixel(210 - x_lo, 195)[0], 0);
        // no lean: the ordinary straight cut
        let straight = Settings {
            sheet_split_angle_deg: 0.0,
            ..s
        };
        let parts = split_sheet(&src, &straight);
        assert_eq!(parts[0].0.width(), 200);
    }

    #[test]
    fn a_dragged_cut_line_also_works_on_a_sheet_turned_by_a_quarter() {
        // the same 25 % cut on a sheet turned by 90 or 270 degrees: the pages lie one above the
        // other, the page that was on the left of the original (25 % of its width) comes first
        let g = text_page(2400, 900, 100, 2300);
        let src = image::DynamicImage::ImageRgb8(to_rgb(&g));
        for quarters in [1u8, 3u8] {
            let s = Settings {
                dpi: 300,
                deskew: false,
                auto_orient: false,
                split: SplitMode::Middle,
                sheet_split_frac: Some(0.25),
                rotate_quarters: quarters,
                ..Settings::default()
            };
            let parts = split_sheet(&src, &s);
            let dims: Vec<(u32, u32)> = parts.iter().map(|p| p.0.dimensions()).collect();
            assert_eq!(dims, vec![(900, 600), (900, 1800)], "quarters {quarters}");
            assert_eq!(parts[0].1, Some(0));
            assert_eq!(parts[1].1, Some(1));
        }
    }

    #[test]
    fn working_rectangle_blanks_everything_outside_it() {
        let z = outside_work_area([10.0, 20.0, 50.0, 60.0], 600, 600, 300);
        // sheet is 50.8 mm square: the rectangle reaches past the right and bottom edges
        let area: f32 = z.iter().map(|r| r[2] * r[3]).sum();
        let sheet = 50.8f32 * 50.8;
        let inside = (50.8 - 10.0) * (50.8 - 20.0);
        assert!(
            (area - (sheet - inside)).abs() < 0.5,
            "{area} vs {}",
            sheet - inside
        );
        // a rectangle with no overlap is ignored rather than erasing the whole sheet
        assert!(outside_work_area([100.0, 100.0, 5.0, 5.0], 600, 600, 300).is_empty());
        assert!(outside_work_area([f32::NAN, 0.0, 5.0, 5.0], 600, 600, 300).is_empty());
        // end to end: ink outside the rectangle is gone, ink inside stays
        let mut g = image::GrayImage::from_pixel(600, 600, image::Luma([255]));
        for y in 100..140 {
            for x in 50..150 {
                g.put_pixel(x, y, image::Luma([0])); // outside (left of x = 10 mm = 118 px)
            }
            for x in 300..400 {
                g.put_pixel(x, y, image::Luma([0])); // inside
            }
        }
        let src = image::DynamicImage::ImageLuma8(g);
        let s = Settings {
            dpi: 300,
            sheet_work_mm: Some([10.0, 5.0, 40.0, 40.0]),
            ..Settings::default()
        };
        let out = erase_on_sheet(&src, &s).to_luma8();
        assert_eq!(
            out.get_pixel(100, 120).0[0],
            255,
            "ink outside is painted over"
        );
        assert_eq!(out.get_pixel(350, 120).0[0], 0, "ink inside stays");
    }

    #[test]
    fn mouse_drawn_zone_lands_on_the_right_half_of_a_split_spread() {
        let g = text_page(2400, 900, 100, 2300);
        let mut rgb = to_rgb(&g);
        for y in 600..800 {
            for x in 1700..2000 {
                rgb.put_pixel(x, y, Rgb([200, 40, 40]));
            }
        }
        let src = image::DynamicImage::ImageRgb8(rgb);
        let mm = |px: f32| px / 300.0 * 25.4;
        let s = Settings {
            mode: OutputMode::Mixed,
            dpi: 300,
            deskew: false,
            split: SplitMode::Middle,
            sheet_picture_zones: vec![[mm(1690.0), mm(590.0), mm(320.0), mm(220.0)]],
            ..Settings::default()
        };
        let pages = process_page(&src, &s);
        assert_eq!(pages.len(), 2);
        assert!(red_share(&pages[0]).is_none(), "left page has no picture");
        assert!(red_share(&pages[1]).unwrap_or(0.0) > 0.5);
    }

    #[test]
    fn mouse_drawn_picture_zones_survive_a_keystone_of_their_page() {
        let g = text_page(2400, 900, 100, 2300);
        let mut rgb = to_rgb(&g);
        for y in 600..800 {
            for x in 1700..2000 {
                rgb.put_pixel(x, y, Rgb([200, 40, 40]));
            }
        }
        let src = image::DynamicImage::ImageRgb8(rgb);
        let mm = |px: f32| px / 300.0 * 25.4;
        let mut base = Settings {
            mode: OutputMode::BlackWhite,
            dpi: 300,
            deskew: false,
            split: SplitMode::Middle,
            sheet_picture_zones: vec![[mm(1690.0), mm(590.0), mm(320.0), mm(220.0)]],
            ..Settings::default()
        };
        let mut right = base.clone();
        right.mode = OutputMode::Mixed;
        right.page_keystone = [1.5, 0.5];
        base.part_settings = [None, Some(Box::new(right))];
        let pages = process_page(&src, &base);
        assert_eq!(pages.len(), 2);
        assert!(
            red_share(&pages[1]).unwrap_or(0.0) > 0.4,
            "a keystone on the page must not drop the picture zone"
        );
    }

    #[test]
    fn mouse_drawn_picture_zones_work_with_a_page_of_its_own_mixed_mode() {
        let g = text_page(2400, 900, 100, 2300);
        let mut rgb = to_rgb(&g);
        for y in 600..800 {
            for x in 1700..2000 {
                rgb.put_pixel(x, y, Rgb([200, 40, 40]));
            }
        }
        let src = image::DynamicImage::ImageRgb8(rgb);
        let mm = |px: f32| px / 300.0 * 25.4;
        // the sheet is black and white; only the right page is Mixed, as chosen under
        // "Settings for: right page only"; the zone was drawn on the original
        let mut base = Settings {
            mode: OutputMode::BlackWhite,
            dpi: 300,
            deskew: false,
            split: SplitMode::Middle,
            sheet_picture_zones: vec![[mm(1690.0), mm(590.0), mm(320.0), mm(220.0)]],
            ..Settings::default()
        };
        let mut right = base.clone();
        right.mode = OutputMode::Mixed;
        base.part_settings = [None, Some(Box::new(right))];
        let pages = process_page(&src, &base);
        assert_eq!(pages.len(), 2);
        assert!(red_share(&pages[0]).is_none());
        assert!(
            red_share(&pages[1]).unwrap_or(0.0) > 0.5,
            "the picture zone must keep the picture in colour on the Mixed page"
        );
        // a "no picture" zone over it takes the picture away again (it is then black and white)
        let mut veto = base.clone();
        veto.sheet_no_picture_zones = vec![[mm(1690.0), mm(590.0), mm(320.0), mm(220.0)]];
        veto.sheet_picture_zones = vec![];
        let mut right = veto.clone();
        right.part_settings = [None, None];
        right.mode = OutputMode::Mixed;
        veto.part_settings = [None, Some(Box::new(right))];
        let pages = process_page(&src, &veto);
        assert!(red_share(&pages[1]).is_none_or(|v| v < 0.2));
    }

    #[test]
    fn content_box_is_reported_on_the_output_page_and_follows_the_nudge() {
        let g = text_page(1200, 900, 100, 1100);
        let src = image::DynamicImage::ImageRgb8(to_rgb(&g));
        let base = Settings {
            mode: OutputMode::BlackWhite,
            dpi: 300,
            deskew: false,
            auto_orient: false,
            margins_mm: [10.0; 4],
            ..Settings::default()
        };
        let p0 = &process_page(&src, &base)[0];
        let b0 = p0.content_box.expect("box");
        let margin = (10.0f32 / 25.4 * 300.0).round() as i64;
        assert!((b0[0] as i64 - margin).abs() <= 2, "{b0:?}");
        assert!((b0[1] as i64 - margin).abs() <= 2, "{b0:?}");
        // box + margins = page
        assert!((b0[0] as i64 + b0[2] as i64 + margin - p0.image.width() as i64).abs() <= 3);
        // grow the box by 5 mm on the left: it gets 5 mm wider
        let nudged = Settings {
            content_adjust_mm: [5.0, 0.0, 0.0, 0.0],
            ..base.clone()
        };
        let b1 = process_page(&src, &nudged)[0].content_box.unwrap();
        let five = (5.0f32 / 25.4 * 300.0).round() as i64;
        assert!(
            (b1[2] as i64 - b0[2] as i64 - five).abs() <= 2,
            "{b0:?} -> {b1:?}"
        );
        // blank page: no box
        let blank =
            image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(300, 300, Rgb([240; 3])));
        assert!(process_page(&blank, &base)[0].content_box.is_none());
    }

    #[test]
    fn deskew_leaves_straight_page_alone() {
        let g = text_page(1200, 900, 100, 1100);
        let ink = binarize::sauvola(&g, 41, 0.3);
        let a = deskew::detect_skew(&ink, 7.0).unwrap().to_degrees();
        assert!(a.abs() < 0.1, "{a}");
    }

    #[test]
    fn splits_spread_at_gutter_not_single_page() {
        let spread = text_page(2400, 1500, 100, 2300);
        let mut img = spread.clone();
        for y in 0..1500 {
            for x in 1150..1260 {
                img.put_pixel(x, y, Luma([235]));
            }
        }
        let ink = binarize::sauvola(&img, 41, 0.3);
        let cut = split::find_gutter(&ink).expect("gutter");
        assert!((1150..1260).contains(&cut), "cut at {cut}");
        // one wide text block (no gutter) and a portrait page must not split
        assert!(split::find_gutter(&binarize::sauvola(&spread, 41, 0.3)).is_none());
        let portrait = text_page(1000, 1400, 80, 920);
        assert!(split::find_gutter(&binarize::sauvola(&portrait, 41, 0.3)).is_none());
    }

    use image::Luma;

    #[test]
    fn content_box_keeps_page_number_drops_dust_and_edge_shadow() {
        let mut g = text_page(1200, 1600, 200, 1000);
        // page number
        for y in 1500..1530 {
            for x in 580..640 {
                g.put_pixel(x, y, Luma([20]));
            }
        }
        // dust
        for &(x, y) in &[(40u32, 60u32), (1150, 90), (30, 1400)] {
            g.put_pixel(x, y, Luma([0]));
            g.put_pixel(x + 1, y, Luma([0]));
        }
        // scanner shadow strip along the left edge
        for y in 0..1600 {
            for x in 0..12 {
                g.put_pixel(x, y, Luma([10]));
            }
        }
        let ink = binarize::sauvola(&g, 41, 0.3);
        let r = content::detect_content(&ink, DPI).expect("content");
        assert!(r.x >= 150 && r.x <= 210, "x {}", r.x);
        assert!(r.x + r.w <= 1010, "right {}", r.x + r.w);
        assert!(r.y + r.h >= 1525, "page number kept: bottom {}", r.y + r.h);
        assert!(r.y > 100, "dust above the text ignored: y {}", r.y);
    }

    #[test]
    fn blank_page_has_no_content() {
        let g = image::GrayImage::from_pixel(800, 800, Luma([240]));
        let ink = binarize::sauvola(&g, 41, 0.3);
        assert!(content::detect_content(&ink, DPI).is_none());
    }

    /// Real photos in $LGR_PHOTOS (upright pages): print the ascender balance upright and turned.
    #[test]
    #[ignore]
    fn probe_upside_down_on_real_photos() {
        let dir = std::env::var("LGR_PHOTOS").unwrap();
        let dpi: u32 = std::env::var("LGR_DPI")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(150);
        let mut names: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        names.sort();
        for p in names.iter().take(60) {
            let Ok(img) = image::open(p) else { continue };
            let g = img.to_luma8();
            let a = Analysis {
                ink: binarize::sauvola(&g, 25, 0.3),
                factor: 1,
                dpi,
            };
            let (u, d, n, _) = orient::ascender_balance(&a.ink, a.dpi);
            let t = imageops::rotate180(&g);
            let b = Analysis {
                ink: binarize::sauvola(&t, 25, 0.3),
                factor: 1,
                dpi,
            };
            let (u2, d2, n2, _) = orient::ascender_balance(&b.ink, b.dpi);
            println!(
                "{} up: {u:.0}/{d:.0} n={n} flag={} | turned: {u2:.0}/{d2:.0} n={n2} flag={}",
                p.file_name().unwrap().to_string_lossy(),
                orient::is_upside_down(&a.ink, a.dpi),
                orient::is_upside_down(&b.ink, b.dpi)
            );
        }
    }

    #[test]
    fn sideways_page_detected() {
        let g = text_page(1000, 800, 80, 920);
        let up = binarize::sauvola(&g, 41, 0.3);
        assert!(!orient::needs_quarter_turn(&up, DPI));
        let side = imageops::rotate90(&g);
        assert!(orient::needs_quarter_turn(
            &binarize::sauvola(&side, 41, 0.3),
            DPI
        ));
    }

    #[test]
    fn rotated_two_page_spread_is_detected_and_upright_one_is_not() {
        // two text pages with a gutter between them: big low-frequency structure
        let mut spread = text_page(2400, 1500, 100, 2300);
        for y in 0..1500 {
            for x in 1150..1260 {
                spread.put_pixel(x, y, Luma([235]));
            }
        }
        let upright = binarize::sauvola(&spread, 41, 0.3);
        assert!(
            !orient::needs_quarter_turn(&upright, DPI),
            "upright spread flagged sideways"
        );
        for side in [imageops::rotate90(&spread), imageops::rotate270(&spread)] {
            assert!(
                orient::needs_quarter_turn(&binarize::sauvola(&side, 41, 0.3), DPI),
                "sideways spread missed"
            );
        }
    }

    #[test]
    fn despeckle_removes_only_small_components() {
        let mut b = crate::BitImage::new(50, 50);
        b.set(3, 3, true); // 1-px speck
        for y in 20..30 {
            for x in 20..30 {
                b.set(x, y, true);
            }
        }
        assert_eq!(b.despeckle(6), 1);
        assert!(!b.get(3, 3) && b.get(25, 25));
    }

    #[test]
    fn manual_skew_overrides_auto() {
        let g = text_page(1500, 2000, 250, 1250);
        let rot = transform::rotate_cw(&to_rgb(&g), 2.0f32.to_radians(), Rgb([235; 3]));
        let src = image::DynamicImage::ImageRgb8(rot);
        let off = Settings {
            deskew: false,
            ..Default::default()
        };
        assert_eq!(process_page(&src, &off)[0].skew_deg, 0.0);
        let manual = Settings {
            deskew: false,
            manual_skew_deg: Some(-2.0),
            ..Default::default()
        };
        let p = &process_page(&src, &manual)[0];
        assert!((p.skew_deg + 2.0).abs() < 1e-3);
        // a correct manual angle must give the same geometry as auto-deskew
        let auto = &process_page(&src, &Settings::default())[0];
        assert!((p.image.width() as i32 - auto.image.width() as i32).abs() < 12);
    }

    #[test]
    fn a_manual_tilt_set_for_one_page_leaves_the_other_page_alone() {
        // two text pages side by side on one sheet; only the right page gets a manual tilt
        let g = text_page(3000, 2000, 250, 1250);
        let g2 = text_page(3000, 2000, 250, 1250);
        let mut both = GrayImage::from_pixel(3000, 2000, Luma([235]));
        for y in 0..2000 {
            for x in 0..1500 {
                both.put_pixel(x, y, *g.get_pixel(x, y));
                both.put_pixel(1500 + x, y, *g2.get_pixel(x, y));
            }
        }
        let src = image::DynamicImage::ImageRgb8(to_rgb(&both));
        let base = Settings {
            split: SplitMode::Middle,
            deskew: false,
            ..Default::default()
        };
        let mut own = base.clone();
        own.manual_skew_deg = Some(3.0);
        let with = Settings {
            part_settings: [None, Some(Box::new(own))],
            ..base.clone()
        };
        let pages = process_page(&src, &with);
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0].skew_deg, 0.0);
        assert!(
            (pages[1].skew_deg - 3.0).abs() < 1e-3,
            "{}",
            pages[1].skew_deg
        );
    }

    #[test]
    fn end_to_end_page_geometry() {
        let g = text_page(1500, 2000, 250, 1250);
        let rot = transform::rotate_cw(&to_rgb(&g), 2.0f32.to_radians(), Rgb([235; 3]));
        let s = Settings {
            margins_mm: [10.0; 4],
            mode: OutputMode::BlackWhite,
            ..Default::default()
        };
        let pages = process_page(&image::DynamicImage::ImageRgb8(rot), &s);
        assert_eq!(pages.len(), 1);
        let p = &pages[0];
        assert!((p.skew_deg + 2.0).abs() < 0.2, "skew {}", p.skew_deg);
        // content (~1000 px wide) + 2×10 mm margin (118 px each) = ≈ 1236
        assert!(
            (p.image.width() as i32 - 1236).abs() < 40,
            "w {}",
            p.image.width()
        );
        assert!(matches!(p.image, PageImage::Bw(_)));
    }

    /// A soft-edged disc, as a scanner at `dpi` would see it (box-filtered coverage).
    fn soft_disc(dpi: f32, r_mm: f32) -> DynamicImage {
        let px = dpi / 25.4;
        let r = r_mm * px;
        let n = (r * 2.0 + 40.0) as u32;
        let c = n as f32 / 2.0 + 0.3;
        let mut g = image::GrayImage::new(n, n);
        for y in 0..n {
            for x in 0..n {
                // 4x4 supersampling
                let mut cov = 0.0;
                for sy in 0..4 {
                    for sx in 0..4 {
                        let (fx, fy) = (
                            x as f32 + (sx as f32 + 0.5) / 4.0,
                            y as f32 + (sy as f32 + 0.5) / 4.0,
                        );
                        if ((fx - c).powi(2) + (fy - c).powi(2)).sqrt() <= r {
                            cov += 1.0 / 16.0;
                        }
                    }
                }
                g.put_pixel(x, y, Luma([(255.0 - 255.0 * cov) as u8]));
            }
        }
        DynamicImage::ImageLuma8(g)
    }

    fn bw_of(pages: &[Page]) -> &BitImage {
        match &pages[0].image {
            PageImage::Bw(b) => b,
            _ => panic!("not black and white"),
        }
    }

    /// Ink bounding box of a bitmap: x0, y0, x1, y1 (exclusive).
    fn ink_box(b: &BitImage) -> (u32, u32, u32, u32) {
        let (mut x0, mut y0, mut x1, mut y1) = (b.w, b.h, 0, 0);
        for y in 0..b.h {
            for x in 0..b.w {
                if b.get(x, y) {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x + 1);
                    y1 = y1.max(y + 1);
                }
            }
        }
        (x0, y0, x1, y1)
    }

    #[test]
    fn smooth_glyphs_doubles_the_dpi_and_follows_the_true_outline_closer() {
        let base = Settings {
            dpi: 100,
            mode: OutputMode::BlackWhite,
            margins_mm: [0.0; 4],
            deskew: false,
            auto_orient: false,
            ..Settings::default()
        };
        let scan = soft_disc(100.0, 6.0);
        let plain = process_page(&scan, &base);
        let smooth = process_page(
            &scan,
            &Settings {
                smooth_glyphs: 2,
                ..base.clone()
            },
        );
        assert_eq!(plain[0].dpi, 100);
        assert_eq!(smooth[0].dpi, 200);
        // the truth: the same disc at 200 dpi, hard-edged
        let truth = process_page(
            &soft_disc(200.0, 6.0),
            &Settings {
                dpi: 200,
                ..base.clone()
            },
        );
        let (t, s, p) = (bw_of(&truth), bw_of(&smooth), bw_of(&plain));
        // plain, enlarged by pixel repetition to 200 dpi
        let mut up = BitImage::new(p.w * 2, p.h * 2);
        for y in 0..up.h {
            for x in 0..up.w {
                up.set(x, y, p.get(x / 2, y / 2));
            }
        }
        // mismatches against the truth after aligning the ink boxes
        let miss = |a: &BitImage| {
            let (ta, tb) = (ink_box(t), ink_box(a));
            let (w, h) = (
                (ta.2 - ta.0).max(tb.2 - tb.0),
                (ta.3 - ta.1).max(tb.3 - tb.1),
            );
            let mut n = 0u32;
            for y in 0..h {
                for x in 0..w {
                    let g = |b: &BitImage, o: (u32, u32, u32, u32)| {
                        b.w > o.0 + x && b.h > o.1 + y && b.get(o.0 + x, o.1 + y)
                    };
                    n += (g(t, ta) != g(a, tb)) as u32;
                }
            }
            n
        };
        let (m_plain, m_smooth) = (miss(&up), miss(s));
        assert!(
            m_smooth * 10 < m_plain * 8,
            "smoothed {m_smooth} px off, plain {m_plain} px off"
        );
        // it does nothing in colour mode or at a resolution that would pass 1200 dpi
        let colour = process_page(
            &scan,
            &Settings {
                mode: OutputMode::Color,
                smooth_glyphs: 2,
                ..base.clone()
            },
        );
        assert_eq!(colour[0].dpi, 100);
        let high = process_page(
            &scan,
            &Settings {
                dpi: 700,
                smooth_glyphs: 2,
                ..base
            },
        );
        assert_eq!(high[0].dpi, 700);
    }

    #[test]
    fn sanitized_bounds_everything() {
        let wild = Settings {
            dpi: 0,
            margins_mm: [1e9, f32::NAN, -5.0, f32::INFINITY],
            page_size_mm: Some((1e9, f32::NAN)),
            max_skew_deg: 1e9,
            manual_skew_deg: Some(1e9),
            sauvola_k: f32::NAN,
            rotate_quarters: 7,
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(wild.dpi, 36);
        assert_eq!(wild.margins_mm, [200.0, 5.0, 0.0, 5.0]);
        assert_eq!(wild.page_size_mm, None);
        assert_eq!(
            (
                wild.max_skew_deg,
                wild.manual_skew_deg,
                wild.rotate_quarters
            ),
            (15.0, Some(45.0), 3)
        );
        assert!(wild.sauvola_k.is_finite());
    }

    #[test]
    fn solid_black_page_is_not_deskewed() {
        let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(900, 1200, Rgb([0, 0, 0])));
        let pages = process_page(
            &img,
            &Settings {
                dpi: 150,
                split: SplitMode::Off,
                auto_orient: false,
                ..Settings::default()
            },
        );
        assert_eq!(pages[0].skew_deg, 0.0);
    }

    #[test]
    fn uneven_illumination_gives_no_black_frame_in_bw() {
        // Text on paper that darkens strongly toward one corner.
        let (w, h) = (900u32, 1200u32);
        let mut img = RgbImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let f = 1.0 - 0.55 * (y as f32 / h as f32) - 0.25 * (x as f32 / w as f32);
                let line = (y % 40) < 12
                    && (120..780).contains(&x)
                    && (150..1050).contains(&y)
                    && (x / 22) % 3 != 0;
                let v = if line { 60.0 * f } else { 235.0 * f };
                img.put_pixel(x, y, Rgb([v as u8, v as u8, (v * 0.95) as u8]));
            }
        }
        let st = Settings {
            dpi: 150,
            mode: OutputMode::BlackWhite,
            split: SplitMode::Off,
            auto_orient: false,
            deskew: false,
            ..Settings::default()
        };
        let pages = process_page(&DynamicImage::ImageRgb8(img), &st);
        let PageImage::Bw(bw) = &pages[0].image else {
            panic!("bw expected")
        };
        let (bw_w, bw_h) = (bw.w, bw.h);
        // Outer ring (margins) must be paper.
        let ring_ink: u64 = (0..bw_h)
            .flat_map(|y| (0..bw_w).map(move |x| (x, y)))
            .filter(|&(x, y)| x < 10 || y < 10 || x + 10 >= bw_w || y + 10 >= bw_h)
            .map(|(x, y)| bw.get(x, y) as u64)
            .sum();
        assert_eq!(ring_ink, 0, "black frame around the page");
        let ink_frac = bw.count_ink() as f64 / (bw_w as f64 * bw_h as f64);
        assert!((0.03..0.5).contains(&ink_frac), "ink fraction {ink_frac}");
    }

    /// Random tiny/odd images × random settings must never panic and must stay bounded.
    #[test]
    fn fuzz_no_panics() {
        let mut seed = 0x9E3779B97F4A7C15u64;
        let mut rnd = move |n: u64| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) % n
        };
        for it in 0..220 {
            let (w, h) = (1 + rnd(400) as u32, 1 + rnd(400) as u32);
            let kind = rnd(4);
            let mut img = RgbImage::new(w, h);
            for (x, y, p) in img.enumerate_pixels_mut() {
                let v = match kind {
                    0 => 255,
                    1 => rnd(256) as u8,
                    2 => {
                        if (y / 7) % 3 == 0 && (x / 5) % 2 == 0 {
                            20
                        } else {
                            235
                        }
                    }
                    _ => {
                        if rnd(50) == 0 {
                            0
                        } else {
                            250
                        }
                    }
                };
                *p = Rgb([v, v, v]);
            }
            let s = Settings {
                dpi: [36, 72, 100, 150, 300, 600][rnd(6) as usize],
                rotate_quarters: rnd(4) as u8,
                auto_orient: rnd(2) == 0,
                split: [SplitMode::Off, SplitMode::Auto, SplitMode::Middle][rnd(3) as usize],
                deskew: rnd(2) == 0,
                manual_skew_deg: (rnd(3) == 0).then(|| rnd(120) as f32 - 60.0),
                max_skew_deg: rnd(20) as f32,
                margins_mm: [rnd(30) as f32; 4],
                page_size_mm: (rnd(2) == 0).then(|| (rnd(300) as f32, rnd(300) as f32)),
                fit_width: rnd(2) == 0,
                fit_height: rnd(2) == 0,
                mode: [
                    OutputMode::Color,
                    OutputMode::Gray,
                    OutputMode::BlackWhite,
                    OutputMode::Mixed,
                    OutputMode::Hybrid,
                ][rnd(5) as usize],
                sauvola_k: rnd(100) as f32 / 100.0,
                despeckle: rnd(2) == 0,
                dewarp: rnd(2) == 0,
                dewarp_guides: if rnd(3) == 0 {
                    vec![(0..3)
                        .map(|k| (k as f32 / 2.0, rnd(100) as f32 / 50.0 - 0.5))
                        .collect()]
                } else {
                    Vec::new()
                },
                content_adjust_mm: [rnd(40) as f32 - 20.0; 4],
                align: (
                    [HAlign::Left, HAlign::Center, HAlign::Right][rnd(3) as usize],
                    [VAlign::Top, VAlign::Center, VAlign::Bottom][rnd(3) as usize],
                ),
                threshold: Threshold::ALL[rnd(Threshold::ALL.len() as u64) as usize],
                normalize_bg: rnd(2) == 0,
                output_dpi: (rnd(2) == 0).then(|| [10, 36, 72, 150][rnd(4) as usize]),
                picture_sensitivity: rnd(100) as f32 / 100.0,
                hybrid_bg_dpi: rnd(400) as u32,
                auto_invert: rnd(2) == 0,
                auto_levels: rnd(2) == 0,
                sharpen: rnd(300) as f32 / 100.0 - 0.5,
                dewarp_margin: rnd(2) == 1,
                smooth_glyphs: rnd(5) as u8,
                fold_shadow: rnd(2) == 1,
                fill_color: (rnd(2) == 1).then(|| [rnd(256) as u8, rnd(256) as u8, rnd(256) as u8]),
                right_to_left: rnd(2) == 1,
                remove_bg: rnd(2) == 1,
                denoise: rnd(150) as f32 / 100.0 - 0.25,
                deblur: rnd(150) as f32 / 100.0 - 0.25,
                punch_holes: rnd(2) == 0,
                fingers: rnd(2) == 0,
                remove_lines: rnd(2) == 0,
                sheet_erase_zones: vec![],
                no_picture_zones: vec![],
                sheet_no_picture_zones: vec![],
                auto_pictures: rnd(2) == 0,
                sheet_dewarp_guides: if rnd(3) == 0 {
                    vec![(0..3)
                        .map(|k| (k as f32 / 2.0, rnd(100) as f32 / 50.0 - 0.5))
                        .collect()]
                } else {
                    Vec::new()
                },
                sheet_orient_locked: rnd(5) == 0,
                sheet_turn_deg: if rnd(4) == 0 {
                    rnd(60) as f32 - 30.0
                } else {
                    0.0
                },
                auto_sheet_turn: rnd(4) == 0,
                sheet_work_mm: if rnd(4) == 0 {
                    Some([
                        rnd(100) as f32 - 20.0,
                        rnd(100) as f32 - 20.0,
                        rnd(300) as f32,
                        rnd(300) as f32,
                    ])
                } else {
                    None
                },
                sheet_split_frac: if rnd(4) == 0 {
                    Some(rnd(120) as f32 / 100.0 - 0.1)
                } else {
                    None
                },
                // includes values outside ±20 and a nan, which the settings check must absorb
                sheet_split_angle_deg: match rnd(5) {
                    0 => rnd(60) as f32 - 30.0,
                    1 => f32::NAN,
                    _ => 0.0,
                },
                sheet_keystone: [
                    rnd(40) as f32 - 20.0,
                    if rnd(6) == 0 { f32::NAN } else { 0.0 },
                ],
                page_keystone: [rnd(30) as f32 - 15.0, 0.0],
                part_settings: [None, None],
                page_ocr_zones: String::new(),
                page_ocr_ignore: String::new(),
                page_image_boxes: String::new(),
                sheet_picture_zones: if rnd(3) == 0 {
                    vec![[
                        rnd(300) as f32 - 50.0,
                        rnd(300) as f32 - 50.0,
                        rnd(200) as f32,
                        rnd(200) as f32,
                    ]]
                } else {
                    vec![]
                },
                picture_zones: if rnd(3) == 0 {
                    vec![[
                        rnd(200) as f32 - 20.0,
                        rnd(200) as f32 - 20.0,
                        rnd(150) as f32,
                        rnd(150) as f32,
                    ]]
                } else {
                    vec![]
                },
                erase_zones: if rnd(2) == 0 {
                    vec![[
                        rnd(50) as f32,
                        rnd(50) as f32,
                        rnd(80) as f32,
                        rnd(80) as f32,
                    ]]
                } else {
                    vec![]
                },
                dropout: Dropout::ALL[rnd(4) as usize],
                despeckle_strength: rnd(500) as f32 / 100.0,
                show_through: rnd(2) == 0,
                descreen: rnd(2) == 0,
                perspective: rnd(2) == 0,
                trim_background: rnd(2) == 0,
            };
            let pages = process_page(&DynamicImage::ImageRgb8(img), &s);
            assert!(!pages.is_empty() && pages.len() <= 2, "iteration {it}");
            for p in pages {
                assert!(p.image.width() >= 1 && p.image.height() >= 1);
                assert!(
                    p.image.width() < 12_000 && p.image.height() < 12_000,
                    "iteration {it}: {}x{}",
                    p.image.width(),
                    p.image.height()
                );
            }
        }
    }
}
