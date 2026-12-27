//! Shared orchestration used by the CLI and the GUI: process sheets in bounded
//! batches (so a 300-page colour book never sits in memory at once), OCR every
//! page, assemble the PDF, write files atomically.

use anyhow::{bail, Context, Result};
use image::DynamicImage;
use legatorocr_core::{process_page, Page, Settings, Word};
use legatorocr_ocr::OcrOptions;
use legatorocr_pdf::{Compress, PdfWriter};
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub mod altbin;
pub mod archive;
pub mod audit;
pub mod autolang;
pub mod autoretry;
pub mod backup;
pub mod bagit;
pub mod burst;
pub mod catalog;
pub mod certify;
pub mod checksums;
pub mod classify;
pub mod collation;
pub mod collection;
pub mod corrections;
pub mod djvu;
pub mod dnssd;
pub mod doctor;
pub mod docx;
pub mod doubtful;
pub mod efactura;
pub mod embedproject;
pub mod en16931;
pub mod epub;
pub mod epubverify;
pub mod eval;
pub mod explain;
pub mod extpdf;
pub mod files;
pub mod formfields;
pub mod fuzzy;
pub mod headings;
pub mod install;
pub mod integrity;
pub mod iso;
pub mod isolate;
pub mod langid;
pub mod markdown;
pub mod mcp;
pub mod memcap;
pub mod merkle;
pub mod mrz;
pub mod naming;
pub mod occurrencevote;
pub mod ocfl;
pub mod ocrcache;
pub mod ocrzones;
pub mod odt;
pub mod offline;
pub mod pdfapreflight;
pub mod pdfcrypt;
pub mod runninghead;
pub mod textrules;

/// Accurate mode of the built-in OCR (`--accurate`): three passes per line, averaged.
pub fn set_accurate(on: bool) {
    legatorocr_nocr::set_accurate(on);
}
pub mod articles;
pub mod fadgi;
pub mod figures;
pub mod package;
pub mod pades;
pub mod pagelang;
pub mod pagenum;
pub mod passages;
pub mod pdftools;
pub mod plugin;
pub mod profile;
pub mod profiles;
pub mod project;
pub mod proofsheet;
pub mod propagate;
pub mod provenance;
pub mod qa;
pub mod redact;
pub mod report;
pub mod reprocess;
pub mod retext;
pub mod rights;
pub mod rocyr;
pub mod ropost;
pub mod scantailor;
pub mod search;
pub mod sign;
pub mod tables;
pub mod tagstruct;
pub mod tei;
pub mod textcheck;
pub mod textdiff;
pub mod tsa;
pub mod update;
pub mod vectorize;
pub mod verifier;
pub mod verifypack;
pub mod viewlayers;
pub mod watch;
pub mod xmlmini;
pub mod zipcrypt;
pub mod zipmini;
pub use legatorocr_ocr as ocr;

pub use legatorocr_pdf::g4;
pub use legatorocr_pdf::LabelStyle;
pub use legatorocr_pdf::Meta as PdfMeta;
pub use legatorocr_pdf::{
    DEFAULT_PDFA_LEVEL, DEFAULT_PDFA_PART, DEFAULT_TAGGED, DEFAULT_TAGGED_STRUCT,
};

#[derive(Debug, Clone)]
pub struct PdfExport {
    /// JPEG quality for colour/gray pages; 0 = lossless Flate.
    pub quality: u8,
    /// Colour/gray page images above this resolution are downscaled to it (0 = keep as is);
    /// 1-bit pages are never touched. Set by [`plan_for_target`].
    pub max_dpi: u32,
    /// `Some` → run OCR and embed an invisible text layer.
    pub ocr: Option<OcrOptions>,
    pub title: Option<String>,
    /// Author / subject / keywords / creation time for the document information.
    pub meta: PdfMeta,
    /// One outline entry per source file (named after the file).
    pub bookmarks: bool,
    /// The first N pages are labelled i, ii, iii …; numbering restarts at 1 afterwards.
    pub front_matter: u32,
    /// PDF/A-2b structure: embedded font, XMP, sRGB output intent.
    pub pdfa: bool,
}

impl Default for PdfExport {
    fn default() -> Self {
        Self {
            quality: 80,
            max_dpi: 0,
            ocr: None,
            title: None,
            meta: PdfMeta::default(),
            bookmarks: false,
            front_matter: 0,
            pdfa: false,
        }
    }
}

/// Seconds since the Unix epoch now (honours `SOURCE_DATE_EPOCH` for reproducible builds).
pub fn now_unix() -> u64 {
    std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs())
        })
}

/// Pages kept from one sheet (each with its OCR words) and how many blank ones were skipped.
type SheetOutput = (Vec<(Page, Vec<Word>)>, usize, Option<String>);

/// One scanned sheet (may yield two pages when it is a spread).
#[derive(Debug, Clone)]
pub struct SheetInput {
    pub path: PathBuf,
    pub settings: Settings,
}

pub struct ExportJob<'a> {
    pub sheets: &'a [SheetInput],
    /// `None` → only run the pipeline (e.g. to save page images via `on_page`).
    pub pdf: Option<PdfExport>,
    pub skip_blank: bool,
    /// `true` → a sheet that cannot be read/processed is recorded in
    /// [`ExportResult::failed`] and the rest continues; `false` → first error aborts.
    pub keep_going: bool,
    /// `Some` → use Tesseract OSD to turn each sheet upright before processing
    /// (resolves 90° vs 270° and upside-down pages that the built-in test cannot).
    pub osd: Option<OcrOptions>,
    /// `true` → give every page the same size (the largest ordinary page; outliers
    /// still grow rather than get cropped). Costs a measuring pass over all sheets.
    pub uniform_size: bool,
    /// `Some` → run OCR for [`ExportResult::text`] / [`ExportResult::hocr`] even when no PDF
    /// text layer is wanted (the PDF's own OCR options win when both are set).
    pub text_ocr: Option<OcrOptions>,
    /// Drop a page that is (almost) identical to the previous kept page (double feed).
    pub skip_duplicates: bool,
    /// Blank pages become separators: the PDF is cut there into several documents
    /// ([`ExportResult::docs`]); the separators themselves are dropped.
    pub split_on_blank: bool,
    /// Pages with a readable Code 128 bar code are separators too; the code names the
    /// document that follows ([`ExportResult::doc_names`]).
    pub split_on_barcode: bool,
}

/// 96×128 grayscale thumbnail of a page, for duplicate detection.
pub fn page_thumb(pg: &Page) -> Vec<u8> {
    let g = pg.image.to_gray();
    image::imageops::resize(&g, 96, 128, image::imageops::FilterType::Triangle).into_raw()
}

/// Mean absolute difference (0–255) of two thumbnails; ≤ 2 means "the same page".
pub fn thumb_diff(a: &[u8], b: &[u8]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 255.0;
    }
    a.iter()
        .zip(b)
        .map(|(x, y)| (*x as i32 - *y as i32).unsigned_abs())
        .sum::<u32>() as f32
        / a.len() as f32
}

/// Pass 1 of uniform sizing: the common page size in mm, from the pages' natural sizes.
/// Pages more than 25 % larger than the median are treated as outliers.
pub fn measure_uniform_size(
    sheets: &[SheetInput],
    osd: Option<&OcrOptions>,
    cancel: &AtomicBool,
) -> Result<Option<(f32, f32)>> {
    let sizes: Vec<Vec<(f32, f32)>> = sheets
        .par_iter()
        .map(|sheet| {
            if cancel.load(Ordering::Relaxed) {
                bail!("cancelled");
            }
            // an unreadable sheet is reported by the main pass (honouring keep_going), not here
            let Ok(img) = load_image(&sheet.path) else {
                return Ok(Vec::new());
            };
            let (img, settings) = orient_with_osd(img, &sheet.settings, osd);
            Ok(legatorocr_core::measure_page(&img, &settings)
                .into_iter()
                .flatten()
                .collect())
        })
        .collect::<Result<_>>()?;
    let all: Vec<(f32, f32)> = sizes.into_iter().flatten().collect();
    if all.is_empty() {
        return Ok(None);
    }
    let median = |mut v: Vec<f32>| {
        v.sort_by(|a, b| a.total_cmp(b));
        v[v.len() / 2]
    };
    let (mw, mh) = (
        median(all.iter().map(|s| s.0).collect()),
        median(all.iter().map(|s| s.1).collect()),
    );
    let fit = all.iter().filter(|s| s.0 <= mw * 1.25 && s.1 <= mh * 1.25);
    Ok(Some(
        fit.fold((mw, mh), |(w, h), s| (w.max(s.0), h.max(s.1))),
    ))
}

#[derive(Debug, Default)]
pub struct ExportResult {
    /// Sheets that failed (path, message) when `keep_going` was set.
    pub failed: Vec<(PathBuf, String)>,
    pub pdf: Option<Vec<u8>>,
    pub pages: usize,
    pub words: usize,
    pub skipped_blank: usize,
    /// Plain text of all pages (pages separated by form feed) when OCR ran.
    pub text: Option<String>,
    /// Same text with a blank line between paragraphs (for DOCX).
    pub paragraph_text: Option<String>,
    /// Running heads, feet and page numbers taken out of the text (`--drop-running-heads`): page, line.
    pub running_heads: Vec<(usize, String)>,
    /// hOCR document when OCR ran.
    pub hocr: Option<String>,
    /// ALTO v4 XML of all pages (with `--ocr`).
    pub alto: Option<String>,
    /// One complete PAGE XML document per page (with `--ocr`).
    pub page_xml: Vec<String>,
    /// Structured JSON (pages, words with boxes and confidences) when OCR ran.
    pub json: Option<String>,
    /// Consecutive duplicate pages dropped.
    pub skipped_duplicates: usize,
    /// Words removed by `--redact`.
    pub redacted: usize,
    /// DjVu document of all pages when `djvu::begin` was called before the run.
    pub djvu: Option<Vec<u8>>,
    /// Fillable fields written by `--form-fields`.
    pub form_fields: usize,
    /// Per page, tables and paragraphs found from the word positions (for the Word export).
    pub docx_blocks: Option<Vec<Vec<docx::Block>>>,
    /// With OCR: per kept page, the recognised words (after any hand correction) and the page size,
    /// to make the text files again after a correction without reading the pictures again.
    pub page_texts: Vec<retext::PageText>,
    /// With `tei::set_facsimile_dir`: per page, the image written for the facsimile and the
    /// blocks with their rectangles (for `tei::render_facs`).
    pub tei_facs: Vec<tei::FacsPage>,
    /// With `split_on_blank`: one PDF per document (then `pdf` is `None`).
    pub docs: Vec<Vec<u8>>,
    /// Bar-code text that opened each entry of `docs` (None before the first separator).
    pub doc_names: Vec<Option<String>>,
}

/// Lowest JPEG quality the size target may use.
pub const TARGET_MIN_QUALITY: u8 = 40;
/// Lowest effective resolution (dpi) the size target may downscale colour/gray pages to.
pub const TARGET_MIN_DPI: u32 = 150;

/// What [`plan_for_target`] decided for a PDF size target.
#[derive(Debug, Clone, PartialEq)]
pub struct TargetPlan {
    /// JPEG quality to use (`TARGET_MIN_QUALITY..=95`).
    pub quality: u8,
    /// Resolution cap for colour/gray pages (0 = none; otherwise `>= TARGET_MIN_DPI`).
    pub max_dpi: u32,
    /// The estimate stays within the target.
    pub met: bool,
    /// Estimated size of the whole PDF with these settings, in bytes.
    pub estimate_bytes: u64,
    /// When `met` is false: why the target could not be reached (for the log / result).
    pub note: Option<String>,
}

impl TargetPlan {
    /// One line for the log: the chosen settings, and the reason when the target was missed.
    pub fn summary(&self, target_bytes: u64) -> String {
        let dpi = if self.max_dpi == 0 {
            String::new()
        } else {
            format!(", pages capped at {} dpi", self.max_dpi)
        };
        let mb = |b: u64| b as f64 / 1e6;
        let head = format!(
            "JPEG quality {}{dpi} (estimated {:.1} MB, target {:.1} MB)",
            self.quality,
            mb(self.estimate_bytes),
            mb(target_bytes)
        );
        match &self.note {
            Some(n) if !self.met => format!("{head}; target NOT met: {n}"),
            _ => head,
        }
    }
}

/// Estimated PDF size for `total` sheets from a sample exported with these settings.
fn estimate_pdf_bytes(
    sample: &[SheetInput],
    total: usize,
    osd: Option<&OcrOptions>,
    quality: u8,
    max_dpi: u32,
    cancel: &AtomicBool,
) -> Result<u64> {
    let job = ExportJob {
        sheets: sample,
        pdf: Some(PdfExport {
            quality,
            max_dpi,
            ..Default::default()
        }),
        skip_blank: false,
        keep_going: true,
        osd: osd.cloned(),
        uniform_size: false,
        text_ocr: None,
        skip_duplicates: false,
        split_on_blank: false,
        split_on_barcode: false,
    };
    let res = run_export(&job, cancel, &|_, _| {}, &|_, _| {})?;
    let bytes = res.pdf.map_or(0, |p| p.len() as u64);
    Ok((bytes as f64 / res.pages.max(1) as f64 * total as f64) as u64)
}

/// Choose the PDF settings whose file is expected to stay within `target_bytes`.
///
/// Up to 6 evenly spaced sheets are exported at each step of a ladder and the size is
/// extrapolated to all sheets. First only the JPEG quality is lowered (95 down to
/// [`TARGET_MIN_QUALITY`]); when that is not enough, colour/gray pages are also downscaled
/// step by step (300, 250, 200, 170 dpi, then [`TARGET_MIN_DPI`] at the minimum quality),
/// re-estimating each time. 1-bit pages (CCITT/JBIG2 candidates, already small) are never
/// resampled. The first step that fits wins, so a smaller target never yields a larger
/// estimate. When nothing fits, the most aggressive step is returned with `met == false`
/// and a `note` that tells why.
pub fn plan_for_target(
    sheets: &[SheetInput],
    osd: Option<&OcrOptions>,
    target_bytes: u64,
    cancel: &AtomicBool,
) -> Result<TargetPlan> {
    if sheets.is_empty() {
        bail!("no pages to export");
    }
    let n = sheets.len().min(6);
    let sample: Vec<SheetInput> = (0..n)
        .map(|i| sheets[i * sheets.len() / n].clone())
        .collect();
    let mut steps: Vec<(u8, u32)> = [95u8, 90, 85, 80, 70, 60, 50, TARGET_MIN_QUALITY]
        .iter()
        .map(|&q| (q, 0))
        .collect();
    steps.extend([(60, 300), (55, 250), (50, 200), (45, 170)]);
    steps.push((TARGET_MIN_QUALITY, TARGET_MIN_DPI));
    let mut first = None;
    let mut last = (0u8, 0u32, 0u64);
    for (q, dpi) in steps {
        let est = estimate_pdf_bytes(&sample, sheets.len(), osd, q, dpi, cancel)?;
        first.get_or_insert(est);
        last = (q, dpi, est);
        if est <= target_bytes {
            return Ok(TargetPlan {
                quality: q,
                max_dpi: dpi,
                met: true,
                estimate_bytes: est,
                note: None,
            });
        }
    }
    let (quality, max_dpi, estimate_bytes) = last;
    let first = first.unwrap_or(estimate_bytes);
    let note = if estimate_bytes as f64 > first as f64 * 0.99 {
        format!(
            "the pages are 1-bit or already at or below {TARGET_MIN_DPI} dpi, so neither JPEG \
             quality nor resolution can make the file smaller (estimated {:.1} MB)",
            estimate_bytes as f64 / 1e6
        )
    } else {
        format!(
            "even at the lowest allowed settings (JPEG quality {TARGET_MIN_QUALITY}, \
             {TARGET_MIN_DPI} dpi) the estimate is {:.1} MB; quality and resolution are not \
             lowered further",
            estimate_bytes as f64 / 1e6
        )
    };
    Ok(TargetPlan {
        quality,
        max_dpi,
        met: false,
        estimate_bytes,
        note: Some(note),
    })
}

/// The JPEG quality part of [`plan_for_target`] (kept for callers that only need a quality).
pub fn quality_for_target(
    sheets: &[SheetInput],
    osd: Option<&OcrOptions>,
    target_bytes: u64,
    cancel: &AtomicBool,
) -> Result<u8> {
    Ok(plan_for_target(sheets, osd, target_bytes, cancel)?.quality)
}

/// Sheets whose natural page size differs clearly from the book's typical size:
/// width or height further than `max(6 %, 3·MAD, 5 mm)` from the median. Needs at
/// least 5 measured pages; returns indices into `sizes` (None entries are ignored).
pub fn outlier_indices(sizes: &[Option<(f32, f32)>]) -> Vec<usize> {
    let known: Vec<(usize, (f32, f32))> = sizes
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            s.filter(|(w, h)| w.is_finite() && h.is_finite())
                .map(|s| (i, s))
        })
        .collect();
    if known.len() < 5 {
        return Vec::new();
    }
    let median = |mut v: Vec<f32>| {
        v.sort_by(|a, b| a.total_cmp(b));
        v[v.len() / 2]
    };
    let spread = |vals: Vec<f32>| {
        let m = median(vals.clone());
        let mad = median(vals.iter().map(|v| (v - m).abs()).collect());
        (m, (0.06 * m).max(3.0 * 1.4826 * mad).max(5.0))
    };
    let (mw, tw) = spread(known.iter().map(|k| k.1 .0).collect());
    let (mh, th) = spread(known.iter().map(|k| k.1 .1).collect());
    known
        .into_iter()
        .filter(|(_, (w, h))| (w - mw).abs() > tw || (h - mh).abs() > th)
        .map(|(i, _)| i)
        .collect()
}

/// Measure every sheet and report the outliers as `(sheet index, (width_mm, height_mm))`.
/// Unreadable sheets are skipped (they show up when exporting).
pub fn find_outliers(
    sheets: &[SheetInput],
    osd: Option<&OcrOptions>,
    cancel: &AtomicBool,
) -> Result<Vec<(usize, (f32, f32))>> {
    let sizes: Vec<Option<(f32, f32)>> = sheets
        .par_iter()
        .map(|sheet| {
            if cancel.load(Ordering::Relaxed) {
                bail!("cancelled");
            }
            let Ok(img) = load_image(&sheet.path) else {
                return Ok(None);
            };
            let (img, settings) = orient_with_osd(img, &sheet.settings, osd);
            // a split sheet is judged by its larger half
            Ok(legatorocr_core::measure_page(&img, &settings)
                .into_iter()
                .flatten()
                .max_by(|a, b| (a.0 * a.1).total_cmp(&(b.0 * b.1))))
        })
        .collect::<Result<_>>()?;
    Ok(outlier_indices(&sizes)
        .into_iter()
        .filter_map(|i| sizes[i].map(|s| (i, s)))
        .collect())
}

/// Save a processed page as an image file. PNG gets its resolution (`pHYs`);
/// black & white TIFF is written Group 4 compressed (a typical page is ~30 KB);
/// everything else goes through the `image` crate.
/// The image boxes of a page cut out of the processed page as PNG pictures, with the pixel
/// rectangle each one covers. A box that falls outside the page is skipped.
fn cut_images(pg: &Page, boxes: &[ocrzones::Rect]) -> Vec<(docx::Rect, docx::Image)> {
    let (pw, ph) = (pg.image.width(), pg.image.height());
    let mut out = Vec::new();
    for b in boxes {
        let Some((x, y, w, h)) = ocrzones::px_box(b, pg.dpi, pw, ph) else {
            continue;
        };
        let crop = pg.image.to_dynamic().crop_imm(x, y, w, h);
        let mut buf = std::io::Cursor::new(Vec::new());
        if crop.write_to(&mut buf, image::ImageFormat::Png).is_err() {
            continue;
        }
        let png = png_with_dpi(buf.into_inner(), pg.dpi);
        let k = 25.4 / pg.dpi.max(1) as f32;
        let cx = (x + w / 2) as f32 / pw.max(1) as f32;
        out.push((
            docx::Rect { x, y, w, h },
            docx::Image {
                png,
                w_mm: w as f32 * k,
                h_mm: h as f32 * k,
                align: if cx < 0.4 {
                    0
                } else if cx > 0.6 {
                    2
                } else {
                    1
                },
            },
        ));
    }
    out
}

pub fn save_page_image(pg: &Page, path: &Path) -> Result<()> {
    save_page_image_q(pg, path, 90)
}

/// Like [`save_page_image`], with the JPEG quality (1–100) used for `.jpg` / `.jpeg`.
/// JPEG files carry the page's resolution in their JFIF header.
pub fn save_page_image_q(pg: &Page, path: &Path, jpeg_quality: u8) -> Result<()> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match profile::time("encode-image", || encode_page_image(pg, &ext, jpeg_quality))? {
        Some(bytes) => write_atomic(path, &bytes),
        None => {
            profile::time("save-image", || pg.image.to_dynamic().save(path))?;
            Ok(())
        }
    }
}

/// The exact bytes [`save_page_image_q`] writes for extension `ext` (lower case: `png`, `tif`,
/// `tiff`, `jpg`, `jpeg`); `None` for any other extension, which the `image` crate writes itself.
pub fn encode_page_image(pg: &Page, ext: &str, jpeg_quality: u8) -> Result<Option<Vec<u8>>> {
    let bytes = match (&pg.image, ext) {
        (legatorocr_core::PageImage::Bw(b), "tif" | "tiff") => {
            legatorocr_pdf::g4::tiff_g4(b, pg.dpi)
        }
        (img, "png") => {
            let mut buf = std::io::Cursor::new(Vec::new());
            img.to_dynamic()
                .write_to(&mut buf, image::ImageFormat::Png)?;
            png_with_dpi(buf.into_inner(), pg.dpi)
        }
        (img, "jpg" | "jpeg") => {
            use image::codecs::jpeg::{JpegEncoder, PixelDensity};
            let mut buf = Vec::new();
            let mut enc = JpegEncoder::new_with_quality(&mut buf, jpeg_quality.clamp(1, 100));
            enc.set_pixel_density(PixelDensity::dpi(pg.dpi.min(u16::MAX as u32) as u16));
            match img {
                legatorocr_core::PageImage::Rgb(i) => enc.encode(
                    i.as_raw(),
                    i.width(),
                    i.height(),
                    image::ExtendedColorType::Rgb8,
                )?,
                other => {
                    let g = other.to_gray();
                    enc.encode(
                        g.as_raw(),
                        g.width(),
                        g.height(),
                        image::ExtendedColorType::L8,
                    )?
                }
            }
            buf
        }
        _ => return Ok(None),
    };
    Ok(Some(bytes))
}

/// Insert a `pHYs` chunk (pixels per metre) right after IHDR.
fn png_with_dpi(png: Vec<u8>, dpi: u32) -> Vec<u8> {
    const IHDR_END: usize = 8 + 25; // signature + IHDR chunk (4+4+13+4)
    if png.len() < IHDR_END || &png[12..16] != b"IHDR" {
        return png;
    }
    let ppm = (dpi as f64 / 0.0254).round() as u32;
    let mut data = Vec::with_capacity(9);
    data.extend_from_slice(&ppm.to_be_bytes());
    data.extend_from_slice(&ppm.to_be_bytes());
    data.push(1); // unit: metre
    let mut crc = flate2::Crc::new();
    crc.update(b"pHYs");
    crc.update(&data);
    let mut chunk = Vec::with_capacity(21);
    chunk.extend_from_slice(&9u32.to_be_bytes());
    chunk.extend_from_slice(b"pHYs");
    chunk.extend_from_slice(&data);
    chunk.extend_from_slice(&crc.sum().to_be_bytes());
    let mut out = png[..IHDR_END].to_vec();
    out.extend_from_slice(&chunk);
    out.extend_from_slice(&png[IHDR_END..]);
    out
}

/// Page `index` (0-based) of a multi-page TIFF, as an 8-bit image.
fn load_tiff_frame(path: &Path, index: u32) -> Result<DynamicImage> {
    use tiff::decoder::{Decoder, DecodingResult, Limits};
    use tiff::ColorType;
    let f = std::fs::File::open(path)?;
    let mut d = Decoder::new(std::io::BufReader::new(f))?.with_limits(Limits::default());
    d.seek_to_image(index as usize)
        .with_context(|| format!("page {} not found", index + 1))?;
    let (w, h) = d.dimensions()?;
    if (w as u64) * (h as u64) > 400_000_000 {
        bail!("page is too large ({w}×{h})");
    }
    let ct = d.colortype()?;
    let data = d.read_image()?;
    let to8 = |v: DecodingResult| -> Result<Vec<u8>> {
        Ok(match v {
            DecodingResult::U8(v) => v,
            DecodingResult::U16(v) => v.into_iter().map(|x| (x >> 8) as u8).collect(),
            _ => bail!("unsupported TIFF sample format"),
        })
    };
    let raw = to8(data)?;
    let bad = || anyhow::anyhow!("TIFF page data has the wrong size");
    Ok(match ct {
        ColorType::Gray(1) => {
            // packed bits, rows padded to bytes; 0 = black (the common case)
            let rb = (w as usize).div_ceil(8);
            if raw.len() < rb * h as usize {
                return Err(bad());
            }
            let mut g = image::GrayImage::new(w, h);
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let bit = raw[y * rb + x / 8] >> (7 - x % 8) & 1;
                    g.put_pixel(
                        x as u32,
                        y as u32,
                        image::Luma([if bit == 1 { 255 } else { 0 }]),
                    );
                }
            }
            DynamicImage::ImageLuma8(g)
        }
        ColorType::Gray(8) | ColorType::Gray(16) => {
            DynamicImage::ImageLuma8(image::GrayImage::from_raw(w, h, raw).ok_or_else(bad)?)
        }
        ColorType::RGB(8) | ColorType::RGB(16) => {
            DynamicImage::ImageRgb8(image::RgbImage::from_raw(w, h, raw).ok_or_else(bad)?)
        }
        ColorType::RGBA(8) | ColorType::RGBA(16) => {
            // flatten onto white, like load_image does for other formats
            let rgba = image::RgbaImage::from_raw(w, h, raw).ok_or_else(bad)?;
            let mut out = image::RgbImage::from_pixel(w, h, image::Rgb([255, 255, 255]));
            for (o, p) in out.pixels_mut().zip(rgba.pixels()) {
                let a = p[3] as u32;
                for c in 0..3 {
                    o[c] = ((p[c] as u32 * a + 255 * (255 - a)) / 255) as u8;
                }
            }
            DynamicImage::ImageRgb8(out)
        }
        other => bail!("unsupported TIFF colour type {other:?}"),
    })
}

/// Parsed PDFs, kept for the pages of one book (a few at a time).
type CachedPdf = (
    PathBuf,
    u64,
    u64,
    std::sync::Arc<legatorocr_pdf::reader::PdfDoc>,
);
static PDF_PASSWORD: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());

/// Password for encrypted PDFs (user or owner password); the empty one is always tried as well.
/// Cached documents opened with another password are dropped.
pub fn set_pdf_password(pw: &str) {
    let mut g = PDF_PASSWORD.lock().unwrap();
    if g.as_slice() != pw.as_bytes() {
        *g = pw.as_bytes().to_vec();
        PDF_CACHE.lock().unwrap().clear();
    }
}

/// The password set with [`set_pdf_password`].
pub fn pdf_password() -> Vec<u8> {
    PDF_PASSWORD.lock().unwrap().clone()
}

static PDF_CACHE: std::sync::Mutex<Vec<CachedPdf>> = std::sync::Mutex::new(Vec::new());

/// The parsed PDF at `path` (cached by path, size and modification time).
pub fn pdf_doc(path: &Path) -> Result<std::sync::Arc<legatorocr_pdf::reader::PdfDoc>> {
    let meta = std::fs::metadata(path).with_context(|| path.display().to_string())?;
    let stamp = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as u64);
    if let Some((_, _, _, d)) = PDF_CACHE
        .lock()
        .unwrap()
        .iter()
        .find(|(p, l, m, _)| p == path && *l == meta.len() && *m == stamp)
    {
        return Ok(d.clone());
    }
    let doc = std::sync::Arc::new(
        legatorocr_pdf::reader::PdfDoc::open_file_with_password(path, &pdf_password())
            .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?,
    );
    let mut c = PDF_CACHE.lock().unwrap();
    c.retain(|(p, ..)| p != path);
    if c.len() >= 3 {
        c.remove(0);
    }
    c.push((path.to_path_buf(), meta.len(), stamp, doc.clone()));
    Ok(doc)
}

/// Pages in a PDF; 1 when it cannot be read (the error then shows up when the page is loaded).
pub fn pdf_page_count(path: &Path) -> u32 {
    match pdf_doc(path) {
        Ok(d) => d.page_count().max(1) as u32,
        Err(_) => extpdf::page_count(path).unwrap_or(1),
    }
}

fn load_pdf_page(path: &Path, index: u32) -> Result<DynamicImage> {
    match load_pdf_page_builtin(path, index) {
        Ok(i) => Ok(i),
        Err(own) => extpdf::rasterize(path, index + 1)
            .map_err(|ext| anyhow::anyhow!("{own:#} (and no external renderer helped: {ext:#})")),
    }
}

fn load_pdf_page_builtin(path: &Path, index: u32) -> Result<DynamicImage> {
    let doc = pdf_doc(path)?;
    if (index as usize) >= doc.page_count() {
        bail!(
            "{}: the PDF has {} page(s), page {} was requested",
            path.display(),
            doc.page_count(),
            index + 1
        );
    }
    let page = doc
        .page_image(index as usize)
        .map_err(|e| anyhow::anyhow!("{} page {}: {e}", path.display(), index + 1))?;
    Ok(page.image)
}

/// Open an image the way a person sees it: EXIF orientation applied (phone and
/// camera JPEGs), transparency flattened onto white.
pub fn load_image(path: &Path) -> Result<DynamicImage> {
    let img = if isolate::enabled() {
        isolate::decode(path, &pdf_password())?
    } else {
        load_image_direct(path)?
    };
    match plugin::current() {
        Some(p) => plugin::run(&p, &img).with_context(|| format!("plugin on {}", path.display())),
        None => Ok(img),
    }
}

/// [`load_image`] in this process (what the isolated worker runs).
pub fn load_image_direct(path: &Path) -> Result<DynamicImage> {
    let (base, frame) = files::split_frame(path);
    if files::is_pdf(&base) {
        return load_pdf_page(&base, frame.unwrap_or(1) - 1);
    }
    if let Some(n) = frame {
        return load_tiff_frame(&base, n - 1);
    }
    use image::{ImageDecoder, ImageReader};
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    // Bounded, so a hostile or corrupt header cannot request tens of gigabytes.
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(3 << 30);
    limits.max_image_width = Some(60_000);
    limits.max_image_height = Some(60_000);
    reader.limits(limits);
    let mut dec = reader.into_decoder()?;
    // `max_alloc` is only advisory for the buffer the picture itself needs (60 000 x 60 000 x 3 is
    // 10.8 GB and would abort the process): refuse it here with a message instead.
    if dec.total_bytes() > (3u64 << 30) {
        let (w, h) = dec.dimensions();
        bail!(
            "the picture is too large to open: {w} x {h} pixels needs {} GB of memory (limit 3 GB)",
            dec.total_bytes() >> 30
        );
    }
    let orientation = dec
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(dec)?;
    img.apply_orientation(orientation);
    if img.color().has_alpha() {
        let mut rgb = image::RgbImage::new(img.width(), img.height());
        for (o, p) in rgb.pixels_mut().zip(img.to_rgba8().pixels()) {
            let a = p[3] as u32;
            for c in 0..3 {
                o[c] = ((p[c] as u32 * a + 255 * (255 - a) + 127) / 255) as u8;
            }
        }
        img = DynamicImage::ImageRgb8(rgb);
    }
    Ok(img)
}

/// Apply OSD-detected rotation to a freshly loaded sheet. Returns the (possibly
/// rotated) image and the settings to use for it (built-in orientation guess
/// is switched off once OSD has decided).
pub fn orient_with_osd(
    img: DynamicImage,
    settings: &Settings,
    osd: Option<&OcrOptions>,
) -> (DynamicImage, Settings) {
    let mut s = settings.clone();
    let Some(o) = osd else { return (img, s) };
    // a sheet turned by hand keeps the user's turn: stacking an automatic one on top of it made a
    // 90 degree click land on 180 (and a way back to 0 impossible)
    if s.sheet_orient_locked || !s.rotate_quarters.is_multiple_of(4) {
        return (img, s);
    }
    match legatorocr_ocr::detect_rotation(&img, o) {
        Ok(Some(deg)) => {
            s.auto_orient = false;
            // `rotate_quarters` is applied first by the pipeline.
            s.rotate_quarters = (s.rotate_quarters + (deg / 90) as u8) % 4;
            (img, s)
        }
        _ => (img, s),
    }
}

/// Check that the OCR engine runs and every requested language is installed.
/// Returns the engine's version string.
pub fn check_ocr(o: &OcrOptions) -> Result<String> {
    let lang = legatorocr_ocr::canonical_lang(&o.lang);
    if !legatorocr_ocr::valid_lang(&lang) {
        bail!(
            "invalid OCR language list '{}' (expected e.g. 'eng' or 'ron+eng')",
            o.lang
        );
    }
    let v = legatorocr_ocr::check_engine(o)?;
    let installed = legatorocr_ocr::list_languages(o)?;
    for l in lang.split('+') {
        if !installed.iter().any(|i| i == l) {
            bail!(
                "OCR language '{l}' is not installed for {v} (installed: {}). To add it: {}",
                installed.join(", "),
                legatorocr_ocr::install_hint(l)
            );
        }
    }
    Ok(v)
}

/// Run the pipeline over all sheets.
///
/// * `on_page(sheet_index, &page)` is called from worker threads for every
///   page that will be kept (use it to save processed images).
/// * `progress(done_sheets, total_sheets)` is called after each sheet.
/// * Setting `cancel` aborts with an error whose text is `cancelled`.
pub fn run_export(
    job: &ExportJob,
    cancel: &AtomicBool,
    on_page: &(dyn Fn(usize, &Page) + Sync),
    progress: &(dyn Fn(usize, usize) + Sync),
) -> Result<ExportResult> {
    let total = job.sheets.len();
    if total == 0 {
        bail!("no pages to export");
    }
    let new_writer = || {
        job.pdf.as_ref().map(|p| {
            let mut w = PdfWriter::new(if p.quality == 0 {
                Compress::Flate
            } else {
                Compress::Jpeg(p.quality.min(100))
            });
            if let Some(t) = &p.title {
                w.set_title(t);
            }
            w.set_meta(p.meta.clone());
            w.set_pdfa(p.pdfa);
            w.set_max_image_dpi(p.max_dpi);
            w
        })
    };
    let mut writer = new_writer();
    let mut last_thumb: Option<Vec<u8>> = None;
    let mut cur_name: Option<String> = None;
    let mut last_src: Option<String> = None;
    let mut printed_nums: Vec<Option<u32>> = Vec::new();
    let ocr_opts = job
        .pdf
        .as_ref()
        .and_then(|p| p.ocr.as_ref())
        .or(job.text_ocr.as_ref());
    let mut texts: Vec<String> = Vec::new();
    let mut par_texts: Vec<String> = Vec::new();
    let mut hocr_pages: Vec<String> = Vec::new();
    let mut alto_pages: Vec<String> = Vec::new();
    let mut page_xml_docs: Vec<String> = Vec::new();
    let mut json_pages: Vec<String> = Vec::new();
    let mut block_pages: Vec<Vec<docx::Block>> = Vec::new();
    let mut page_texts: Vec<retext::PageText> = Vec::new();
    let mut facs_pages: Vec<tei::FacsPage> = Vec::new();
    let facs_dir = tei::facsimile_dir();
    // Pass 1 (optional): a common page size for the whole book.
    let uniform = if job.uniform_size {
        measure_uniform_size(job.sheets, job.osd.as_ref(), cancel)?
    } else {
        None
    };
    let done = AtomicUsize::new(0);
    let batch = memcap::batch_size(
        rayon::current_num_threads().max(2),
        memcap::largest(
            &job.sheets
                .iter()
                .map(|s| s.path.clone())
                .collect::<Vec<_>>(),
        ),
    );
    let mut res = ExportResult::default();
    // with keep_going a page whose OCR fails is kept (without text layer) and reported, instead of
    // the whole sheet and its other pages being thrown away
    let ocr_warnings: std::sync::Mutex<Vec<(PathBuf, String)>> = std::sync::Mutex::new(Vec::new());

    for (b, chunk) in job.sheets.chunks(batch).enumerate() {
        let base = b * batch;
        let outs: Vec<Result<SheetOutput>> = chunk
            .par_iter()
            .enumerate()
            .map(|(i, sheet)| {
                if cancel.load(Ordering::Relaxed) {
                    bail!("cancelled");
                }
                let img = profile::time("load", || load_image(&sheet.path))
                    .with_context(|| format!("reading {}", sheet.path.display()))?;
                qa::record(base + i, &sheet.path, &img);
                let quarters_before = sheet.settings.rotate_quarters;
                let (img, mut settings) = profile::time("orientation", || {
                    orient_with_osd(img, &sheet.settings, job.osd.as_ref())
                });
                if settings.page_size_mm.is_none() {
                    settings.page_size_mm = uniform;
                }
                // separator sheets are recognised on the scan itself (before cropping or
                // binarising can damage thin bars); sideways sheets are tried too
                if job.split_on_barcode {
                    let g = img.to_luma8();
                    let code = legatorocr_core::barcode::decode(&g).or_else(|| {
                        legatorocr_core::barcode::decode(&image::imageops::rotate90(&g))
                    });
                    if code.is_some() {
                        progress(done.fetch_add(1, Ordering::Relaxed) + 1, total);
                        return Ok((Vec::new(), 0, code));
                    }
                }
                let mut kept = Vec::new();
                let mut skipped = 0;
                for (seq, pg) in profile::time("clean-up", || process_page(&img, &settings))
                    .into_iter()
                    .enumerate()
                {
                    let dropped = job.skip_blank && pg.blank && !job.split_on_blank;
                    explain::record(
                        base + i,
                        seq,
                        &sheet.path,
                        &pg,
                        &settings,
                        quarters_before,
                        !dropped,
                    );
                    // with split_on_blank a blank sheet is a separator: it must reach the splitter
                    if dropped {
                        skipped += 1;
                        continue;
                    }
                    on_page(base + i, &pg);
                    // the OCR regions drawn on this page alone (not on the other half of the sheet)
                    let _page_regions = settings
                        .part_settings
                        .get(pg.split_index.unwrap_or(0) as usize)
                        .and_then(|p| p.as_deref())
                        .and_then(|p| {
                            // the text inside an image box is not recognised: it is a picture
                            let ign = [p.page_ocr_ignore.as_str(), p.page_image_boxes.as_str()]
                                .iter()
                                .filter(|t| !t.trim().is_empty())
                                .copied()
                                .collect::<Vec<_>>()
                                .join("; ");
                            ocrzones::for_page(&p.page_ocr_zones, &ign)
                        });
                    let words = match ocr_opts {
                        Some(o) => {
                            if cancel.load(Ordering::Relaxed) {
                                bail!("cancelled");
                            }
                            let per_page;
                            let o = match pagelang::for_page(base + i + 1) {
                                Some(lang) => {
                                    per_page = OcrOptions { lang, ..o.clone() };
                                    &per_page
                                }
                                None => o,
                            };
                            match profile::time("ocr", || ocrcache::recognize(&pg.image, pg.dpi, o))
                            {
                                Ok(w) => retry_on_content(&pg, w, |img, dpi| {
                                    ocrcache::recognize(img, dpi, o).ok()
                                }),
                                Err(e) if job.keep_going => {
                                    ocr_warnings.lock().unwrap().push((
                                        sheet.path.clone(),
                                        format!("OCR failed, page kept without text layer: {e}"),
                                    ));
                                    Vec::new()
                                }
                                Err(e) => {
                                    return Err(anyhow::Error::new(e)
                                        .context(format!("OCR of {}", sheet.path.display())))
                                }
                            }
                        }
                        None => Vec::new(),
                    };
                    let (pg, words) = match ocr_opts {
                        Some(o) if altbin::enabled() => {
                            altbin::choose(pg, words, &img, &settings, seq, |p| {
                                profile::time("ocr", || ocrcache::recognize(&p.image, p.dpi, o))
                            })
                        }
                        _ => (pg, words),
                    };
                    let (pg, words) = match ocr_opts {
                        Some(o) if autoretry::enabled() => {
                            let lang =
                                pagelang::for_page(base + i + 1).unwrap_or_else(|| o.lang.clone());
                            let o = OcrOptions { lang, ..o.clone() };
                            let r = autoretry::refine(
                                base + i,
                                seq,
                                pg,
                                words,
                                &img,
                                &settings,
                                |p, d| {
                                    profile::time("ocr", || ocrcache::recognize(&p.image, d, &o))
                                },
                            );
                            if let Some(n) = autoretry::note(base + i, seq) {
                                explain::append(base + i, seq, &n);
                            }
                            r
                        }
                        _ => (pg, words),
                    };
                    // hand-corrected text (--apply-text) goes onto the words of this page
                    let words = if corrections::enabled() {
                        corrections::apply_page(base + i, pg.split_index, words)
                    } else {
                        words
                    };
                    kept.push((pg, words));
                }
                progress(done.fetch_add(1, Ordering::Relaxed) + 1, total);
                Ok((kept, skipped, None))
            })
            .collect();
        for (i, out) in outs.into_iter().enumerate() {
            let (pages, skipped, sheet_code) = match out {
                Ok(v) => v,
                Err(e) if job.keep_going && e.to_string() != "cancelled" => {
                    res.failed.push((chunk[i].path.clone(), short_chain(&e)));
                    progress(done.fetch_add(1, Ordering::Relaxed) + 1, total);
                    continue;
                }
                Err(e) => return Err(e),
            };
            res.skipped_blank += skipped;
            if sheet_code.is_some() {
                if let Some(w) = writer.take().filter(|w| w.page_count() > 0) {
                    res.docs.push(w.finish());
                    res.doc_names.push(cur_name.take());
                }
                cur_name = sheet_code;
                writer = new_writer();
                last_thumb = None;
                last_src = None;
                continue;
            }
            for (mut pg, mut words) in pages {
                if redact::enabled() {
                    res.redacted += redact::apply(&mut pg, &mut words);
                }
                if job.split_on_blank && pg.blank {
                    if let Some(w) = writer.take().filter(|w| w.page_count() > 0) {
                        res.docs.push(w.finish());
                        res.doc_names.push(cur_name.take());
                    }
                    writer = new_writer();
                    last_thumb = None;
                    last_src = None;
                    res.skipped_blank += 1;
                    continue;
                }
                if job.skip_duplicates && !pg.blank {
                    let t = page_thumb(&pg);
                    if last_thumb
                        .as_deref()
                        .is_some_and(|l| thumb_diff(l, &t) <= 2.0)
                    {
                        res.skipped_duplicates += 1;
                        continue;
                    }
                    last_thumb = Some(t);
                }
                res.pages += 1;
                res.words += words.len();
                if ocr_opts.is_some() {
                    // image boxes of this page (Word export): cut from the final page image
                    let image_boxes = chunk[i]
                        .settings
                        .part_settings
                        .get(pg.split_index.unwrap_or(0) as usize)
                        .and_then(|p| p.as_deref())
                        .map(|p| ocrzones::parse_boxes(&p.page_image_boxes))
                        .unwrap_or_default();
                    // zones marked #table become real tables in the Word / EPUB / sheet export
                    let table_rects: Vec<docx::Rect> = chunk[i]
                        .settings
                        .part_settings
                        .get(pg.split_index.unwrap_or(0) as usize)
                        .and_then(|p| p.as_deref())
                        .map(|p| ocrzones::table_boxes(&p.page_ocr_zones))
                        .unwrap_or_else(|| ocrzones::table_boxes(""))
                        .iter()
                        .filter_map(|b| {
                            ocrzones::px_box(b, pg.dpi, pg.image.width(), pg.image.height())
                        })
                        .map(|(x, y, w, h)| docx::Rect { x, y, w, h })
                        .collect();
                    texts.push(legatorocr_ocr::words_to_text(&words));
                    page_texts.push(retext::PageText {
                        words: words.clone(),
                        width: pg.image.width(),
                        height: pg.image.height(),
                        dpi: pg.dpi,
                        sheet: base + i,
                        split: pg.split_index,
                    });
                    if let Some(dir) = &facs_dir {
                        let geo = docx::blocks_with_tables(&words, &table_rects);
                        block_pages.push(
                            docx::insert_images(geo.clone(), cut_images(&pg, &image_boxes))
                                .into_iter()
                                .map(|g| g.block)
                                .collect(),
                        );
                        let name = format!("page-{:04}.png", res.pages);
                        std::fs::create_dir_all(dir)
                            .with_context(|| format!("{}: cannot create", dir.display()))?;
                        save_page_image(&pg, &dir.join(&name))
                            .with_context(|| format!("{name}: cannot write the page image"))?;
                        facs_pages.push(tei::FacsPage {
                            image: name,
                            width: pg.image.width(),
                            height: pg.image.height(),
                            blocks: geo,
                        });
                    } else {
                        let geo = docx::blocks_with_tables(&words, &table_rects);
                        block_pages.push(
                            docx::insert_images(geo, cut_images(&pg, &image_boxes))
                                .into_iter()
                                .map(|g| g.block)
                                .collect(),
                        );
                    }
                    par_texts.push(legatorocr_ocr::words_to_paragraphs(&words));
                    json_pages.push(legatorocr_ocr::json_page(
                        &words,
                        pg.image.width(),
                        pg.image.height(),
                        pg.dpi,
                        res.pages,
                    ));
                    hocr_pages.push(legatorocr_ocr::hocr_page(
                        &words,
                        pg.image.width(),
                        pg.image.height(),
                        pg.dpi,
                        res.pages,
                    ));
                    alto_pages.push(legatorocr_ocr::alto_page(
                        &words,
                        pg.image.width(),
                        pg.image.height(),
                        pg.dpi,
                        res.pages,
                    ));
                    page_xml_docs.push(legatorocr_ocr::page_xml_named(
                        &words,
                        pg.image.width(),
                        pg.image.height(),
                        res.pages,
                        &format!("page_{:04}.png", res.pages),
                    ));
                }
                if let (Some(w), Some(p)) = (writer.as_mut(), job.pdf.as_ref()) {
                    if p.front_matter > 0 {
                        if w.page_count() == 0 {
                            w.set_page_labels(legatorocr_pdf::LabelStyle::RomanLower, "", 1);
                        } else if w.page_count() == p.front_matter as usize {
                            w.set_page_labels(legatorocr_pdf::LabelStyle::Decimal, "", 1);
                        }
                    }
                    if headings::enabled() {
                        if let Some((t, size)) = headings::detect_sized(&words, pg.image.height()) {
                            w.add_heading_bookmark(&t, size);
                        }
                    }
                    if p.bookmarks {
                        let key = source_key(&chunk[i].path);
                        if last_src.as_deref() != Some(key.as_str()) {
                            w.add_bookmark(&key);
                            last_src = Some(key);
                        }
                    }
                    certify::record(&pg, &words);
                    if formfields::enabled() {
                        let f = formfields::for_page(&pg);
                        res.form_fields += f.len();
                        w.set_form_fields(f);
                    }
                    if legatorocr_pdf::DEFAULT_TAGGED_STRUCT.load(Ordering::Relaxed) {
                        w.set_next_structure(tagstruct::plan(&words, pg.image.height()));
                    }
                    w.set_next_figures(figures::for_page(w.page_count() + 1));
                    if viewlayers::enabled() {
                        w.set_next_view_layers(
                            load_image(&chunk[i].path).ok().map(|im| im.to_rgb8()),
                            viewlayers::doubt_boxes(&words, pg.dpi),
                        );
                    }
                    w.add_page(&pg, &words);
                }
                if djvu::enabled() {
                    djvu::record(&pg, &words)?;
                }
                if proofsheet::enabled() {
                    proofsheet::record(base + i + 1, &pg, &words);
                }
                if verifypack::enabled() {
                    verifypack::record(base + i + 1, &pg, &words);
                }
                if vectorize::enabled() {
                    vectorize::record(base + i + 1, &pg)?;
                }
                if doubtful::enabled() {
                    if let Some(o) = ocr_opts {
                        let lang =
                            pagelang::for_page(base + i + 1).unwrap_or_else(|| o.lang.clone());
                        doubtful::record(base + i + 1, &lang, &words);
                    }
                }
                if collation::enabled() {
                    collation::record(base + i + 1, &words, pg.image.height());
                }
                if occurrencevote::enabled() {
                    occurrencevote::record(base + i + 1, &words);
                }
                if passages::enabled() {
                    let lang = pagelang::for_page(base + i + 1)
                        .or_else(|| ocr_opts.map(|o| o.lang.clone()))
                        .unwrap_or_default();
                    passages::record(base + i, &chunk[i].path, res.pages, &pg, &words, &lang);
                }
                if articles::enabled() {
                    articles::record(
                        &chunk[i].path,
                        res.pages,
                        &pg,
                        &legatorocr_ocr::paragraph_boxes(&words),
                    );
                }
                if pagenum::enabled() {
                    printed_nums.push(legatorocr_core::quality::detect_page_number(
                        &words,
                        pg.image.height(),
                    ));
                }
            }
        }
    }
    if res.pages == 0 {
        match res.failed.first() {
            Some((p, e)) => bail!("no pages produced; first error ({}): {e}", p.display()),
            None => bail!("no pages produced"),
        }
    }
    res.djvu = djvu::finish()?;
    if ocr_opts.is_some() {
        res.text = Some(texts.join("\n\x0c"));
        res.paragraph_text = Some(par_texts.join("\n\x0c"));
        if runninghead::enabled() {
            if let Some(t) = res.text.take() {
                let (t2, gone) = runninghead::strip(&t);
                res.running_heads = gone;
                res.text = Some(t2);
            }
            res.paragraph_text = res.paragraph_text.take().map(|t| runninghead::strip(&t).0);
        }
        if ropost::enabled() {
            let o = ropost::PostOptions::default();
            res.text = res.text.take().map(|t| ropost::postprocess_pages(&t, &o));
            res.paragraph_text = res
                .paragraph_text
                .take()
                .map(|t| ropost::postprocess_pages(&t, &o));
        }
        if textrules::enabled() {
            res.text = res.text.take().map(|t| textrules::apply(&t).0);
            res.paragraph_text = res.paragraph_text.take().map(|t| textrules::apply(&t).0);
        }
        res.hocr = Some(legatorocr_ocr::hocr_document(&hocr_pages));
        res.alto = Some(legatorocr_ocr::alto_document(&alto_pages, "LegatorOCR"));
        res.page_xml = page_xml_docs;
        res.json = Some(legatorocr_ocr::json_document(&json_pages));
        res.docx_blocks = Some(block_pages);
        res.page_texts = page_texts;
        res.tei_facs = facs_pages;
    }
    if job.split_on_blank || job.split_on_barcode {
        if let Some(w) = writer.filter(|w| w.page_count() > 0) {
            res.docs.push(w.finish());
            res.doc_names.push(cur_name.take());
        }
    } else {
        res.pdf = writer.map(|mut w| {
            if pagenum::enabled() && printed_nums.len() == w.page_count() {
                for (at, n) in legatorocr_core::quality::label_runs(&printed_nums) {
                    w.set_page_labels_at(at, legatorocr_pdf::LabelStyle::Decimal, "", n);
                }
            }
            w.finish()
        });
    }
    res.failed
        .extend(ocr_warnings.into_inner().unwrap_or_default());
    Ok(res)
}

/// Bookmark title for a sheet: its file name without the `#page` suffix or extension.
fn source_key(p: &Path) -> String {
    // only the file name carries the `#page` suffix: a folder called "Book #2" must not cut the path
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let base = name.rsplit_once('#').map_or(name.as_str(), |(b, _)| b);
    Path::new(base)
        .file_stem()
        .map(|x| x.to_string_lossy().into_owned())
        .filter(|x| !x.is_empty())
        .unwrap_or_else(|| "document".into())
}

/// File name for document `i` (0-based) of a split export: `stem_<barcode>.pdf` when a
/// bar code named it (made file-safe, unique by index suffix), else `stem_001.pdf`.
pub fn doc_file_name(stem: &str, i: usize, name: Option<&str>) -> String {
    let safe: String = name
        .unwrap_or("")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .take(60)
        .collect();
    let safe = safe.trim_matches('.').to_string();
    if safe.is_empty() {
        format!("{stem}_{:03}.pdf", i + 1)
    } else {
        format!("{stem}_{:03}_{safe}.pdf", i + 1)
    }
}

/// `{:#}` of an error chain, without segments that merely repeat the previous one
/// (decoder errors often wrap their own message).
fn short_chain(e: &anyhow::Error) -> String {
    let mut parts: Vec<String> = Vec::new();
    for c in e.chain() {
        let c = c.to_string();
        if parts
            .last()
            .is_none_or(|p| !p.contains(c.trim_end_matches('.')))
        {
            parts.push(c);
        }
    }
    parts.join(": ")
}

/// Verify early that `path` can be created (parent folder is made if missing).
pub fn check_writable(path: &Path) -> Result<()> {
    if path.is_dir() {
        bail!("{} is a folder, not a file", path.display());
    }
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    let probe = part_name(path);
    std::fs::write(&probe, b"").with_context(|| format!("cannot write {}", path.display()))?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

/// Name of the temporary sibling file of `path`: unique per process and call, so two runs writing
/// the same output never share (or clobber) one `.part` file.
fn part_name(path: &Path) -> PathBuf {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut t = path.as_os_str().to_owned();
    t.push(format!(
        ".{}-{}.part",
        std::process::id(),
        SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    PathBuf::from(t)
}

/// Write via a temporary sibling file, then rename (no half-written outputs).
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    // A target that already exists but is not a plain file (`/dev/stdout`, a
    // pipe, a device) is written to directly: renaming over it would destroy
    // it. A symlink to a plain file keeps the link and replaces what it
    // points at.
    if let Ok(meta) = std::fs::metadata(path) {
        if !meta.is_file() {
            return std::fs::write(path, data)
                .with_context(|| format!("writing {}", path.display()));
        }
        if std::fs::symlink_metadata(path)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
        {
            if let Ok(real) = std::fs::canonicalize(path) {
                return write_atomic(&real, data);
            }
        }
    }
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = part_name(path);
    let r = std::fs::write(&tmp, data).and_then(|_| std::fs::rename(&tmp, path));
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r.with_context(|| format!("writing {}", path.display()))
}

#[cfg(test)]
mod tests {
    fn blank_words(n: usize) -> Vec<Word> {
        (0..n)
            .map(|i| Word {
                text: format!("w{i}"),
                x: 5,
                y: 7,
                w: 10,
                h: 10,
                conf: 90.0,
                line: 0,
            })
            .collect()
    }

    fn page_with(content: Option<[u32; 4]>) -> Page {
        Page {
            image: legatorocr_core::PageImage::Rgb(image::RgbImage::new(1000, 1400)),
            dpi: 300,
            skew_deg: 0.0,
            blank: false,
            split_index: None,
            content_box: content,
            layers: None,
        }
    }

    #[test]
    fn a_page_that_read_empty_is_read_again_on_its_content_and_boxes_move_back() {
        let pg = page_with(Some([100, 200, 800, 1000]));
        let out = retry_on_content(&pg, Vec::new(), |img, _| {
            // the crop starts at (100-m, 200-m) with m = 300/8 = 37
            assert!(img.width() < 1000 && img.height() < 1400);
            Some(blank_words(30))
        });
        assert_eq!(out.len(), 30);
        assert_eq!((out[0].x, out[0].y), (5 + 63, 7 + 163));
    }

    #[test]
    fn the_retry_is_dropped_when_it_finds_little_and_skipped_for_small_content_or_enough_words() {
        let pg = page_with(Some([100, 200, 800, 1000]));
        let out = retry_on_content(&pg, blank_words(2), |_, _| Some(blank_words(9)));
        assert_eq!(out.len(), 2, "9 words is not clearly more than 2");
        let small = page_with(Some([100, 200, 100, 100]));
        let out = retry_on_content(&small, Vec::new(), |_, _| panic!("must not read"));
        assert!(out.is_empty());
        let out = retry_on_content(&pg, blank_words(20), |_, _| panic!("must not read"));
        assert_eq!(out.len(), 20);
    }

    use super::*;
    use image::{GrayImage, Luma};
    use std::sync::Mutex;

    #[test]
    fn bookmark_titles_survive_hash_characters_in_folder_names() {
        assert_eq!(source_key(Path::new("/scans/Book #2/001.png")), "001");
        assert_eq!(source_key(Path::new("/scans/Book #2/book.pdf#7")), "book");
        assert_eq!(source_key(Path::new("a/b.tif")), "b");
    }

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lgr-engine-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Text-like bars on paper, saved as PNG; `blank` leaves the sheet empty.
    fn sheet(dir: &Path, name: &str, blank: bool) -> PathBuf {
        let mut g = GrayImage::from_pixel(700, 900, Luma([238]));
        if !blank {
            let mut y = 100;
            while y < 800 {
                for x in (80..620).step_by(37) {
                    for yy in y..y + 12 {
                        for xx in x..x + 28 {
                            g.put_pixel(xx, yy, Luma([25]));
                        }
                    }
                }
                y += 30;
            }
        }
        let p = dir.join(name);
        g.save(&p).unwrap();
        p
    }

    fn st() -> Settings {
        Settings {
            dpi: 150,
            split: legatorocr_core::SplitMode::Off,
            deskew: false,
            auto_orient: false,
            ..Default::default()
        }
    }

    #[test]
    fn outliers_are_the_pages_that_differ_clearly() {
        let mut v: Vec<Option<(f32, f32)>> = (0..20)
            .map(|i| Some((148.0 + (i % 3) as f32, 210.0 - (i % 2) as f32)))
            .collect();
        v[7] = Some((300.0, 210.0));
        v[12] = None;
        v[15] = Some((148.0, 120.0));
        assert_eq!(outlier_indices(&v), vec![7, 15]);
        assert!(
            outlier_indices(&v[..4]).is_empty(),
            "too few pages to judge"
        );
        assert!(outlier_indices(&[Some((f32::NAN, 1.0)); 9]).is_empty());
    }

    #[test]
    fn jpeg_output_is_a_jpeg_with_resolution() {
        let pg = Page {
            image: legatorocr_core::PageImage::Rgb(image::RgbImage::from_pixel(
                40,
                30,
                image::Rgb([120, 80, 40]),
            )),
            dpi: 300,
            skew_deg: 0.0,
            blank: false,
            split_index: None,
            content_box: None,
            layers: None,
        };
        let p = std::env::temp_dir().join(format!("lgr-jpeg-{}.jpg", std::process::id()));
        save_page_image_q(&pg, &p, 70).unwrap();
        let b = std::fs::read(&p).unwrap();
        let _ = std::fs::remove_file(&p);
        assert_eq!(&b[..3], &[0xFF, 0xD8, 0xFF]);
        // JFIF APP0: units=1 (dpi), Xdensity=300
        assert_eq!(&b[13..18], &[1, 0x01, 0x2C, 0x01, 0x2C]);
        assert_eq!(image::load_from_memory(&b).unwrap().width(), 40);
    }

    #[test]
    fn exports_pdf_in_order_and_skips_blank() {
        let d = tmpdir("a");
        let sheets: Vec<SheetInput> = [("1.png", false), ("2.png", true), ("3.png", false)]
            .iter()
            .map(|(n, b)| SheetInput {
                path: sheet(&d, n, *b),
                settings: st(),
            })
            .collect();
        let seen = Mutex::new(Vec::new());
        let ticks = AtomicUsize::new(0);
        let job = ExportJob {
            sheets: &sheets,
            pdf: Some(PdfExport::default()),
            skip_blank: true,
            keep_going: false,
            osd: None,
            uniform_size: false,
            text_ocr: None,
            skip_duplicates: false,
            split_on_blank: false,
            split_on_barcode: false,
        };
        let r = run_export(
            &job,
            &AtomicBool::new(false),
            &|i, _| seen.lock().unwrap().push(i),
            &|_, t| {
                assert_eq!(t, 3);
                ticks.fetch_add(1, Ordering::Relaxed);
            },
        )
        .unwrap();
        assert_eq!((r.pages, r.skipped_blank, r.words), (2, 1, 0));
        let mut s = seen.into_inner().unwrap();
        s.sort();
        assert_eq!(s, vec![0, 2]);
        assert_eq!(ticks.load(Ordering::Relaxed), 3);
        let pdf = r.pdf.unwrap();
        assert!(pdf.starts_with(b"%PDF-") && String::from_utf8_lossy(&pdf).contains("/Count 2"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn images_only_job_has_no_pdf() {
        let d = tmpdir("b");
        let sheets = vec![SheetInput {
            path: sheet(&d, "1.png", false),
            settings: st(),
        }];
        let job = ExportJob {
            sheets: &sheets,
            pdf: None,
            skip_blank: false,
            keep_going: false,
            osd: None,
            uniform_size: false,
            text_ocr: None,
            skip_duplicates: false,
            split_on_blank: false,
            split_on_barcode: false,
        };
        let r = run_export(&job, &AtomicBool::new(false), &|_, _| {}, &|_, _| {}).unwrap();
        assert!(r.pdf.is_none() && r.pages == 1);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn errors_are_reported_with_context() {
        let none = ExportJob {
            sheets: &[],
            pdf: None,
            skip_blank: false,
            keep_going: false,
            osd: None,
            uniform_size: false,
            text_ocr: None,
            skip_duplicates: false,
            split_on_blank: false,
            split_on_barcode: false,
        };
        assert!(run_export(&none, &AtomicBool::new(false), &|_, _| {}, &|_, _| {}).is_err());
        let bad = [SheetInput {
            path: "/no/such/file.png".into(),
            settings: st(),
        }];
        let job = ExportJob {
            sheets: &bad,
            pdf: None,
            skip_blank: false,
            keep_going: false,
            osd: None,
            uniform_size: false,
            text_ocr: None,
            skip_duplicates: false,
            split_on_blank: false,
            split_on_barcode: false,
        };
        let e = run_export(&job, &AtomicBool::new(false), &|_, _| {}, &|_, _| {}).unwrap_err();
        assert!(format!("{e:#}").contains("file.png"), "{e:#}");
        let d = tmpdir("c");
        let ok = [SheetInput {
            path: sheet(&d, "1.png", false),
            settings: st(),
        }];
        let job = ExportJob {
            sheets: &ok,
            pdf: None,
            skip_blank: false,
            keep_going: false,
            osd: None,
            uniform_size: false,
            text_ocr: None,
            skip_duplicates: false,
            split_on_blank: false,
            split_on_barcode: false,
        };
        let e = run_export(&job, &AtomicBool::new(true), &|_, _| {}, &|_, _| {}).unwrap_err();
        assert!(e.to_string().contains("cancelled"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[cfg(unix)]
    #[test]
    fn atomic_write_keeps_symlinks_and_special_files() {
        let d = std::env::temp_dir().join(format!("lgr-aw-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let real = d.join("real.txt");
        std::fs::write(&real, b"old").unwrap();
        let link = d.join("link.txt");
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write_atomic(&link, b"new").unwrap();
        assert!(std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(std::fs::read(&real).unwrap(), b"new");
        write_atomic(Path::new("/dev/null"), b"x").unwrap();
        use std::os::unix::fs::FileTypeExt;
        assert!(std::fs::metadata("/dev/null")
            .unwrap()
            .file_type()
            .is_char_device());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn atomic_write_replaces_file() {
        let d = tmpdir("d");
        let f = d.join("sub/out.pdf");
        write_atomic(&f, b"one").unwrap();
        write_atomic(&f, b"two").unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"two");
        assert!(!d.join("sub/out.pdf.part").exists());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn exif_orientation_and_alpha_are_honoured() {
        let d = tmpdir("e");
        // 40x20 JPEG carrying EXIF orientation 6 (needs a 90° clockwise turn) → 20x40.
        let img = image::RgbImage::from_pixel(40, 20, image::Rgb([30, 30, 30]));
        let mut jpg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpg)
            .encode(img.as_raw(), 40, 20, image::ExtendedColorType::Rgb8)
            .unwrap();
        let mut app1 = b"Exif\0\0MM\x00\x2a\x00\x00\x00\x08\x00\x01\x01\x12\x00\x03\x00\x00\x00\x01\x00\x06\x00\x00\x00\x00\x00\x00".to_vec();
        let mut seg = vec![0xFF, 0xE1];
        seg.extend_from_slice(&((app1.len() + 2) as u16).to_be_bytes());
        seg.append(&mut app1);
        let mut out = jpg[..2].to_vec();
        out.extend(seg);
        out.extend_from_slice(&jpg[2..]);
        let p = d.join("rot.jpg");
        std::fs::write(&p, out).unwrap();
        let l = load_image(&p).unwrap();
        assert_eq!((l.width(), l.height()), (20, 40));
        // Fully transparent black must become paper white, not black.
        let mut rgba = image::RgbaImage::from_pixel(4, 4, image::Rgba([0, 0, 0, 0]));
        rgba.put_pixel(0, 0, image::Rgba([0, 0, 0, 255]));
        let p = d.join("a.png");
        rgba.save(&p).unwrap();
        let l = load_image(&p).unwrap().to_rgb8();
        assert_eq!(l.get_pixel(3, 3).0, [255, 255, 255]);
        assert_eq!(l.get_pixel(0, 0).0, [0, 0, 0]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn keep_going_skips_bad_sheets_but_fails_when_nothing_is_left() {
        let d = tmpdir("f");
        std::fs::write(d.join("bad.png"), b"not an image").unwrap();
        let sheets = vec![
            SheetInput {
                path: sheet(&d, "1.png", false),
                settings: st(),
            },
            SheetInput {
                path: d.join("bad.png"),
                settings: st(),
            },
            SheetInput {
                path: sheet(&d, "3.png", false),
                settings: st(),
            },
        ];
        let mut job = ExportJob {
            sheets: &sheets,
            pdf: Some(PdfExport::default()),
            skip_blank: false,
            keep_going: true,
            osd: None,
            uniform_size: false,
            text_ocr: None,
            skip_duplicates: false,
            split_on_blank: false,
            split_on_barcode: false,
        };
        let ticks = AtomicUsize::new(0);
        let r = run_export(&job, &AtomicBool::new(false), &|_, _| {}, &|_, _| {
            ticks.fetch_add(1, Ordering::Relaxed);
        })
        .unwrap();
        assert_eq!((r.pages, r.failed.len()), (2, 1));
        assert!(r.failed[0].0.ends_with("bad.png"));
        assert_eq!(
            ticks.load(Ordering::Relaxed),
            3,
            "progress still reaches 100 %"
        );
        job.keep_going = false;
        assert!(run_export(&job, &AtomicBool::new(false), &|_, _| {}, &|_, _| {}).is_err());
        let only_bad = [SheetInput {
            path: d.join("bad.png"),
            settings: st(),
        }];
        job = ExportJob {
            sheets: &only_bad,
            pdf: None,
            skip_blank: false,
            keep_going: true,
            osd: None,
            uniform_size: false,
            text_ocr: None,
            skip_duplicates: false,
            split_on_blank: false,
            split_on_barcode: false,
        };
        let e = run_export(&job, &AtomicBool::new(false), &|_, _| {}, &|_, _| {}).unwrap_err();
        assert!(e.to_string().contains("bad.png"), "{e}");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn absurd_settings_do_not_explode() {
        let d = tmpdir("g");
        let wild = Settings {
            dpi: 0,
            margins_mm: [1e9, f32::NAN, -5.0, f32::INFINITY],
            page_size_mm: Some((1e9, 1e9)),
            max_skew_deg: 1e9,
            manual_skew_deg: Some(f32::NAN),
            sauvola_k: f32::NAN,
            ..st()
        };
        let sheets = [SheetInput {
            path: sheet(&d, "1.png", false),
            settings: wild,
        }];
        let job = ExportJob {
            sheets: &sheets,
            pdf: Some(PdfExport::default()),
            skip_blank: false,
            keep_going: false,
            osd: None,
            uniform_size: false,
            text_ocr: None,
            skip_duplicates: false,
            split_on_blank: false,
            split_on_barcode: false,
        };
        let r = run_export(
            &job,
            &AtomicBool::new(false),
            &|_, pg| assert!(pg.image.width() < 20_000),
            &|_, _| {},
        )
        .unwrap();
        assert_eq!(r.pages, 1);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn writability_precheck() {
        let d = tmpdir("h");
        assert!(check_writable(&d.join("new/dir/o.pdf")).is_ok());
        assert!(!d.join("new/dir/o.pdf.part").exists());
        assert!(check_writable(&d).is_err(), "a folder is not a file");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn uniform_size_gives_every_page_the_same_dimensions() {
        let d = tmpdir("u");
        // Second sheet has much less text, hence a smaller natural page.
        let small = {
            let mut g = GrayImage::from_pixel(700, 900, Luma([238]));
            for y in 300..420 {
                for x in 200..500 {
                    if (x / 9 + y / 7) % 2 == 0 {
                        g.put_pixel(x, y, Luma([25]));
                    }
                }
            }
            let p = d.join("small.png");
            g.save(&p).unwrap();
            p
        };
        let sheets = vec![
            SheetInput {
                path: sheet(&d, "big.png", false),
                settings: st(),
            },
            SheetInput {
                path: small,
                settings: st(),
            },
        ];
        let dims = Mutex::new(Vec::new());
        for uniform in [false, true] {
            dims.lock().unwrap().clear();
            let job = ExportJob {
                sheets: &sheets,
                pdf: None,
                skip_blank: false,
                keep_going: false,
                osd: None,
                uniform_size: uniform,
                text_ocr: None,
                skip_duplicates: false,
                split_on_blank: false,
                split_on_barcode: false,
            };
            run_export(
                &job,
                &AtomicBool::new(false),
                &|i, pg| {
                    dims.lock()
                        .unwrap()
                        .push((i, pg.image.width(), pg.image.height()))
                },
                &|_, _| {},
            )
            .unwrap();
            let mut v = dims.lock().unwrap().clone();
            v.sort();
            if uniform {
                assert_eq!((v[0].1, v[0].2), (v[1].1, v[1].2), "{v:?}");
            } else {
                assert_ne!((v[0].1, v[0].2), (v[1].1, v[1].2), "{v:?}");
            }
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn multipage_tiff_is_expanded_and_each_page_loads() {
        use tiff::encoder::{colortype, TiffEncoder};
        let d = tmpdir("tiff");
        let path = d.join("book.tif");
        {
            let mut enc = TiffEncoder::new(std::fs::File::create(&path).unwrap()).unwrap();
            enc.write_image::<colortype::Gray8>(30, 20, &vec![200u8; 600])
                .unwrap();
            enc.write_image::<colortype::Gray8>(40, 25, &vec![100u8; 1000])
                .unwrap();
            enc.write_image::<colortype::RGB8>(10, 10, &vec![7u8; 300])
                .unwrap();
        }
        assert_eq!(files::tiff_frame_count(&path), 3);
        let pages = files::collect_images(std::slice::from_ref(&path));
        assert_eq!(pages.len(), 3);
        assert!(pages[1].to_string_lossy().ends_with("book.tif#2"));
        let dims: Vec<(u32, u32)> = pages
            .iter()
            .map(|p| load_image(p).unwrap())
            .map(|i| (i.width(), i.height()))
            .collect();
        assert_eq!(dims, vec![(30, 20), (40, 25), (10, 10)]);
        // an explicit page, a missing page, and a real file whose name contains '#'
        assert_eq!(
            files::collect_images(std::slice::from_ref(&pages[2])),
            vec![pages[2].clone()]
        );
        assert!(load_image(&d.join("book.tif#7")).is_err());
        let odd = d.join("odd#1.png");
        GrayImage::from_pixel(5, 5, Luma([9])).save(&odd).unwrap();
        assert_eq!(load_image(&odd).unwrap().width(), 5);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn saved_images_carry_dpi_and_g4_tiff_round_trips() {
        use legatorocr_core::{BitImage, PageImage};
        let d = tmpdir("save");
        let mut b = BitImage::new(203, 67);
        for y in 0..67 {
            for x in 0..203 {
                b.set(x, y, (x * 7 + y * 13) % 11 < 3 || (60..90).contains(&x));
            }
        }
        let pg = Page {
            image: PageImage::Bw(b.clone()),
            dpi: 300,
            skew_deg: 0.0,
            blank: false,
            split_index: None,
            content_box: None,
            layers: None,
        };
        let tif = d.join("p.tif");
        save_page_image(&pg, &tif).unwrap();
        let mut dec = tiff::decoder::Decoder::new(std::io::BufReader::new(
            std::fs::File::open(&tif).unwrap(),
        ))
        .unwrap();
        assert_eq!(dec.dimensions().unwrap(), (203, 67));
        let back = load_image(&tif).unwrap().to_luma8();
        for y in 0..67 {
            for x in 0..203 {
                assert_eq!(back.get_pixel(x, y)[0] < 128, b.get(x, y), "{x},{y}");
            }
        }
        let png = d.join("p.png");
        save_page_image(&pg, &png).unwrap();
        let bytes = std::fs::read(&png).unwrap();
        assert!(bytes.windows(4).any(|w| w == b"pHYs"));
        assert_eq!(image::open(&png).unwrap().width(), 203); // still a valid PNG
        assert_eq!(files::detect_dpi(&png), Some(300));
        let _ = std::fs::remove_dir_all(d);
    }
}

#[cfg(test)]
mod pdf_input_tests {
    use super::*;
    use legatorocr_pdf::{Compress, PdfWriter};
    use std::process::Command;

    fn make_pdf(path: &Path, pages: usize) {
        let mut w = PdfWriter::new(Compress::Flate);
        for i in 0..pages {
            let img = image::RgbImage::from_pixel(120, 160, image::Rgb([250 - i as u8, 250, 250]));
            w.add_page(
                &Page {
                    image: legatorocr_core::PageImage::Rgb(img),
                    dpi: 200,
                    skew_deg: 0.0,
                    blank: false,
                    split_index: None,
                    content_box: None,
                    layers: None,
                },
                &[],
            );
        }
        std::fs::write(path, w.finish()).unwrap();
    }

    #[test]
    fn encrypted_pdf_opens_natively_and_unreadable_pages_fall_back_to_a_renderer() {
        let have_qpdf = Command::new("qpdf").arg("--version").output().is_ok();
        let dir = std::env::temp_dir().join(format!("lgr-enc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        make_pdf(&dir.join("plain.pdf"), 2);
        if have_qpdf {
            let st = Command::new("qpdf")
                .args(["--encrypt", "", "owner", "256", "--"])
                .arg(dir.join("plain.pdf"))
                .arg(dir.join("enc.pdf"))
                .status()
                .unwrap();
            assert!(st.success());
            assert!(
                pdf_doc(&dir.join("enc.pdf")).is_ok(),
                "built-in reader decrypts"
            );
            let pages = files::collect_images(&[dir.join("enc.pdf")]);
            assert_eq!(pages.len(), 2, "{pages:?}");
            let img = load_image(&pages[1]).unwrap();
            assert_eq!((img.width(), img.height()), (120, 160));
        }
        // an image in a colour space the built-in reader does not know: a renderer draws the page
        if extpdf::renderer().is_some() {
            let o = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 144 216] /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>\nendobj\n4 0 obj\n<< /Type /XObject /Subtype /Image /Width 2 /Height 2 /ColorSpace /Pattern /BitsPerComponent 8 /Length 4 >>\nstream\nabcd\nendstream\nendobj\n5 0 obj\n<< /Length 30 >>\nstream\n0.5 g 10 10 100 100 re f\nendstream\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n";
            std::fs::write(dir.join("odd.pdf"), o).unwrap();
            assert!(load_pdf_page_builtin(&dir.join("odd.pdf"), 0).is_err());
            let img = load_image(&dir.join("odd.pdf#1")).unwrap();
            // 144x216 pt at 300 dpi
            assert!(
                img.width().abs_diff(600) <= 2 && img.height().abs_diff(900) <= 2,
                "{}x{}",
                img.width(),
                img.height()
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pdf_pages_expand_load_and_report_dpi() {
        let dir = std::env::temp_dir().join(format!("lgr-pdfin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("book.pdf");
        make_pdf(&f, 3);
        let pages = files::collect_images(std::slice::from_ref(&dir));
        assert_eq!(pages.len(), 3);
        assert!(pages[2].to_string_lossy().ends_with("book.pdf#3"));
        let img = load_image(&pages[1]).unwrap();
        assert_eq!((img.width(), img.height()), (120, 160));
        assert_eq!(files::detect_dpi(&pages[0]), Some(200));
        assert!(load_image(&dir.join("book.pdf#9")).is_err());
        std::fs::write(dir.join("bad.pdf"), b"%PDF-1.4 nonsense").unwrap();
        assert!(load_image(&dir.join("bad.pdf")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod batch_features_tests {
    use super::*;
    use image::{Rgb, RgbImage};

    fn text_img(seed: u32) -> RgbImage {
        let mut img = RgbImage::from_pixel(600, 800, Rgb([245, 245, 245]));
        for l in 0..12u32 {
            let len = 200 + ((l * 37 + seed * 91) % 250);
            for y in 0..10 {
                for x in 0..len {
                    img.put_pixel(100 + x, 150 + l * 45 + y, Rgb([15, 15, 15]));
                }
            }
        }
        img
    }

    fn sheets(dir: &Path, kinds: &[Option<u32>]) -> Vec<SheetInput> {
        std::fs::create_dir_all(dir).unwrap();
        kinds
            .iter()
            .enumerate()
            .map(|(i, k)| {
                let img = match k {
                    Some(s) => text_img(*s),
                    None => RgbImage::from_pixel(600, 800, Rgb([245, 245, 245])),
                };
                let path = dir.join(format!("{i:02}.png"));
                img.save(&path).unwrap();
                SheetInput {
                    path,
                    settings: Settings {
                        dpi: 150,
                        split: legatorocr_core::SplitMode::Off,
                        deskew: false,
                        auto_orient: false,
                        ..Default::default()
                    },
                }
            })
            .collect()
    }

    fn job<'a>(s: &'a [SheetInput], dup: bool, split: bool) -> ExportJob<'a> {
        ExportJob {
            sheets: s,
            pdf: Some(PdfExport::default()),
            skip_blank: false,
            keep_going: false,
            osd: None,
            uniform_size: false,
            text_ocr: None,
            skip_duplicates: dup,
            split_on_blank: split,
            split_on_barcode: false,
        }
    }

    #[test]
    fn duplicates_and_separators() {
        let dir = std::env::temp_dir().join(format!("lgr-batch-{}", std::process::id()));
        // A, A (duplicate), B, blank, C, C, blank, blank, D
        let s = sheets(
            &dir,
            &[
                Some(1),
                Some(1),
                Some(2),
                None,
                Some(3),
                Some(3),
                None,
                None,
                Some(4),
            ],
        );
        let no = AtomicBool::new(false);
        let r = run_export(&job(&s, true, false), &no, &|_, _| {}, &|_, _| {}).unwrap();
        assert_eq!((r.pages, r.skipped_duplicates), (7, 2));
        let r = run_export(&job(&s, true, true), &no, &|_, _| {}, &|_, _| {}).unwrap();
        assert!(r.pdf.is_none());
        assert_eq!(r.docs.len(), 3, "A B | C | D");
        assert_eq!(r.pages, 4);
        let count = |b: &Vec<u8>| {
            legatorocr_pdf::reader::PdfDoc::open_with_password(b.clone(), &pdf_password())
                .unwrap()
                .page_count()
        };
        assert_eq!(r.docs.iter().map(count).collect::<Vec<_>>(), vec![2, 1, 1]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn barcode_sheets_split_and_name_documents() {
        let dir = std::env::temp_dir().join(format!("lgr-barcode-{}", std::process::id()));
        let mut s = sheets(&dir, &[Some(1), Some(2), None, Some(3), Some(4), Some(5)]);
        // sheets 0..: replace #0 and #3 by separator sheets "ACT-1" and "ACT-2"
        for (idx, code) in [(0usize, "ACT-1"), (3, "ACT-2")] {
            let bc = legatorocr_core::barcode::render(code, 3, 120).unwrap();
            let mut page = image::GrayImage::from_pixel(600, 800, image::Luma([245]));
            image::imageops::replace(&mut page, &bc, 60, 300);
            page.save(&s[idx].path).unwrap();
        }
        let mut j = job(&s, false, false);
        j.split_on_barcode = true;
        let no = AtomicBool::new(false);
        let r = run_export(&j, &no, &|_, _| {}, &|_, _| {}).unwrap();
        assert!(r.pdf.is_none());
        assert_eq!(r.docs.len(), 2);
        assert_eq!(
            r.doc_names,
            vec![Some("ACT-1".to_string()), Some("ACT-2".to_string())]
        );
        let count = |b: &Vec<u8>| {
            legatorocr_pdf::reader::PdfDoc::open_with_password(b.clone(), &pdf_password())
                .unwrap()
                .page_count()
        };
        // doc 1: sheets 1 and 2 (blank kept: split_on_blank is off); doc 2: sheets 4 and 5
        assert_eq!(r.docs.iter().map(count).collect::<Vec<_>>(), vec![2, 2]);
        assert_eq!(r.pages, 4);
        assert_eq!(
            doc_file_name("scan", 0, Some("ACT-1")),
            "scan_001_ACT-1.pdf"
        );
        assert_eq!(
            doc_file_name("scan", 1, Some("../x/y")),
            "scan_002__x_y.pdf"
        );
        assert_eq!(doc_file_name("scan", 2, None), "scan_003.pdf");
        let _ = s.pop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn noisy_sheets(dir: &Path, n: usize, dpi: u32, bilevel: bool) -> Vec<SheetInput> {
        std::fs::create_dir_all(dir).unwrap();
        (0..n)
            .map(|i| {
                let mut img = RgbImage::new(600, 800);
                let mut z = 777u32 + i as u32;
                for p in img.pixels_mut() {
                    z = z.wrapping_mul(1664525).wrapping_add(1013904223);
                    *p = if bilevel {
                        Rgb([if (z >> 28) < 3 { 0 } else { 255 }; 3])
                    } else {
                        Rgb([(z >> 24) as u8, (z >> 16) as u8, (z >> 8) as u8])
                    };
                }
                let path = dir.join(format!("n{i}.png"));
                img.save(&path).unwrap();
                SheetInput {
                    path,
                    settings: Settings {
                        dpi,
                        mode: if bilevel {
                            legatorocr_core::OutputMode::BlackWhite
                        } else {
                            legatorocr_core::OutputMode::Color
                        },
                        split: legatorocr_core::SplitMode::Off,
                        deskew: false,
                        auto_orient: false,
                        ..Default::default()
                    },
                }
            })
            .collect()
    }

    #[test]
    fn target_size_downscales_when_quality_alone_is_not_enough() {
        let dir = std::env::temp_dir().join(format!("lgr-target-dpi-{}", std::process::id()));
        let s = noisy_sheets(&dir, 3, 300, false);
        let no = AtomicBool::new(false);
        let loose = plan_for_target(&s, None, 1_000_000_000, &no).unwrap();
        assert!(loose.met && loose.quality == 95 && loose.max_dpi == 0);
        // smaller and smaller targets: estimate never grows, floors respected
        let mut prev = u64::MAX;
        let mut saw_cap = false;
        let full = loose.estimate_bytes;
        for target in [full, full / 2, full / 4, full / 8, full / 16] {
            let p = plan_for_target(&s, None, target, &no).unwrap();
            assert!(p.estimate_bytes <= prev, "{p:?} after {prev}");
            prev = p.estimate_bytes;
            assert!(p.quality >= TARGET_MIN_QUALITY, "{p:?}");
            assert!(p.max_dpi == 0 || p.max_dpi >= TARGET_MIN_DPI, "{p:?}");
            if p.met {
                assert!(p.estimate_bytes <= target, "{p:?}");
                assert!(p.note.is_none());
            }
            saw_cap |= p.max_dpi > 0;
        }
        assert!(saw_cap, "a small target must make the plan downscale");
        // impossible target: lowest settings, reported as not met with a reason
        let p = plan_for_target(&s, None, 1_000, &no).unwrap();
        assert!(!p.met);
        assert_eq!((p.quality, p.max_dpi), (TARGET_MIN_QUALITY, TARGET_MIN_DPI));
        assert!(p
            .note
            .as_deref()
            .is_some_and(|n| n.contains("lowest allowed")));
        assert!(p.summary(1_000).contains("NOT met"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn target_size_cannot_help_pages_already_at_the_floor_resolution() {
        let dir = std::env::temp_dir().join(format!("lgr-target-low-{}", std::process::id()));
        let s = noisy_sheets(&dir, 2, 150, false);
        let no = AtomicBool::new(false);
        let p = plan_for_target(&s, None, 1_000, &no).unwrap();
        assert!(!p.met);
        assert!(p.max_dpi == TARGET_MIN_DPI);
        // 150 dpi pages are not resampled, so the quality ladder is all there is
        let q = plan_for_target(&s, None, 100_000_000, &no).unwrap();
        assert_eq!(q.max_dpi, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn target_size_leaves_bilevel_pages_alone() {
        let dir = std::env::temp_dir().join(format!("lgr-target-bw-{}", std::process::id()));
        let s = noisy_sheets(&dir, 3, 300, true);
        let no = AtomicBool::new(false);
        let loose = plan_for_target(&s, None, 1_000_000_000, &no).unwrap();
        let tight = plan_for_target(&s, None, 1_000, &no).unwrap();
        assert!(!tight.met);
        // 1-bit pages are never resampled or recompressed: the estimate does not move
        assert_eq!(tight.estimate_bytes, loose.estimate_bytes);
        assert!(tight.note.as_deref().is_some_and(|n| n.contains("1-bit")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn target_size_lowers_quality_only_when_needed() {
        let dir = std::env::temp_dir().join(format!("lgr-target-{}", std::process::id()));
        let mut s = sheets(&dir, &[Some(1), Some(2), Some(3)]);
        // noisy colour page so JPEG size depends on quality
        let mut img = RgbImage::new(600, 800);
        let mut z = 12345u32;
        for p in img.pixels_mut() {
            z = z.wrapping_mul(1664525).wrapping_add(1013904223);
            *p = Rgb([(z >> 24) as u8, (z >> 16) as u8, (z >> 8) as u8]);
        }
        img.save(dir.join("noise.png")).unwrap();
        s.push(SheetInput {
            path: dir.join("noise.png"),
            settings: s[0].settings.clone(),
        });
        let no = AtomicBool::new(false);
        assert_eq!(quality_for_target(&s, None, 100_000_000, &no).unwrap(), 95);
        let q = quality_for_target(&s, None, 400_000, &no).unwrap();
        assert!(q < 95, "got {q}");
        assert_eq!(
            quality_for_target(&s, None, 1_000, &no).unwrap(),
            TARGET_MIN_QUALITY
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A page that holds a lot of content but gave (almost) no words is read again on its content
/// box alone: the wedges and margins around a tilted photographed page can derail the layout
/// analysis, while the same page cut to its content reads normally. The retry is kept only
/// when it finds clearly more words; its boxes are moved back onto the full page.
fn retry_on_content<F>(pg: &legatorocr_core::Page, words: Vec<Word>, read: F) -> Vec<Word>
where
    F: Fn(&legatorocr_core::PageImage, u32) -> Option<Vec<Word>>,
{
    use legatorocr_core::PageImage;
    if words.len() >= 8 || pg.blank {
        return words;
    }
    let Some([cx, cy, cw, ch]) = pg.content_box else {
        return words;
    };
    let (pw, ph) = (pg.image.width(), pg.image.height());
    // only a page with a substantial body: small content is a heading, a number, a stamp
    if (cw as u64 * ch as u64) * 100 < (pw as u64 * ph as u64) * 25 {
        return words;
    }
    let m = (pg.dpi / 8).max(8);
    let x0 = cx.saturating_sub(m);
    let y0 = cy.saturating_sub(m);
    let x1 = cx.saturating_add(cw).saturating_add(m).min(pw);
    let y1 = cy.saturating_add(ch).saturating_add(m).min(ph);
    if x1 <= x0.saturating_add(16) || y1 <= y0.saturating_add(16) {
        return words;
    }
    let cropped = match &pg.image {
        PageImage::Rgb(i) => {
            PageImage::Rgb(image::imageops::crop_imm(i, x0, y0, x1 - x0, y1 - y0).to_image())
        }
        PageImage::Gray(i) => {
            PageImage::Gray(image::imageops::crop_imm(i, x0, y0, x1 - x0, y1 - y0).to_image())
        }
        PageImage::Bw(_) => return words,
    };
    match read(&cropped, pg.dpi) {
        Some(mut again) if again.len() >= words.len() * 3 + 10 => {
            for w in &mut again {
                w.x += x0;
                w.y += y0;
            }
            again
        }
        _ => words,
    }
}

#[cfg(test)]
mod multitiff_tests {
    use super::*;

    /// A PNG header that claims 60 000 x 60 000 pixels (10.8 GB) must be refused with a message,
    /// not abort the process on the allocation.
    #[test]
    fn a_picture_claiming_ten_gigabytes_is_refused_not_allocated() {
        fn chunk(t: &[u8], d: &[u8]) -> Vec<u8> {
            let mut v = (d.len() as u32).to_be_bytes().to_vec();
            let mut body = t.to_vec();
            body.extend_from_slice(d);
            let mut c = 0xFFFF_FFFFu32;
            for b in &body {
                c ^= *b as u32;
                for _ in 0..8 {
                    c = if c & 1 != 0 {
                        0xEDB8_8320 ^ (c >> 1)
                    } else {
                        c >> 1
                    };
                }
            }
            v.extend_from_slice(&body);
            v.extend_from_slice(&(!c).to_be_bytes());
            v
        }
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&60_000u32.to_be_bytes());
        ihdr.extend_from_slice(&60_000u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        png.extend(chunk(b"IHDR", &ihdr));
        png.extend(chunk(
            b"IDAT",
            &[0x78, 0x9c, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01],
        ));
        png.extend(chunk(b"IEND", &[]));
        let dir = std::env::temp_dir().join(format!("lgr-big-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("big.png");
        std::fs::write(&f, &png).unwrap();
        let e = load_image_direct(&f).unwrap_err();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(format!("{e:#}").contains("too large"), "{e:#}");
    }

    #[test]
    fn multipage_g4_tiff_reads_back_page_by_page() {
        let strips: Vec<g4::G4Strip> = (1..=3u32)
            .map(|n| {
                let mut b = legatorocr_core::BitImage::new(40 + n, 30 + n);
                for x in 0..(10 * n) {
                    b.set(x, 5, true);
                }
                g4::G4Strip::from_bitimage(&b, 300)
            })
            .collect();
        let f = std::env::temp_dir().join(format!("lgr-multi-{}.tif", std::process::id()));
        std::fs::write(&f, g4::tiff_g4_multi(&strips)).unwrap();
        assert_eq!(files::tiff_frame_count(&f), 3);
        let pages = files::collect_images(std::slice::from_ref(&f));
        assert_eq!(pages.len(), 3);
        for (i, p) in pages.iter().enumerate() {
            let img = load_image(p).unwrap().to_luma8();
            assert_eq!(img.dimensions(), (41 + i as u32, 31 + i as u32));
            assert_eq!(
                img.get_pixel(10 * (i as u32 + 1) - 1, 5).0[0],
                0,
                "ink on page {}",
                i + 1
            );
            assert_eq!(img.get_pixel(10 * (i as u32 + 1), 5).0[0], 255);
        }
        let _ = std::fs::remove_file(&f);
    }
}
