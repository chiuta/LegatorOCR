//! Simple mode: read the pages once and write every file the person asked for.
//!
//! One pass of the engine gives the words of every page; each text format is then made from those
//! words (so a correction later needs no second reading), and the PDF comes out of the same pass.
//! The engine keeps a few settings in process-wide variables (OCR zones, corrections, language
//! choice, cache); [`Globals`] sets them for a run and puts them back, so the advanced mode is not
//! affected by what the simple mode did.

use super::model::{default_out_dir, free_stem, output_stem, OutFormat, Prefs};
use crate::settings::{SheetAdjust, UiSettings};
use eframe::egui;
use legatorocr_engine::retext::{self, PageText};
use legatorocr_engine::{
    autolang, check_ocr, check_writable, corrections, ocrcache, ocrzones, run_export, write_atomic,
    ExportJob, PdfExport, PdfMeta, SheetInput,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Instant;

/// Longest side, in pixels, of the page picture kept for the correction view.
pub const THUMB_SIDE: u32 = 1600;

/// Everything a run needs; cheap to clone, so a later PDF update can run from the same request.
#[derive(Clone, Debug)]
pub struct Request {
    /// The pages, one entry each (`file.pdf#3` names page 3 of a PDF or multi-page TIFF).
    pub pages: Vec<PathBuf>,
    pub prefs: Prefs,
    /// The Tesseract program from the user's own settings ("" = look for it).
    pub tesseract: String,
    /// Tesseract's orientation data is installed (turns pages upright more reliably).
    pub osd: bool,
    pub out_dir: PathBuf,
    pub stem: String,
    /// A private folder for the page pictures and the OCR cache of this run.
    pub work: PathBuf,
}

impl Request {
    pub fn new(
        pages: Vec<PathBuf>,
        prefs: Prefs,
        tesseract: String,
        osd: bool,
        work: PathBuf,
    ) -> Request {
        let out_dir = prefs
            .out_dir
            .clone()
            .unwrap_or_else(|| default_out_dir(&pages));
        let stem = output_stem(&pages);
        Request {
            pages,
            prefs,
            tesseract,
            osd,
            out_dir,
            stem,
            work,
        }
    }
}

/// What a run made.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub request: Request,
    /// The files written, in the order of [`OutFormat::ALL`].
    pub files: Vec<(OutFormat, PathBuf)>,
    /// Formats that could not be made, with the reason (no table found, no text read).
    pub unmade: Vec<(OutFormat, String)>,
    /// The words of every kept page, as read.
    pub pages: Vec<PageText>,
    /// Pages won by each language when the language was chosen page by page.
    pub langs: Vec<(String, usize)>,
    /// Language tag of the documents (`ro`).
    pub lang_tag: String,
    /// Pages that could not be read: (name, reason).
    pub failed: Vec<(String, String)>,
    pub skipped_blank: usize,
    pub words: usize,
    /// The OCR engine that was used (its version line).
    pub engine: String,
    pub secs: f32,
}

pub enum Finished {
    Converted(Box<Outcome>),
    /// The PDF was written again with the corrections.
    PdfUpdated,
}

/// A run in the background.
pub struct Handle {
    pub cancel: Arc<AtomicBool>,
    pub done: Arc<AtomicUsize>,
    pub total: usize,
    pub started: Instant,
    pub rx: mpsc::Receiver<Result<Finished, String>>,
}

/// What to do.
pub enum Mode {
    /// Read the pages and write all the files.
    Full,
    /// Write the PDF again with the corrected text of these pages `(sheet, half, text)`.
    Pdf {
        fix: Vec<(usize, Option<u8>, String)>,
        target: PathBuf,
    },
}

pub fn start(req: Request, mode: Mode, ctx: Option<egui::Context>) -> Handle {
    let cancel = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicUsize::new(0));
    let total = req.pages.len();
    let (tx, rx) = mpsc::channel();
    let (c2, d2) = (cancel.clone(), done.clone());
    std::thread::spawn(move || {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            execute(&req, mode, &c2, &d2, ctx.as_ref())
        }))
        .unwrap_or_else(|_| Err("internal error".to_string()));
        let _ = tx.send(r);
        if let Some(c) = &ctx {
            c.request_repaint();
        }
    });
    Handle {
        cancel,
        done,
        total,
        started: Instant::now(),
        rx,
    }
}

/// The engine's process-wide settings for one run; dropped, they go back to their defaults.
struct Globals;

impl Globals {
    fn set(req: &Request, fix: Option<Vec<(usize, Option<u8>, String)>>, salt: &str) -> Globals {
        ocrzones::set(Vec::new(), Vec::new());
        corrections::clear();
        if let Some(f) = fix {
            corrections::set_keyed(f);
        }
        let lang = req.prefs.lang;
        autolang::set(lang.ocr_lang(), lang.candidates().unwrap_or_default());
        let _ = autolang::take_wins();
        let _ = ocrcache::set(req.work.join("ocr-cache"), salt);
        legatorocr_engine::set_accurate(req.prefs.careful);
        Globals
    }
}

impl Drop for Globals {
    fn drop(&mut self) {
        ocrzones::set(Vec::new(), Vec::new());
        corrections::clear();
        autolang::set("", Vec::new());
        ocrcache::unset();
        legatorocr_engine::set_accurate(false);
    }
}

/// The settings of the pages for this request: the kind of document, OCR on in the chosen language.
/// Only the Tesseract program is taken from the user's own settings; zones, erase areas and the
/// like that were left in the advanced mode do not leak into a simple conversion.
pub fn build_settings(req: &Request) -> UiSettings {
    let mut s = UiSettings {
        tesseract: req.tesseract.clone(),
        ..UiSettings::default()
    };
    req.prefs.doc_type.apply(&mut s);
    // the resolution comes from the file when it says so, else from the picture's size (a phone
    // photo has no dpi but is far larger than any scan)
    if let Some(first) = req.pages.first() {
        if let Some(d) = legatorocr_engine::files::detect_dpi(first)
            .or_else(|| legatorocr_engine::files::photo_dpi_guess(first))
        {
            s.dpi = d;
        }
    }
    s.ocr = true;
    s.use_osd = req.osd;
    s.skip_blank = true;
    s.pdfa = req.prefs.pdfa;
    s.ocr_langs = req
        .prefs
        .lang
        .ocr_lang()
        .split('+')
        .map(str::to_string)
        .collect();
    s
}

fn ocr_options(req: &Request, s: &UiSettings) -> legatorocr_engine::ocr::OcrOptions {
    let mut o = s.ocr_options();
    o.modern_spelling = req.prefs.modern_ro;
    o
}

/// Where the picture of a page is kept (`sheet` and which half of a cut sheet).
pub fn thumb_path(dir: &Path, sheet: usize, half: Option<u8>) -> PathBuf {
    let h = match half {
        None => "",
        Some(0) => "l",
        Some(_) => "r",
    };
    dir.join(format!("{sheet:05}{h}.jpg"))
}

pub fn thumbs_dir(work: &Path) -> PathBuf {
    work.join("pages")
}

fn save_thumb(pg: &legatorocr_core::Page, path: &Path) -> Result<(), String> {
    use image::codecs::jpeg::JpegEncoder;
    let d = pg.image.to_dynamic();
    let d = if d.width().max(d.height()) > THUMB_SIDE {
        d.thumbnail(THUMB_SIDE, THUMB_SIDE)
    } else {
        d
    };
    let mut buf = Vec::new();
    d.to_rgb8()
        .write_with_encoder(JpegEncoder::new_with_quality(&mut buf, 80))
        .map_err(|e| e.to_string())?;
    write_atomic(path, &buf).map_err(|e| e.to_string())
}

fn execute(
    req: &Request,
    mode: Mode,
    cancel: &AtomicBool,
    done: &AtomicUsize,
    ctx: Option<&egui::Context>,
) -> Result<Finished, String> {
    let t0 = Instant::now();
    if req.pages.is_empty() {
        return Err("no pages".to_string());
    }
    let s = build_settings(req);
    let ocr = ocr_options(req, &s);
    // every language that will be tried must be installed for the engine that would read it
    let langs: Vec<String> = match req.prefs.lang.candidates() {
        Some(c) => c,
        None => vec![ocr.lang.clone()],
    };
    let mut engine = String::new();
    for l in &langs {
        let o = legatorocr_engine::ocr::OcrOptions {
            lang: l.clone(),
            ..ocr.clone()
        };
        let v = check_ocr(&o).map_err(|e| format!("{e:#}"))?;
        if engine.is_empty() {
            engine = v;
        }
    }
    let (fix, pdf_target) = match mode {
        Mode::Full => (None, None),
        Mode::Pdf { fix, target } => (Some(fix), Some(target)),
    };
    let _g = Globals::set(req, fix, &engine);

    let sheets: Vec<SheetInput> = req
        .pages
        .iter()
        .map(|p| SheetInput {
            path: p.clone(),
            settings: s.to_core(&SheetAdjust::default()),
        })
        .collect();

    // where each file will go: nothing the person has is replaced
    let wanted: Vec<OutFormat> = match &pdf_target {
        Some(_) => vec![OutFormat::Pdf],
        None => OutFormat::ALL
            .into_iter()
            .filter(|f| req.prefs.has(*f))
            .collect(),
    };
    let targets: Vec<(OutFormat, PathBuf)> = match &pdf_target {
        Some(t) => vec![(OutFormat::Pdf, t.clone())],
        None => {
            std::fs::create_dir_all(&req.out_dir)
                .map_err(|e| format!("{}: {e}", req.out_dir.display()))?;
            let exts: Vec<&str> = wanted.iter().map(|f| f.ext()).collect();
            let stem = free_stem(&req.out_dir, &req.stem, &exts);
            wanted
                .iter()
                .map(|f| (*f, req.out_dir.join(format!("{stem}.{}", f.ext()))))
                .collect()
        }
    };
    for (_, p) in &targets {
        check_writable(p).map_err(|e| format!("{e:#}"))?;
    }
    let title = targets
        .first()
        .and_then(|(_, p)| p.file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| req.stem.clone());

    let want_pdf = wanted.contains(&OutFormat::Pdf);
    let pdf = want_pdf.then(|| PdfExport {
        quality: s.pdf_quality,
        max_dpi: 0,
        ocr: Some(ocr.clone()),
        title: Some(title.clone()),
        meta: PdfMeta {
            created_unix: Some(legatorocr_engine::now_unix()),
            ..Default::default()
        },
        bookmarks: false,
        front_matter: 0,
        pdfa: req.prefs.pdfa,
    });
    let job = ExportJob {
        sheets: &sheets,
        pdf,
        skip_blank: true,
        keep_going: true,
        osd: (req.osd && s.use_osd).then(|| ocr.clone()),
        uniform_size: false,
        text_ocr: (!want_pdf).then(|| ocr.clone()),
        skip_duplicates: false,
        split_on_blank: false,
        split_on_barcode: false,
    };
    let thumbs = thumbs_dir(&req.work);
    let keep_pictures = pdf_target.is_none();
    if keep_pictures {
        let _ = std::fs::remove_dir_all(&thumbs);
        std::fs::create_dir_all(&thumbs).map_err(|e| format!("{}: {e}", thumbs.display()))?;
    }
    let res = run_export(
        &job,
        cancel,
        &|i, pg| {
            if keep_pictures {
                // a missing picture only costs the side-by-side view of that page
                let _ = save_thumb(pg, &thumb_path(&thumbs, i, pg.split_index));
            }
        },
        &|d, _| {
            done.store(d, Ordering::Relaxed);
            if let Some(c) = ctx {
                c.request_repaint();
            }
        },
    )
    .map_err(|e| {
        let m = format!("{e:#}");
        if m.contains("cancelled") {
            "cancelled".to_string()
        } else {
            m
        }
    })?;

    if let Some(target) = pdf_target {
        let bytes = res.pdf.ok_or_else(|| "no PDF was made".to_string())?;
        write_atomic(&target, &bytes).map_err(|e| e.to_string())?;
        return Ok(Finished::PdfUpdated);
    }

    let failed: Vec<(String, String)> = res
        .failed
        .iter()
        .map(|(p, e)| {
            (
                p.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                e.clone(),
            )
        })
        .collect();
    if res.page_texts.is_empty() {
        return Err(match failed.first() {
            Some((n, e)) => format!("{n}: {e}"),
            None => "no text recognised".to_string(),
        });
    }
    let wins = autolang::take_wins();
    let first_lang = wins
        .first()
        .map(|(l, _)| l.clone())
        .unwrap_or_else(|| req.prefs.lang.ocr_lang().to_string());
    let lang_tag = retext::bcp47(&first_lang).to_string();

    let mut files = Vec::new();
    let mut unmade = Vec::new();
    for (f, path) in &targets {
        let bytes: Result<Vec<u8>, String> = match f.text() {
            None => res.pdf.clone().ok_or_else(|| "no PDF was made".to_string()),
            Some(t) => retext::render(t, &res.page_texts, &title, &lang_tag),
        };
        match bytes {
            Ok(b) => {
                write_atomic(path, &b).map_err(|e| format!("{}: {e}", path.display()))?;
                files.push((*f, path.clone()));
            }
            Err(e) => unmade.push((*f, e)),
        }
    }
    if files.is_empty() {
        return Err(unmade
            .first()
            .map(|(_, e)| e.clone())
            .unwrap_or_else(|| "nothing was written".to_string()));
    }
    Ok(Finished::Converted(Box::new(Outcome {
        request: req.clone(),
        files,
        unmade,
        words: res.words,
        pages: res.page_texts,
        langs: wins,
        lang_tag,
        failed,
        skipped_blank: res.skipped_blank,
        engine,
        secs: t0.elapsed().as_secs_f32(),
    })))
}

#[cfg(test)]
mod tests {
    use super::super::model::{DocType, LangChoice};
    use super::*;

    /// A real run over pages named in the environment, for a person checking precision by hand:
    /// `LEGATOROCR_E2E_PAGES=a.png:b.png LEGATOROCR_E2E_OUT=/tmp/out cargo test -p legatorocr-gui
    /// e2e -- --ignored --nocapture`. Optional: `LEGATOROCR_E2E_TYPE` (printed, book, newspaper,
    /// form, old, photo), `LEGATOROCR_E2E_LANG` (auto, ro, en, fr …), `LEGATOROCR_E2E_FORMATS`
    /// (docx,pdf,txt …), `LEGATOROCR_E2E_CAREFUL=1`.
    #[test]
    #[ignore = "needs sample pages (LEGATOROCR_E2E_PAGES)"]
    fn e2e_from_the_environment() {
        let Some(pages) = std::env::var_os("LEGATOROCR_E2E_PAGES") else {
            panic!("set LEGATOROCR_E2E_PAGES to page files separated by ':'");
        };
        let pages: Vec<PathBuf> = std::env::split_paths(&pages).collect();
        let out = PathBuf::from(
            std::env::var("LEGATOROCR_E2E_OUT").unwrap_or_else(|_| "/tmp/legatorocr-e2e".into()),
        );
        let mut prefs = Prefs {
            out_dir: Some(out.clone()),
            ..Prefs::default()
        };
        if let Some(t) = std::env::var("LEGATOROCR_E2E_TYPE")
            .ok()
            .and_then(|v| DocType::from_id(&v))
        {
            prefs.set_type(t);
        }
        if let Some(l) = std::env::var("LEGATOROCR_E2E_LANG")
            .ok()
            .and_then(|v| LangChoice::from_id(&v))
        {
            prefs.lang = l;
        }
        if let Ok(f) = std::env::var("LEGATOROCR_E2E_FORMATS") {
            prefs.formats = f.split(',').filter_map(OutFormat::from_id).collect();
            prefs.formats.sort();
        }
        prefs.careful = std::env::var("LEGATOROCR_E2E_CAREFUL").is_ok_and(|v| v == "1");
        let work = out.join("work");
        let req = Request::new(pages, prefs, String::new(), false, work);
        let h = start(req, Mode::Full, None);
        let r =
            h.rx.recv()
                .expect("the run ends")
                .expect("the run succeeds");
        let Finished::Converted(o) = r else {
            panic!("not a conversion")
        };
        println!("engine: {}", o.engine);
        println!(
            "pages: {}  words: {}  skipped blank: {}  secs: {:.1}",
            o.pages.len(),
            o.words,
            o.skipped_blank,
            o.secs
        );
        println!("languages: {:?} (tag {})", o.langs, o.lang_tag);
        for (f, p) in &o.files {
            println!(
                "wrote {:?}: {} ({} bytes)",
                f,
                p.display(),
                std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
            );
        }
        for (f, e) in &o.unmade {
            println!("not made {f:?}: {e}");
        }
        for (n, e) in &o.failed {
            println!("failed {n}: {e}");
        }
    }
}
