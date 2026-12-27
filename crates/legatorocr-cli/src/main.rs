mod collection;
mod escl;
mod fff;
mod newtools;
use anyhow::{bail, Context, Result};
use clap::{CommandFactory, Parser, ValueEnum};
use legatorocr_core::{HAlign, OutputMode, Settings, SplitMode, Threshold, VAlign};
use legatorocr_engine::project::{Project, SheetAdj};
use legatorocr_engine::{
    check_ocr,
    files::{collect_images, detect_dpi},
    ocr::OcrOptions,
    run_export, write_atomic, ExportJob, PdfExport, SheetInput,
};
use std::path::{Path, PathBuf};
use std::sync::{atomic::AtomicBool, Mutex};

#[derive(Copy, Clone, ValueEnum)]
enum Mode {
    Color,
    Gray,
    Bw,
    /// 1-bit text + colour picture patches.
    Mixed,
    /// 1-bit text over a low-resolution colour background (smallest colour PDFs).
    Hybrid,
}

#[derive(Copy, Clone, ValueEnum)]
enum Split {
    Auto,
    Off,
    Middle,
}

#[derive(Copy, Clone, ValueEnum)]
enum Fmt {
    Png,
    Tiff,
    Jpeg,
    None,
}

/// LegatorOCR — independently implemented scan post-processor: split, deskew, crop, clean,
/// then export to PDF with optional OCR text layer.
#[derive(Parser)]
#[command(
    name = "legatorocr",
    version,
    about,
    after_help = "Collections: `legatorocr collection --help` (new, add, list, run, search) gathers newspapers, magazines and books in one .lgrcol file, processes them in a batch and searches their text."
)]
struct Cli {
    /// Input page images (PNG, JPEG, TIFF, BMP) and scanned PDFs, in reading order.
    #[arg(required_unless_present_any = ["project", "list_profiles", "save_profile", "make_separator", "ocr_languages", "doctor", "install_modules", "scan_escl", "watch", "verify_bag", "verify_epub", "verify_ocfl", "timestamp", "timestamp_verify", "sign_pdf", "pades_lt", "pades_lta", "pades_level", "verify_pdf_signatures", "pdfa_check", "decode_worker", "fuse_frames", "propagate_examples", "verify_document", "integrity_hints", "mcp", "measure_edge", "fadgi_levels", "backup_from", "efactura", "merkle_root", "merkle_verify", "merkle_verify_consistency", "verify_sums", "extract_project", "search_preset", "search_help", "check_update"])]
    inputs: Vec<PathBuf>,

    /// Load settings and page list (with per-page adjustments) from a `.lgr` project
    /// saved by the GUI or `--save-project`, or a ScanTailor project (`.ScanTailor`: scan list and
    /// rotation only; skew, split and content are found again). Its processing settings replace the
    /// command-line ones; output options (`--pdf`, `--ocr`, …) still apply.
    #[arg(long)]
    project: Option<PathBuf>,

    /// Start from a named profile (built-in or saved in the user's profiles folder);
    /// like `--project`, its processing settings replace the command-line ones.
    #[arg(long)]
    profile: Option<String>,

    /// List the available profiles and exit.
    #[arg(long)]
    list_profiles: bool,

    /// Save the effective processing settings as a user profile with this name.
    #[arg(long)]
    save_profile: Option<String>,

    /// Write the effective settings and page list to a `.lgr` project file.
    #[arg(long)]
    save_project: Option<PathBuf>,

    /// Directory for processed page images.
    #[arg(short = 'o', long, default_value = "legatorocr-out")]
    out_dir: PathBuf,

    /// Image format for processed pages (`none` = PDF only).
    #[arg(long, value_enum, default_value = "png")]
    format: Fmt,

    /// JPEG quality for `--format jpeg` page images.
    #[arg(long, default_value_t = 90)]
    jpeg_quality: u8,

    /// Only report pages whose size differs clearly from the rest of the book
    /// (missing corners, foldouts, wrong-size inserts) and exit.
    #[arg(long)]
    report_outliers: bool,

    /// Write an HTML contact sheet (thumbnails, sizes, skew; odd pages highlighted).
    #[arg(long)]
    report: Option<PathBuf>,

    /// Write all (black & white) pages into one multi-page Group 4 TIFF.
    #[arg(long)]
    multitiff: Option<PathBuf>,

    /// Write all processed pages into one PDF. Output paths (also --txt, --hocr, --json,
    /// --docx, --package) may use {date}, {year}, {month}, {day} and {name} (the first input's
    /// name); folders are created: --pdf "archive/{year}/{month}/{date}_{name}.pdf".
    #[arg(long)]
    pdf: Option<PathBuf>,

    /// JPEG quality inside the PDF for colour/gray pages (0 = lossless Flate).
    #[arg(long, default_value_t = 80)]
    pdf_quality: u8,

    /// PDF document information: author, subject, keywords.
    #[arg(long)]
    author: Option<String>,
    #[arg(long)]
    subject: Option<String>,
    #[arg(long)]
    keywords: Option<String>,

    /// Also write the recognised text of all pages to this file (needs --ocr).
    #[arg(long, alias = "sidecar")]
    txt: Option<PathBuf>,

    /// Also write an hOCR file with word boxes and confidences (needs --ocr).
    #[arg(long)]
    hocr: Option<PathBuf>,

    /// Clean the .txt and .docx text for Romanian: ș/ț with comma-below, words split at a line end
    /// joined, typographic quotes, spacing around punctuation. The PDF text layer and hOCR keep
    /// the raw words (needs --ocr).
    #[arg(long)]
    clean_text: bool,

    /// With --clean-text: write ş ţ (cedilla) instead of the standard ș ț (comma below), for
    /// programs and fonts that only know the cedilla letters.
    #[arg(long)]
    cedilla: bool,

    /// With --ocr: leave running heads, running feet and printed page numbers out of the .txt and
    /// .docx text (the first or last line of a page that repeats, digits ignored, on at least
    /// half of the pages; needs four pages). The lines taken out are listed on stderr; the PDF text
    /// layer, hOCR and JSON keep everything.
    #[arg(long)]
    drop_running_heads: bool,

    /// With --ocr: your own corrections for the .txt and .docx text, one `wrong => right` per
    /// line (`#` starts a comment). Whole words only, applied in file order after --clean-text.
    /// The PDF text layer, hOCR and JSON keep the raw words.
    #[arg(long, value_name = "FILE")]
    find_replace: Option<PathBuf>,

    /// Keep only these input pages, counted after folders and PDFs are expanded: `1-10,15,20-`
    /// (from 1; an open end runs to the last page).
    #[arg(long, value_name = "RANGE")]
    pages: Option<String>,

    /// For a stack scanned on a feeder that does one side at a time: the inputs are all the
    /// fronts, then all the backs in reverse order (as they come out of the feeder). Puts them
    /// in reading order: front 1, back 1, front 2, back 2, ...
    #[arg(long)]
    duplex_adf: bool,

    /// Reverse the order of all input pages (a stack scanned from the last page).
    #[arg(long)]
    reverse: bool,

    /// Show what would be done (the pages in the order they would be processed, and the files
    /// that would be written) and stop; nothing is processed or written. For checking a big
    /// batch, a page range or a duplex order before the long run.
    #[arg(long)]
    dry_run: bool,

    /// Leave out PDF inputs that already have a text layer (only scans without text are
    /// processed), so a half-finished batch can be run again without redoing finished files.
    #[arg(long)]
    skip_text: bool,

    /// What to do with PDF inputs that already have text: `skip` (same as --skip-text), `redo`
    /// or `force` (default: the page is rebuilt from its image and read again; the old text
    /// layer is never kept, so these two behave the same).
    #[arg(long, value_parser = ["skip", "redo", "force"], value_name = "MODE")]
    ocr_mode: Option<String>,

    /// Write a table of the PDFs this run produced (title, file, size, SHA-256) to this file; the
    /// extension picks the format: `.csv`, else HTML (needs --pdf).
    #[arg(long)]
    catalog: Option<PathBuf>,

    /// Write a Dublin Core record `<pdf>.dc.xml` beside every PDF (title, author, subject,
    /// keywords, rights, language) for library catalogues (needs --pdf).
    #[arg(long)]
    dublin_core: bool,

    /// Also write ALTO v4 XML (word boxes and confidences, the library standard) (needs --ocr).
    #[arg(long)]
    alto: Option<PathBuf>,

    /// Write one JSON object per paragraph (JSON Lines) for citation-grounded research tools:
    /// source file, page, printed page label (with --page-labels), text (cleaned with
    /// --clean-text), box in page pixels and as fractions, language, mean OCR confidence, SHA-256
    /// of the page image, a stable passage id and a "cite" string. Needs --ocr. Schema in README.
    #[arg(long, value_name = "FILE")]
    passages_jsonl: Option<PathBuf>,
    /// With --ocr and --article-crops: the text to look for (case and diacritics ignored, a word
    /// broken with a hyphen at the end of a line is found), e.g. `Voyager`.
    #[arg(long, value_name = "TEXT")]
    article_query: Option<String>,
    /// With --article-query: write into DIR one PNG per article that contains the text, cut from
    /// the processed page (`<file>_p<page>_<n>.png`). The article is the column of the hit, from
    /// its headline down to the next headline or gap; an article that goes on in another column or
    /// page is cut there. Prints the files and the first words of each.
    #[arg(long, value_name = "DIR")]
    article_crops: Option<PathBuf>,

    /// Title used in the "cite" string of --passages-jsonl ("<title> p.<label>"); default: the
    /// source file name without extension.
    #[arg(long, value_name = "TEXT")]
    passages_title: Option<String>,

    /// Also write PAGE XML, one `page_NNNN.xml` per page, into this folder (needs --ocr).
    #[arg(long)]
    page_xml: Option<PathBuf>,

    /// Also write the recognised words as structured JSON: per page its size and dpi, per word
    /// the text, box (pixels of the processed page), confidence and line (needs --ocr).
    #[arg(long)]
    json: Option<PathBuf>,

    /// Write the recognised text as an FFF envelope (`document/ocr`, `.fff.json`) for the next app in the
    /// source chain: LegatorOCR -> TEZAUR (`tezaur ingest --fff-in`) -> VERIGA -> AcademiSearch. Carries the text
    /// per page and the SHA-256 of the scan; works offline (needs --ocr). Spec: docs/FFF-ENVELOPE.md in the hub.
    #[arg(long, value_name = "FILE")]
    fff_out: Option<PathBuf>,

    /// Title for --fff-out (default: first heading of the recognised text).
    #[arg(long, value_name = "TEXT")]
    fff_title: Option<String>,

    /// Publication year for --fff-out (makes the reference citable as Author (Year)).
    #[arg(long, value_name = "YYYY")]
    fff_year: Option<String>,

    /// Also write the recognised text as an editable Word document, one page break per
    /// scanned page (needs --ocr).
    #[arg(long)]
    docx: Option<PathBuf>,

    /// Also write the recognised text as a reflowable EPUB 3 book (needs --ocr): headings become
    /// the table of contents, every scanned page leaves a page-break marker (page-list), tables
    /// stay tables. For screen readers, e-readers and audiobook tools. Not checked with EPUBCheck.
    #[arg(long)]
    epub: Option<PathBuf>,

    /// Also write the recognised text as Markdown (needs --ocr): headings as `##`, tables as pipe
    /// tables, columns read one after the other, `<!-- page N -->` before every page. For notes
    /// tools, static sites and language-model pipelines.
    #[arg(long)]
    markdown: Option<PathBuf>,

    /// Also pack the processed page images into a comic-book archive (CBZ, a ZIP of the pages in
    /// reading order) that e-readers and comic viewers open. Needs --format png or jpeg.
    #[arg(long, value_name = "FILE.cbz")]
    cbz: Option<PathBuf>,

    /// With --tei: also write a TEI facsimile. Each page image (the processed page, PNG) is
    /// written into DIR, and the TEI file gets a facsimile element with one surface per page
    /// (pixel extent) and one rectangular zone per paragraph, heading and table; page breaks
    /// and those blocks point to their surface / zone. Coordinates are pixels of the written
    /// image, origin at its top-left corner.
    #[arg(long, value_name = "DIR", requires = "tei")]
    tei_facsimile: Option<PathBuf>,

    /// Check an EPUB 3 file (one made by --epub or any other): container, package document,
    /// navigation document, XML well-formedness (no external entities, no XInclude), media types
    /// and fallback chains, resource locations, accessibility discovery metadata, the
    /// accessibility conformance claim and page navigation. Prints errors and warnings with the
    /// requirement; exit 1 on an error; then exit. Not a full EPUB validator.
    #[arg(long, value_name = "FILE")]
    verify_epub: Option<PathBuf>,

    /// Also write the recognised text as TEI P5 XML: a page break per scanned page, paragraphs,
    /// tables, columns (needs --ocr). Page structure only; no headings, notes or index markup.
    #[arg(long)]
    tei: Option<PathBuf>,

    /// SEARCH instead of processing: find this phrase in the given files and folders (PDF
    /// text layers, .txt, .hocr/.html, .docx, and all of these inside .zip). Ignores case
    /// and diacritics (`mobila` finds `Mobilă`, also across a line break). Exit status 1
    /// when nothing is found (2 when, in addition, some files could not be read).
    #[arg(long, value_name = "TEXT")]
    search: Option<String>,

    /// SEARCH for a ready-made pattern instead of text: cui, iban-ro, invoice, email,
    /// phone-ro, date, amount (see --search-help). Same files and options as --search.
    #[arg(long, value_name = "NAME", conflicts_with = "search")]
    search_preset: Option<String>,

    /// List the --search-preset names and what each finds.
    #[arg(long)]
    search_help: bool,

    /// With --search: TEXT is a regular expression, matched line by line.
    #[arg(long)]
    search_regex: bool,

    /// With --search: the text is a boolean query: AND / OR / NOT (or + and -), "phrase", ? and *
    /// wildcards, /regex/ and `word~1` for one-letter OCR slips; case and Romanian diacritics are
    /// ignored. Per line. Example: --search 'brasov AND (factura OR contract~1)'.
    #[arg(long)]
    search_query: bool,

    /// With --search: match case and diacritics exactly.
    #[arg(long)]
    search_exact: bool,

    /// With --search: stop after this many hits.
    #[arg(long, value_name = "N", default_value_t = 0)]
    search_max: usize,

    /// Drop a page that is almost identical to the previous one (double feed).
    #[arg(long)]
    skip_duplicates: bool,

    /// With --search: also match the old Romanian spelling of 1953-1993 (textbooks, books of the
    /// time): `sunt` finds `sînt`, `pânză` finds `pînză`, `când` finds `cînd`, and `ş ţ` match
    /// `ș ț`. The query and each line are also compared after rewriting `î` inside a word to
    /// `â` and `sînt/sîntem/sînteți` to `sunt/suntem/sunteți`; the search as typed still runs, so
    /// nothing found before is lost. Works with --search-query, wildcards and NEAR; ignored
    /// with --search-regex.
    #[arg(long)]
    search_old_orthography: bool,

    /// Treat blank pages as separators and write one PDF per document
    /// (`name_001.pdf`, `name_002.pdf`, …). Needs --pdf.
    #[arg(long)]
    split_on_blank: bool,

    /// Treat pages carrying a bar code (Code 128, EAN-13, ITF or Code 39) as separators (the page is dropped) and
    /// write one PDF per document, named after the bar code (`name_001_<code>.pdf`).
    /// Print separators with --make-separator. Needs --pdf.
    #[arg(long)]
    split_on_barcode: bool,

    /// Compare two text files, REFERENCE then OCR-OUTPUT (the two INPUTS), and print the
    /// character and word error rates. Case counts, whitespace and ş/ţ vs ș/ț do not.
    #[arg(long)]
    compare_text: bool,

    /// Also write every processed page as an SVG outline drawing into DIR (`page_001.svg`, ...):
    /// black-and-white (Otsu), ink/paper borders followed pixel edge by pixel edge, simplified
    /// to within --vectorize-tolerance pixels. For ornaments and technical drawings that are to
    /// be cut or redrawn. Polylines only: no curve fitting, no symmetry correction.
    #[arg(long, value_name = "DIR")]
    vectorize: Option<PathBuf>,

    /// With --vectorize: simplification tolerance in pixels.
    #[arg(long, default_value_t = 0.5)]
    vectorize_tolerance: f64,

    /// With --vectorize: outlines smaller than this many square pixels are dropped as specks.
    #[arg(long, default_value_t = 12.0)]
    vectorize_min_area: f64,

    /// Sealed mode: refuse the features that use the network (--timestamp / time-stamp
    /// requests, --install-modules, --scan-escl and --check-update). Also on when
    /// LEGATOROCR_OFFLINE=1. It is a refusal inside this program, not a firewall: programs you
    /// point it at (Tesseract, an ONNX script) are not restricted.
    #[arg(long)]
    offline: bool,
    /// Ask api.github.com whether a newer LegatorOCR has been released, print the answer and exit.
    /// Only when you give this option, never by itself; nothing is downloaded or installed.
    /// GitHub sees your IP address. Needs curl. Refused with --offline.
    #[arg(long)]
    check_update: bool,
    /// Scan from a network scanner over eSCL (AirScan / Mopria), plain HTTP only: `HOST`,
    /// `HOST:PORT` or `http://HOST[:PORT][/ROOT]` (root defaults to /eSCL). The pages are saved as
    /// scan-0001.jpg, … in --scan-dir and then processed like any other input. No discovery: give
    /// the address (the scanner's web page or your router lists it). HTTPS scanners are not
    /// supported. Tested against a stand-in server only, not a real scanner. Refused with --offline.
    #[arg(long, value_name = "HOST")]
    scan_escl: Option<String>,
    /// With --scan-escl: folder for the scanned pages.
    #[arg(long, default_value = "scan", value_name = "DIR")]
    scan_dir: PathBuf,
    /// With --scan-escl: resolution, 75 to 1200.
    #[arg(long, default_value_t = 300)]
    scan_dpi: u32,
    /// With --scan-escl: color, gray or bw.
    #[arg(long, default_value = "color")]
    scan_mode: String,
    /// With --scan-escl: platen (one page) or feeder (until the feeder is empty).
    #[arg(long, default_value = "platen")]
    scan_source: String,
    /// With --scan-escl: stop after this many pages (0 = no limit).
    #[arg(long, default_value_t = 0)]
    scan_pages: usize,
    /// With --scan-escl: only scan and save the pages; do not process them.
    #[arg(long)]
    scan_only: bool,
    /// With the built-in OCR: read every line three times (shifted a pixel up and down) and
    /// average, for difficult scans. About 1.7 times slower; on the magazine test pages the
    /// error rate went 3.66 % -> 3.39 %, on clean books and brochures it made no difference.
    #[arg(long)]
    accurate: bool,

    /// With --compare-text: also write FILE.html, the two texts merged word by word (words only in
    /// the first struck out in red, words only in the second underlined in green). Works for two
    /// editions of a book as well as for an OCR output against a corrected text.
    #[arg(long, value_name = "FILE.html")]
    diff_html: Option<PathBuf>,

    /// Show which of the eight interface languages (ro en fr it es pt de hu) have a
    /// recognition model installed, and how to get the missing ones; then exit.
    #[arg(long)]
    ocr_languages: bool,

    /// Check which optional helpers (Tesseract and its language models, pdftoppm, mutool,
    /// Ghostscript, qpdf) are installed and what a missing one costs; then exit.
    #[arg(long)]
    doctor: bool,

    /// Install the optional helpers with this system's package manager (apt, dnf, pacman,
    /// Homebrew or winget): `all` (default), `missing` (only what --doctor reports), or a
    /// list such as `tesseract,renderers,qpdf,onnx`. Tesseract comes with all eight interface
    /// languages. Without --yes it only prints the commands; then exit.
    #[arg(long, value_name = "MODULES", num_args = 0..=1, default_missing_value = "all")]
    install_modules: Option<String>,

    /// Run the commands of --install-modules instead of only printing them (sudo is added
    /// when you are not root and asks for your password itself).
    #[arg(long, requires = "install_modules")]
    yes: bool,

    /// Package manager for --install-modules when it is not detected: apt, dnf, pacman, brew
    /// or winget.
    #[arg(long, value_name = "NAME", requires = "install_modules")]
    package_manager: Option<String>,

    /// List PDFs among the inputs that contain JavaScript, launch actions, embedded files,
    /// actions on open, form submission or rich media; then exit. A static look at the
    /// dictionaries only: nothing is executed, and a clean result is not a guarantee.
    #[arg(long)]
    scan_active: bool,

    /// After export, read the PDF's text layer back and compare it with the OCR text
    /// (needs --ocr and --pdf); warns when copy/search would fail.
    #[arg(long)]
    verify_text: bool,

    /// Use printed page numbers found by OCR as the PDF's page labels (a viewer then shows
    /// "17" for the page that carries 17, even after an unnumbered cover). Needs --ocr.
    #[arg(long)]
    page_labels: bool,

    /// After the run, print for every page what was decided and why: rotation, split, skew
    /// angle, blank or not, where the content was found, resolution.
    #[arg(long)]
    explain: bool,

    /// OCR only this rectangle, X,Y,W,H in mm on the processed page (origin top-left, like
    /// --picture-zone), optionally in its own language: `20,30,170,40=eng`. Repeatable: the
    /// zones are read in the order given, which is the reading order. Without any zone the whole
    /// page is read. Add `#table` (`20,30,170,80#table`) to read a zone as one block, row by row
    /// (a table). Needs --ocr.
    #[arg(long, value_name = "X,Y,W,H[=LANG][#table]")]
    ocr_zone: Vec<String>,

    /// Leave out the words whose centre lies in this rectangle (X,Y,W,H mm): a stamp, a running
    /// header, a margin note. Repeatable. Needs --ocr.
    #[arg(long, value_name = "X,Y,W,H")]
    ocr_ignore: Vec<String>,

    /// Mark a picture in the tagged PDF as a figure with alternative text: `PAGE,X,Y,W,H=TEXT`
    /// (page of the whole PDF from 1; mm from the top left). Repeatable. You write the
    /// description, the program does not look at the picture. PDF/A level A needs one for every
    /// picture. Needs --tagged-pdf (or --pdfa-level A).
    #[arg(long, value_name = "PAGE,X,Y,W,H=TEXT")]
    figure: Vec<String>,

    /// Choose the OCR language of every page from this list, e.g. `ron,eng,fra`: each candidate
    /// reads the page; the language whose small common words the text is clearly made of wins,
    /// otherwise the candidate with the most confidently read characters. Time grows
    /// with the length of the list (use --ocr-cache for repeated runs). Pages named by
    /// --page-lang and zones with their own language are left alone. Needs --ocr.
    #[arg(long, value_name = "LANGS", value_delimiter = ',')]
    lang_auto: Vec<String>,

    /// OCR language per input page, e.g. `1-40=ron,41-44=eng+fra,45-=ron` (pages counted from 1
    /// in input order; the last matching rule wins; other pages use --lang). Needs --ocr.
    #[arg(long, value_name = "RULES")]
    page_lang: Option<String>,

    /// Phone-capture ingest: order the photos by EXIF capture time (when every file has one)
    /// and keep only the sharpest frame of each burst; lists what was left out.
    #[arg(long)]
    burst: bool,

    /// With --burst: also leave out the frames that cannot be pages (a hand over the lens, a
    /// dark or flat frame, a frame with far less detail than the others). Without this they
    /// are only listed. Needs --burst.
    #[arg(long, requires = "burst")]
    burst_drop_unusable: bool,

    /// With --burst: frames closer than this many seconds count as one burst.
    #[arg(long, default_value_t = 3, value_name = "SECONDS")]
    burst_gap: i64,

    /// Hot folder: keep running and process every scan that appears in DIR (PNG, JPEG, TIFF,
    /// BMP, PDF) once it has stopped growing, with all the other options. `--pdf` must name the
    /// output with `{name}` (or `{title}`) so each file gets its own. Stop with Ctrl+C.
    #[arg(long, value_name = "DIR")]
    watch: Option<PathBuf>,

    /// With --watch: seconds between looks at the folder.
    #[arg(long, default_value_t = 2, value_name = "SECONDS")]
    watch_interval: u64,

    /// With --watch: ignore the files already in the folder when it starts.
    #[arg(long)]
    watch_skip_existing: bool,

    /// Remember OCR results in DIR, keyed by the page's pixels and the OCR settings: a re-run
    /// whose page images are unchanged skips OCR. Entries stop matching by themselves when
    /// the OCR engine or this program is upgraded. Needs --ocr.
    #[arg(long, value_name = "DIR")]
    ocr_cache: Option<PathBuf>,

    /// Write the rights notice from the author's year of death (Romanian law: life + 70 years,
    /// counted from 1 January of the year after the death) instead of typing it. Information
    /// only; special cases need checking. Needs --pdf; not together with --rights-notice.
    #[arg(long, value_name = "YEAR")]
    rights_death_year: Option<i32>,

    /// Author's name for --rights-death-year.
    #[arg(long, value_name = "NAME", requires = "rights_death_year")]
    rights_author: Option<String>,

    /// Assignment deed number for the rights notice (needs --rights-deed-date).
    #[arg(
        long,
        value_name = "NO",
        requires = "rights_deed_date",
        requires = "rights_death_year"
    )]
    rights_deed_number: Option<String>,

    /// Assignment deed date for the rights notice, printed as written.
    #[arg(long, value_name = "DATE", requires = "rights_deed_number")]
    rights_deed_date: Option<String>,

    /// Also copy everything this run wrote into a BagIt 1.0 bag in DIR (a new folder): files
    /// under data/, SHA-256 manifest and tag manifest. Needs --pdf.
    #[arg(long, value_name = "DIR")]
    bagit: Option<PathBuf>,

    /// Also write everything this run wrote as version v1 of an OCFL 1.1 object in DIR (a new
    /// folder; SHA-512 inventory). The object id is --ocfl-id (default: urn:legatorocr: + the PDF's file name).
    /// Needs --pdf. Not checked against the reference OCFL validator.
    #[arg(long, value_name = "DIR")]
    ocfl: Option<PathBuf>,

    /// Object id for --ocfl (for example a URN or a catalogue number).
    #[arg(long, value_name = "ID", requires = "ocfl")]
    ocfl_id: Option<String>,

    /// Check an OCFL object written by --ocfl (inventory sidecar, every file against its SHA-512,
    /// files not in the manifest); exit 1 on any problem; then exit. Not a general validator.
    #[arg(long, value_name = "DIR")]
    verify_ocfl: Option<PathBuf>,

    /// Check a BagIt 1.0 bag (RFC 8493), such as one made by --bagit: declaration, manifests and
    /// tag manifests, unsafe paths, files not listed, Payload-Oxum, every checksum (SHA-256,
    /// SHA-512, SHA-1, MD5). Prints each finding with its category and "complete / valid";
    /// exit 1 unless the bag is valid; then exit.
    #[arg(long, value_name = "DIR")]
    verify_bag: Option<PathBuf>,

    /// After export, read the PDF back and check every page against the page that was meant to
    /// be written: page count, pixel size, a thumbnail comparison. Exit 1 on a problem.
    /// (Layered pages are checked for count and size only.) Needs --pdf.
    #[arg(long)]
    certify: bool,

    /// Store a provenance record in the PDF (Info key /LegatorOCRProvenance, JSON): program
    /// version, time, the input files with SHA-256 and the command-line options (passwords are
    /// left out). Documentation, not a signature. Not with --pdfa. Needs --pdf.
    #[arg(long)]
    provenance: bool,

    /// Print the Merkle root (RFC 6962 style, SHA-256) of a SHA256SUMS.txt and the number of
    /// files; one short value that stands for the whole collection (publish or timestamp it
    /// elsewhere; this program does not call a timestamp service). With --merkle-proof NAME,
    /// also print that file's audit path. With --merkle-expect HEX, exit 1 unless the root matches.
    #[arg(long, value_name = "SHA256SUMS")]
    merkle_root: Option<PathBuf>,

    /// With --merkle-root: print the proof that this file name belongs to the collection.
    #[arg(long, value_name = "NAME", requires = "merkle_root")]
    merkle_proof: Option<String>,

    /// Root to compare with (for --merkle-root and --merkle-verify).
    #[arg(long, value_name = "HEX")]
    merkle_expect: Option<String>,

    /// Check a proof line printed by --merkle-proof ("name hash index count path,path,...")
    /// against the root given with --merkle-expect; exit 1 if it does not lead to that root.
    #[arg(long, value_name = "LINE", requires = "merkle_expect")]
    merkle_verify: Option<String>,

    /// With --merkle-root: keep the files in the order of the lines (insertion order) instead of
    /// sorting by name. Needed for a collection that grows at the end and is checked with
    /// consistency proofs; roots differ from the sorted ones.
    #[arg(long, requires = "merkle_root")]
    merkle_keep_order: bool,

    /// With --merkle-root: print the consistency proof that the first OLD_SIZE files of the list
    /// (in line order, implies --merkle-keep-order) are still the unchanged start of the whole
    /// collection, with the old root and the new root. The proof line is
    /// "consistency: OLD_SIZE NEW_SIZE path,path,...".
    #[arg(long, value_name = "OLD_SIZE", requires = "merkle_root")]
    merkle_consistency: Option<usize>,

    /// Root of the older, smaller collection (for --merkle-verify-consistency).
    #[arg(long, value_name = "HEX")]
    merkle_old_root: Option<String>,

    /// Check a line printed by --merkle-consistency against the old root (--merkle-old-root) and
    /// the new root (--merkle-expect); exit 1 if it does not prove that the old collection is
    /// unchanged inside the new one.
    #[arg(long, value_name = "LINE", requires_all = ["merkle_expect", "merkle_old_root"])]
    merkle_verify_consistency: Option<String>,

    /// Also write the tables found on the pages as an Excel workbook (one sheet per table, named
    /// p<page>-t<n>); plain numbers become numbers, everything else stays text as printed.
    /// Needs --ocr.
    #[arg(long, value_name = "FILE")]
    tables_xlsx: Option<PathBuf>,

    /// Also write the tables found on the pages as one HTML file. Needs --ocr.
    #[arg(long, value_name = "FILE")]
    tables_html: Option<PathBuf>,

    /// Add a PDF bookmark for every page whose upper part carries a heading (a short line
    /// of clearly taller words), titled with its text. A heuristic; pages without a clear
    /// heading get none. Needs --ocr and --pdf.
    #[arg(long)]
    bookmarks_headings: bool,

    /// Print time per stage (load, orientation, clean-up, OCR) and peak memory at the end.
    #[arg(long)]
    timings: bool,

    /// After the run, list scans that may be blurred, cut off at the edge, duplicated or too
    /// low / too high in resolution (heuristics, not verdicts).
    #[arg(long)]
    quality_report: bool,

    /// Add one PDF outline entry (bookmark) per source file.
    #[arg(long)]
    bookmarks: bool,

    /// Write PDF/A-2b structure (embedded text font, XMP metadata, sRGB output intent).
    #[arg(long)]
    pdfa: bool,

    /// Read an e-Factura (RO_CIUS UBL) invoice, .xml or ANAF's .zip: print the key fields and
    /// check that amounts add up and CUI check digits pass (exit 1 on a problem).
    #[arg(long, value_name = "FILE")]
    efactura: Option<PathBuf>,

    /// With --efactura: also apply the EN 16931 business rules (calculation BR-CO-*, decimals
    /// BR-DEC, mandatory fields BR-*) to the fields this program can read, and list each
    /// violated rule with the fields, the value found and the value expected; exit 1 if any.
    /// Not a full Schematron validation: code lists and national rules are not checked.
    #[arg(long, requires = "efactura")]
    efactura_rules: bool,

    /// Black-and-white pages (needs --ocr, --mode bw/mixed/hybrid): read each page with the chosen
    /// threshold and with a global Otsu threshold, keep the one Tesseract is more sure of. About
    /// twice the clean-up and OCR time for pages under 93 % mean confidence.
    #[arg(long)]
    binarize_by_ocr: bool,

    /// Needs --ocr. A page whose read-back looks doubtful (a --certify check fails, or under
    /// --auto-retry-below of its dark pixels lie inside a recognised word) is processed again with
    /// other binarisers (black-and-white modes), deskew flipped, and OCR at another dpi; the
    /// alternative with the best objective score (not Tesseract's confidence) is kept. Printed under
    /// --explain. EXPERIMENTAL and NOT recommended: it failed its gate (ROADMAP 4.24): no gain on
    /// real pages, and it made skewed synthetic pages much worse.
    #[arg(long)]
    auto_retry: bool,

    /// With --auto-retry: retry pages whose ink coverage is under this fraction (0.8 by default;
    /// above 1 retries every page).
    #[arg(long, value_name = "FRACTION", default_value_t = 0.8)]
    auto_retry_below: f64,

    /// Make a scanned paper form fillable: ruled boxes, check boxes and underlines become PDF
    /// form fields over the scan. Needs --pdf; not with --pdfa. Scans with broken or faint
    /// lines lose fields: look at the result in a PDF viewer.
    #[arg(long)]
    form_fields: bool,

    /// Remove personal data for hand-over (needs --ocr): words matching these presets (comma
    /// list from --search-help: cui, iban-ro, email, phone-ro, date, ...) are painted black in
    /// the page and dropped from every text output. Only what OCR read is found: check the
    /// result by eye. Not with image output, --multitiff, --package or --ocr-cache.
    #[arg(long, value_name = "PRESETS", value_delimiter = ',')]
    redact: Vec<String>,

    /// Like --redact, with your own regular expression (repeatable), matched line by line.
    #[arg(long, value_name = "REGEX")]
    redact_regex: Vec<String>,

    /// RFC 3161 time stamp: send the SHA-256 of FILE to --tsa-url (needs curl) and save the
    /// authority's reply as FILE.tsr. Good for a SHA256SUMS.txt or a Merkle root file.
    #[arg(long, value_name = "FILE", requires = "tsa_url")]
    timestamp: Option<PathBuf>,

    /// Address of the time-stamp authority for --timestamp (https://...). Choose one you trust.
    #[arg(long, value_name = "URL")]
    tsa_url: Option<String>,

    /// Check FILE against FILE.tsr (hash and structure; with --tsa-ca also the signature, through
    /// openssl ts -verify). Exit 1 when the file changed.
    #[arg(long, value_name = "FILE")]
    timestamp_verify: Option<PathBuf>,

    /// CA / TSA certificate file (PEM) for --timestamp-verify.
    #[arg(long, value_name = "PEM")]
    tsa_ca: Option<PathBuf>,

    /// Calibrate a fixed phone-over-table rig from ONE photograph (the input) of a blank sheet of
    /// paper lying where the books will lie, and write the profile to FILE: the lens's barrel
    /// distortion (from how the sheet's straight edges bow), the perspective of the table, the true
    /// resolution (from the sheet's size: --phone-paper, default A4) and the lighting fall-off
    /// (from how bright the blank paper is across the sheet). Use it with --table-apply. Valid
    /// only while phone, zoom and lamp stay where they were.
    #[arg(long, value_name = "FILE")]
    table_profile_make: Option<PathBuf>,

    /// Apply a profile made by --table-profile-make to the input photographs: each is undistorted,
    /// squared up to the table plane, evenly lit and given its true resolution, and written as PNG
    /// into the output folder (-o) under the same name. Then process those as usual, without
    /// --perspective and --phone-paper. A thick book's pages lie above the table, so they come out
    /// slightly larger than the stamped resolution says.
    #[arg(long, value_name = "FILE")]
    table_apply: Option<PathBuf>,

    /// Straighten pages from a thread: a dark or coloured thread laid flat across the open book
    /// follows the page's curl, so it works on pages without text lines (plates, tables, maps).
    /// Each input picture is straightened along its thread (up to two: top and bottom margin), the
    /// thread is painted out, and the result is written as PNG into the output folder (-o). A
    /// picture without a thread is reported and copied unchanged. A printed rule across the whole
    /// page is taken for a thread; what the thread covered is filled in from above and below it.
    #[arg(long)]
    thread_dewarp: bool,

    /// Separate coloured ink from the black print (a stamp or signature over a name, a reader's
    /// coloured underlining): for each input picture write NAME.print.png (coloured ink painted
    /// with the paper tone, black print under it kept) and NAME.ink.png (only the coloured ink) into
    /// the output folder (-o), and list where the ink is. Colour only: a black stamp, pencil, or
    /// dark-blue ink close to black stays in the print.
    #[arg(long)]
    split_inks: bool,

    /// Remove show-through using both sides of the leaf: the inputs are taken in pairs (recto,
    /// verso, recto, verso, ...); the mirrored other side tells where the shadow is, so it is taken
    /// out without lifting a threshold over the page's own faint print. Both pages of each pair are
    /// written as PNG into the output folder (-o). Both sides must be scanned the same way up at
    /// the same resolution; one shift per leaf, no rotation.
    #[arg(long)]
    verso_clean: bool,

    /// Repair one copy of a page from another: with two input pictures of the same printed page
    /// (copy A, copy B, same scale), write to FILE copy A with the dark marks that B does not have
    /// (stains, stamps, notes) replaced by B's pixels. Places where A lacks ink that B has are
    /// listed for a person and left as they are (a missing piece of text cannot be told from a mark
    /// in B).
    #[arg(long, value_name = "FILE")]
    fuse_copies: Option<PathBuf>,

    /// Compare two pictures of a page (two copies, two editions set from the same type): write to
    /// FILE.png copy A lightened, with ink only A has in red and ink only B has in blue, and list
    /// the regions that differ. Exit code 0 also when differences are found. Re-set text shows as
    /// one large region, not as a text difference (for text use --compare-text).
    #[arg(long, value_name = "FILE.png")]
    collate: Option<PathBuf>,

    /// Largest offset between the two pictures of --fuse-copies, --collate and --verso-clean, in pixels.
    #[arg(long, value_name = "PX", default_value_t = 120)]
    pair_max_shift: u32,

    /// Convert text files (the inputs) from Romanian Cyrillic or the transition alphabet to
    /// today's Latin spelling and print the result (a reading transliteration: `Букурещи` becomes
    /// `București`). Text only: recognising Cyrillic print needs an engine with such a model
    /// (LegatorOCR's own has none).
    #[arg(long)]
    translit_ro_cyrillic: bool,

    /// With --project IN.lgr: learn the content-box correction from the sheets corrected by hand
    /// and write a NEW project OUT.lgr in which the uncorrected sheets of the same parity (left /
    /// right pages) carry the median correction, when at least two corrected sheets agree to
    /// within 3 mm. Every proposal is listed; IN.lgr is not changed.
    #[arg(long, value_name = "OUT.lgr")]
    propagate_examples: Option<PathBuf>,

    /// With --passages-jsonl: also write the picture of every passage (cut from the output page,
    /// 6 px margin) as DIR/<passage_id>.png and add `crop_file` and `crop_sha256` to its line, so a
    /// quotation can be shown and checked against the very piece of the scan it came from.
    #[arg(long, value_name = "DIR")]
    passages_crops: Option<PathBuf>,

    /// With --ocr: check the page order from the printed page numbers (and catchwords, when the
    /// book prints them) and write the findings to FILE: printed pages missing, doubled or out of
    /// order, and between which pages. Unnumbered pages are only bridged; a clean report is
    /// evidence of order, not proof that nothing is missing before the first or after the last number.
    #[arg(long, value_name = "FILE")]
    collation_report: Option<PathBuf>,

    /// With --ocr: write to FILE proposed corrections from the book's own repetition: a word read
    /// unsurely that differs by one letter (or rn/m, cl/d) from a form this run read confidently
    /// at least three times. The format is that of --find-replace, with the evidence in comments;
    /// they are guesses for a person to prune, and the text of this run is not changed.
    #[arg(long, value_name = "FILE")]
    vote_occurrences: Option<PathBuf>,

    /// With --pdf: add two viewer layers, hidden until turned on in the viewer's layer panel:
    /// "Original scan" (the picture as it came in, fitted into the page, at up to 150 dpi; not
    /// aligned with the cleaned page) and, with --ocr, "OCR doubts" (outlines around words read
    /// with confidence under 60). Not written for PDF/A-1, which forbids layers.
    #[arg(long)]
    pdf_layers: bool,

    /// Combine the input photos of ONE page (several shots, the first is the reference) into a
    /// single cleaner image written to FILE (.png/.jpg): frames are aligned by translation and
    /// merged by a per-pixel median. Frames that do not match are left out and listed. Then
    /// process FILE as usual.
    #[arg(long, value_name = "FILE")]
    fuse_frames: Option<PathBuf>,

    /// Largest shift between frames, in pixels (--fuse-frames).
    #[arg(long, value_name = "PX", default_value_t = 40)]
    fuse_max_shift: u32,

    /// Look at each input picture for things a person should check: QR code contents, regions
    /// copied inside the picture (copy-move), and for JPEGs regions with a different
    /// re-compression error level (ELA). Hints only, with known false alarms; not proof of
    /// forgery or of authenticity.
    #[arg(long)]
    verify_document: bool,

    /// Look at each input picture (as it is, no cleaning) and write a JSON list of regions a
    /// person may want to check again: JPEG block-pattern offset, second JPEG save, noise level
    /// that differs from the page, a word out of line with its text line (needs --ocr), and
    /// identical patches at two places. Neutral indicators with explanations and common innocent
    /// causes; HIGH false-alarm risk; never a verdict and never the sole basis of a decision
    /// about a person or a diploma. Which signals run: see --integrity-signals.
    #[arg(long, value_name = "FILE.json")]
    integrity_hints: Option<PathBuf>,

    /// Signals for --integrity-hints: comma-separated from jpeg_grid, jpeg_double, noise,
    /// line_size, copy_move, or `all` / `default`. Signals whose false-alarm rate on unedited
    /// test pages was above 10 % are not in `default` (see README).
    #[arg(long, value_name = "LIST", default_value = "default")]
    integrity_signals: String,

    /// Also write the pages as a DjVu document (bundled multi-page): black & white pages as
    /// lossless JB2, grey / colour pages as a JB2 foreground mask over an IW44 background, with
    /// the OCR text as a hidden text layer (--ocr). Uses the MIT-licensed djvu-rs encoders.
    #[arg(long, value_name = "FILE")]
    djvu: Option<PathBuf>,

    /// Add a page preview (TH44, 128 px) to each page of the --djvu file, for the page strip of
    /// DjVu viewers. Makes the file larger (about 6 KB per page; +12 % on 12 black & white pages).
    #[arg(long, requires = "djvu")]
    djvu_thumbnails: bool,

    /// With --ocr: write a tab-separated list of words that are not in the language's word list
    /// and were read with confidence below --doubtful-conf, for a person to check first.
    /// Text is not changed. Needs a built-in word list (ron, eng, fra, ita, spa, por, deu, hun).
    #[arg(long, value_name = "FILE.tsv")]
    doubtful_words: Option<PathBuf>,

    /// With --ocr: write one HTML page for correcting the text by hand: each page picture next to
    /// an editable box with the recognised text, unsure words listed, and a button that saves the
    /// corrected text (pages separated by a form feed). Self-contained, works offline. Corrections
    /// are not checked; a person must read every page against its picture.
    #[arg(long, value_name = "FILE.html")]
    proof_sheet: Option<PathBuf>,

    /// With --ocr: write FILE.html, one offline page with a card for each word the engine was
    /// unsure of (picture of the word + its reading): Enter confirms or saves what you typed,
    /// arrows move, Ctrl+R reads the word aloud with the browser's voice. "Export" saves a JSON
    /// that tools/ocr-train/import_verify.py turns into labelled training lines.
    #[arg(long, value_name = "FILE.html")]
    verify_pack: Option<PathBuf>,

    /// With --verify-pack: words under this confidence (0-100) get a card.
    #[arg(long, default_value_t = 70.0)]
    verify_conf: f32,

    /// With --verify-pack: at most this many cards per page (least confident first).
    #[arg(long, default_value_t = 80)]
    verify_per_page: usize,

    /// With --ocr: replace the recognised text by the hand-corrected text of --proof-sheet
    /// (FILE: one text per output page, pages separated by a form feed). The corrected words are
    /// matched to the recognised ones in reading order, so the PDF text layer, --txt and --hocr
    /// carry the corrections and keep a box for every word; a split or an added word gets a share
    /// of a neighbour's box. A page whose corrected text is empty is left as recognised, pages
    /// past the end of FILE are untouched. Not checked against the picture: the file is trusted.
    #[arg(long, value_name = "FILE.txt", requires = "ocr")]
    apply_text: Option<PathBuf>,

    /// Confidence limit for --doubtful-words (0-100).
    #[arg(long, value_name = "CONF", default_value_t = 85.0)]
    doubtful_conf: f32,

    /// Process only part of the input list so several machines (or runs) can share a big batch:
    /// `I/N` takes the I-th of N consecutive slices (I from 1), e.g. `--shard 2/4`. Give each
    /// shard its own --pdf / output folder, then join the results with --merge-pdf. Pages keep
    /// the order of the full list; the slices differ in size by at most one page.
    #[arg(long, value_name = "I/N")]
    shard: Option<String>,

    /// Read the machine-readable zone (ICAO 9303 passport / ID card lines) from the OCR text and
    /// check every check digit; prints the fields, or which check failed. Needs --ocr. Reads the
    /// printed zone only; does not prove the document is genuine.
    #[arg(long)]
    mrz: bool,

    /// With --mrz: do not turn letters that look like digits (O for 0, I for 1, S for 5, B for 8,
    /// Z for 2) into digits, or the reverse in letter fields; they are only reported as warnings.
    /// Without this option every repair is applied and listed.
    #[arg(long, requires = "mrz")]
    mrz_no_repair: bool,

    /// Decode every input in a separate worker process with a memory limit, a CPU-time limit
    /// (Unix) and a timeout, so a hostile or corrupt file can crash only the worker, not the
    /// run. Process isolation, not a security sandbox (no seccomp or namespaces).
    #[arg(long)]
    isolate_decoders: bool,

    /// Memory limit per decoder worker, in MB (--isolate-decoders; Unix only).
    #[arg(long, value_name = "MB", default_value_t = 4096)]
    decoder_memory: u64,

    /// Wall-clock limit per decoder worker, in seconds (--isolate-decoders).
    #[arg(long, value_name = "SECONDS", default_value_t = 120)]
    decoder_timeout: u64,

    /// Run every loaded page through a WebAssembly image filter (exports `memory`,
    /// `lgr_alloc(len)->ptr`, `lgr_filter(ptr,w,h)->status` on packed RGB8; no imports, fuel-limited).
    #[arg(long, value_name = "FILE.wasm")]
    plugin: Option<PathBuf>,

    /// Internal: decode INPUT to a BMP at OUTPUT (used by --isolate-decoders).
    #[arg(long, num_args = 2, value_names = ["INPUT", "OUTPUT"], hide = true)]
    decode_worker: Vec<PathBuf>,

    /// Make the PDF a reversible project: embed the original input files (byte for byte, not
    /// recompressed) and project.lgr (settings, per-sheet adjustments, zones, guide lines, the
    /// resolution used) as PDF attachments (`/EmbeddedFiles`, `/AFRelationship /Source`). Opt-in:
    /// the PDF grows by the size of the originals (the size is printed). With --pdfa it needs
    /// --pdfa-part 3. Not with --split-on-blank / --split-on-barcode. Needs --pdf. Get them back
    /// with --extract-project.
    #[arg(long)]
    embed_project: bool,

    /// Write the files embedded by --embed-project (the originals and project.lgr) into a new or
    /// empty folder, never overwriting; then exit. Re-run with `--project DIR/project.lgr`.
    #[arg(long, num_args = 2, value_names = ["PDF", "DIR"])]
    extract_project: Vec<PathBuf>,

    /// Reprocessable archive package: a NEW folder with the original inputs, project.lgr (settings
    /// and per-page adjustments, relative paths), derived/ (outputs and ocr.json with every word,
    /// box and confidence), RUN.txt (how to run again) and SHA256SUMS.txt. Needs --ocr. Re-run it
    /// later with a better engine and compare. Never overwrites.
    #[arg(long, value_name = "DIR")]
    archive_package: Option<PathBuf>,

    /// Tagged PDF: each OCR line becomes a paragraph element of a structure tree, the scan image
    /// is an artifact, and /Lang is set to CODE (BCP 47, e.g. ro, en-GB; omit for none). A base
    /// for PDF/UA and screen readers, not a conformance claim: no headings, lists, tables or
    /// alt text. Works with --ocr; without OCR there is nothing to tag.
    #[arg(long, value_name = "CODE", num_args = 0..=1, default_missing_value = "")]
    tagged: Option<String>,

    /// Structured tagged PDF (toward PDF/UA, not a conformance claim): like --tagged, but one
    /// element per OCR paragraph instead of per line, the page heading found by the
    /// --bookmarks-headings detector as /H1../H3, one marked-content id per element in reading
    /// order, /Lang taken from --lang (ron -> ro), a document /Title (the output file name) and
    /// DisplayDocTitle. No figures, lists or tables. Needs --ocr and --pdf.
    #[arg(long)]
    tagged_pdf: bool,

    /// Sign FILE with your PKCS#12 certificate (--sign-p12): CAdES detached, SHA-256, added as an
    /// incremental update (the earlier bytes stay unchanged). Output: --pdf NAME or FILE.signed.pdf.
    /// Needs openssl. A file with object streams is first rewritten as a classic file. The legal level (simple,
    /// advanced, qualified) is that of your certificate.
    #[arg(long, value_name = "FILE", requires = "sign_p12")]
    sign_pdf: Option<PathBuf>,

    /// With --sign-pdf: make the signature follow the PAdES baseline rules, i.e. without the CMS
    /// signing-time attribute that `openssl cms` always adds (the time stays in /M). Signed
    /// attributes: content type, message digest, signing certificate v2 (SHA-256). RSA and EC keys
    /// only. `--pades-level` then shows no signing-time error. Without it --sign-pdf is unchanged.
    #[arg(long, requires = "sign_pdf")]
    sign_pades: bool,

    /// PKCS#12 (.p12/.pfx) file for --sign-pdf.
    #[arg(long, value_name = "P12")]
    sign_p12: Option<PathBuf>,

    /// Environment variable holding the PKCS#12 password (never on the command line).
    #[arg(long, value_name = "VAR", default_value = "LEGATOROCR_P12_PASS")]
    sign_pass_env: String,

    /// Signer name and reason written into the signature (--sign-pdf).
    #[arg(long, value_name = "TEXT")]
    sign_name: Option<String>,
    #[arg(long, value_name = "TEXT")]
    sign_reason: Option<String>,

    /// Show the signature as a box on a page: PAGE,X,Y,WIDTH,HEIGHT in millimetres from the
    /// top-left corner (--sign-pdf). Without it the signature is invisible.
    #[arg(long, value_name = "PAGE,X,Y,W,H")]
    sign_visible: Option<String>,

    /// Password-protect every PDF written (AES-256). The passwords come from the environment, never
    /// the command line: LEGATOROCR_PDF_USER_PASSWORD opens the file (empty: opens freely, only the
    /// restrictions apply), LEGATOROCR_PDF_OWNER_PASSWORD lifts the restrictions. With input PDFs
    /// and no other option this just protects them.
    #[arg(long)]
    encrypt_pdf: bool,

    /// Write PDFs with compressed object streams and a cross-reference stream (PDF 1.5): the
    /// structure objects shrink to a fraction, mostly visible in files with many pages. Not for
    /// PDF/A-1 (which forbids them) and not with --linearize.
    #[arg(long)]
    object_streams: bool,

    /// Write PDFs in Fast Web View order: the first page and what it needs come first, followed by
    /// hint tables, so a viewer can show page 1 while the rest still downloads. Not with
    /// --object-streams; --sign-pdf on the result breaks the layout (sign first). Works with
    /// --encrypt-pdf.
    #[arg(long)]
    linearize: bool,

    /// Also try lossless JBIG2 (arithmetic-coded generic region) for black & white pages and
    /// masks and keep it where it is smaller than CCITT G4 or Flate; usually 20-40 % on text.
    /// Slower to write (about a second per 600 dpi A4 page); PDF 1.4 viewers read it.
    #[arg(long)]
    jbig2: bool,

    /// What the user password may do in an --encrypt-pdf file: a list of print, highres, modify, copy,
    /// annotate, forms, accessibility, assemble, or all / none (default: print,highres,accessibility).
    #[arg(long, value_name = "LIST", default_value = "")]
    pdf_permissions: String,

    /// Put an RFC 3161 time stamp from --tsa-url inside the signature (--sign-pdf): PAdES-B-T.
    /// The authority sees only the hash of the signature.
    #[arg(long, requires = "tsa_url")]
    sign_timestamp: bool,

    /// Add validation material to the signed PDF FILE as an incremental update (PAdES-B-LT):
    /// the certificates (--dss-cert) and revocation values (--dss-ocsp / --dss-crl) go into the
    /// document security store. Output: --pdf, else FILE with `.lt.pdf`. Refused without at least
    /// one certificate and one OCSP response or CRL; the values are not fetched, nor checked.
    #[arg(long, value_name = "FILE")]
    pades_lt: Option<PathBuf>,

    /// DER certificate to put in the store (--pades-lt); repeat for the chain.
    #[arg(long, value_name = "FILE", requires = "pades_lt")]
    dss_cert: Vec<PathBuf>,

    /// DER OCSP response to put in the store (--pades-lt); repeat as needed.
    #[arg(long, value_name = "FILE", requires = "pades_lt")]
    dss_ocsp: Vec<PathBuf>,

    /// DER CRL to put in the store (--pades-lt); repeat as needed.
    #[arg(long, value_name = "FILE", requires = "pades_lt")]
    dss_crl: Vec<PathBuf>,

    /// Add a document time stamp from --tsa-url (PAdES-B-LTA) over FILE, which must already hold
    /// a validation store (--pades-lt). Output: --pdf, else FILE with `.lta.pdf`. Call it again
    /// later to renew.
    #[arg(long, value_name = "FILE", requires = "tsa_url")]
    pades_lta: Option<PathBuf>,

    /// Report the PAdES level (B-B, B-T, B-LT, B-LTA) of each signature in FILE and what breaks
    /// the baseline rules (signing-time attribute, MD5, /Cert entry, bad document time stamps).
    /// Chain and revocation values are not validated. Exit 1 on any error.
    #[arg(long, value_name = "FILE")]
    pades_level: Option<PathBuf>,

    /// Check every signature in FILE (data matches the signature; with --sign-ca also the
    /// certificate chain). Exit 1 when one fails or the file has no signature.
    #[arg(long, value_name = "FILE")]
    verify_pdf_signatures: Option<PathBuf>,

    /// PDF/A preflight of FILE, then exit: the built-in checks (XMP identification, output
    /// intent, no encryption / JavaScript / LZW, embedded fonts, file identifier) and, when a
    /// `verapdf` command is found, veraPDF's verdict too (flavour from the file's own XMP). A
    /// subset of the standard, not a validation: veraPDF decides. Exit 1 when anything fails.
    #[arg(long, value_name = "FILE")]
    pdfa_check: Option<PathBuf>,

    /// veraPDF command for --pdfa-check (default: `verapdf` on the PATH).
    #[arg(long, value_name = "CMD", default_value = "verapdf")]
    verapdf: String,

    /// CA / signer certificate (PEM) for --verify-pdf-signatures.
    #[arg(long, value_name = "PEM")]
    sign_ca: Option<PathBuf>,

    /// Run as a Model Context Protocol server on stdin/stdout (JSON-RPC, one message per line)
    /// so an AI assistant can call a few narrow tools: scan_to_pdf, pdf_toolbox, efactura,
    /// measure_edge, search. Each tool starts this program with a fixed argument list.
    #[arg(long)]
    mcp: bool,

    /// Sharpness: measure the spatial frequency response (MTF50, MTF10) on a slanted black /
    /// white edge in this image (ISO 12233 style, near-vertical edge, a few degrees of tilt).
    /// Use --edge-roi to select the edge; --dpi converts to line pairs per mm.
    #[arg(long, value_name = "IMAGE")]
    measure_edge: Option<PathBuf>,

    /// Place measurements in the star levels (1 to 4) of one FADGI table (2016 edition, unbound
    /// documents, general collections) and list the limiting rows. LIST is name=value pairs:
    /// ppi, uniformity (%), deltae, efficiency (%), sfr-half, mtf50-pct, scale-error (%),
    /// sharpening, noise. With --measure-edge the resolution (from --dpi), MTF50 as a percentage
    /// of half the sampling frequency and the SFR at half the sampling frequency are taken from
    /// the edge; values in LIST win. Measures nothing else; no overall level is given.
    #[arg(long, value_name = "LIST", num_args = 0..=1, default_missing_value = "")]
    fadgi_levels: Option<String>,

    /// Box around the edge for --measure-edge: x,y,width,height in pixels (default: whole image).
    #[arg(long, value_name = "X,Y,W,H")]
    edge_roi: Option<String>,

    /// Backup helper: copy this folder to every --backup-to folder, read each copy back and
    /// compare SHA-256 (exit 1 on a mismatch); writes SHA256SUMS.txt in each destination.
    #[arg(long, value_name = "DIR")]
    backup_from: Option<PathBuf>,

    /// Destination folder for --backup-from (repeat for several).
    #[arg(long, value_name = "DIR")]
    backup_to: Vec<PathBuf>,

    /// Mark the backup copies read-only.
    #[arg(long)]
    backup_read_only: bool,

    /// PDF toolbox: join all input PDFs into one file (name from --pdf, else merged.pdf in -o).
    #[arg(long)]
    merge_pdf: bool,

    /// PDF toolbox: keep only these pages of each input PDF, e.g. 1-3,7 or 5- (order kept).
    #[arg(long, value_name = "RANGES")]
    extract_pages: Option<String>,

    /// PDF toolbox: cut the result into files of N pages (name_001.pdf, name_002.pdf, ...).
    #[arg(long, value_name = "N")]
    split_pdf_every: Option<usize>,

    /// PDF toolbox: diagonal grey text across every page.
    #[arg(long, value_name = "TEXT")]
    watermark: Option<String>,

    /// PDF toolbox: text at the top centre of every page; {n}, {total}, {date}, {file} are replaced.
    #[arg(long, value_name = "TEXT")]
    header: Option<String>,

    /// PDF toolbox: text at the bottom left of every page; same fields as --header.
    #[arg(long, value_name = "TEXT")]
    footer: Option<String>,

    /// PDF toolbox: remove the document information (also the producer), annotations (links,
    /// actions), page actions, per-page metadata, thumbnails and transitions from the result.
    #[arg(long)]
    sanitize: bool,

    /// PDF toolbox: turn pages clockwise, DEG (a multiple of 90) or DEG:RANGES of the output
    /// pages, e.g. 90 or 180:2,4-6.
    #[arg(long, value_name = "DEG[:RANGES]", allow_negative_numbers = true)]
    rotate_pdf: Option<String>,

    /// PDF toolbox: cut LEFT,BOTTOM,RIGHT,TOP millimetres off every page, as displayed. The
    /// page box shrinks; the content outside it stays in the file.
    #[arg(long, value_name = "L,B,R,T")]
    crop_pdf: Option<String>,

    /// PDF toolbox: impose as a booklet: two pages per landscape sheet side in folding order,
    /// blank pages added to a multiple of 4. Print double-sided, flip on the short edge, fold.
    #[arg(long)]
    booklet: bool,

    /// PDF toolbox: Bates number at the bottom right, PREFIX[:START[:DIGITS]], e.g. ACME-:1:6
    /// gives ACME-000001, ACME-000002, … and continues across the files of one run.
    #[arg(long, value_name = "SPEC")]
    bates: Option<String>,

    /// PDF toolbox: number the pages at the bottom; FORMAT uses {n} and {total} (default {n}).
    #[arg(long, value_name = "FORMAT", num_args = 0..=1, default_missing_value = "{n}")]
    number_pages: Option<String>,

    /// Memory budget in MB: process fewer pages at once so the working set stays near it
    /// (estimate from the largest page; at least one page always runs). 0 = no limit.
    #[arg(long, default_value_t = 0)]
    max_memory: u64,

    /// PDF/A part to declare with --pdfa: 1 (PDF 1.4), 2 (default) or 3. Level is always B.
    #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u8).range(1..=3))]
    pdfa_part: u8,

    /// PDF/A conformance level to declare with --pdfa: B (default), U (also: every piece of text
    /// maps to Unicode; parts 2 and 3) or A (also: tagged structure with paragraphs, headings and
    /// the language; every part). A needs --ocr (the structure is the recognised text) and turns
    /// on --tagged-pdf. Preflight with --pdfa-check; **not validated with veraPDF here**.
    #[arg(long, default_value = "B", value_parser = ["A", "B", "U", "a", "b", "u"], value_name = "LEVEL")]
    pdfa_level: String,

    /// OCRmyPDF compatibility: same as `--ocr-mode force`.
    #[arg(long, hide = true)]
    force_ocr: bool,

    /// OCRmyPDF compatibility: same as `--ocr-mode redo`.
    #[arg(long, hide = true)]
    redo_ocr: bool,

    /// OCRmyPDF compatibility: skew correction is on by default; accepted and ignored.
    #[arg(long, hide = true)]
    deskew: bool,

    /// OCRmyPDF compatibility: same as `--auto-rotate`.
    #[arg(long, hide = true)]
    rotate_pages: bool,

    /// OCRmyPDF compatibility: `pdfa` (or `pdfa-1`, `pdfa-2`, `pdfa-3`) = `--pdfa [--pdfa-part N]`, `pdf` = plain PDF.
    #[arg(long, hide = true, value_parser = ["pdf", "pdfa", "pdfa-1", "pdfa-2", "pdfa-3"], value_name = "TYPE")]
    output_type: Option<String>,

    /// Number of worker threads (default: all cores). Same as OCRmyPDF's --jobs.
    #[arg(short = 'j', long, value_name = "N")]
    jobs: Option<usize>,

    /// Label the first N pages i, ii, iii … in PDF viewers; numbering restarts at 1 after them.
    #[arg(long, value_name = "N", default_value_t = 0)]
    front_matter: u32,

    /// Write a printable Code 128 separator sheet (PNG, 300 dpi A4) for this text and exit.
    #[arg(long, value_name = "TEXT")]
    make_separator: Option<String>,

    /// Choose the JPEG quality so the PDF stays within this many megabytes (estimated
    /// from a sample of pages). Needs --pdf.
    #[arg(long)]
    target_size: Option<f32>,

    /// Run OCR and embed an invisible, searchable text layer in the PDF.
    #[arg(long)]
    ocr: bool,

    /// Tesseract language(s), e.g. `ron+eng`.
    #[arg(short = 'l', long, alias = "language", default_value = "eng")]
    lang: String,

    /// Tesseract page-segmentation mode.
    #[arg(long, default_value_t = 3)]
    psm: u32,

    /// Drop OCR words below this confidence (0–100).
    #[arg(long, default_value_t = 0.0)]
    min_conf: f32,

    /// OCR engine: `auto` (Tesseract when installed with the languages, else the built-in
    /// native engine), `native` (built-in, nothing to install) or `tesseract`.
    #[arg(long, default_value = "auto")]
    engine: legatorocr_engine::ocr::Engine,

    /// Path to the tesseract executable.
    #[arg(long, default_value = "tesseract")]
    tesseract: PathBuf,

    /// tessdata directory (sets TESSDATA_PREFIX).
    #[arg(long)]
    tessdata: Option<PathBuf>,

    /// Scan resolution of the inputs. Default: read from each PNG/JPEG header
    /// when it is 150–1200 dpi, otherwise 300.
    #[arg(long, alias = "image-dpi")]
    dpi: Option<u32>,

    #[arg(long, value_enum, default_value = "color")]
    mode: Mode,

    #[arg(long, value_enum, default_value = "auto")]
    split: Split,

    /// Write recognised Romanian text in today's spelling: `î` inside a word becomes `â`
    /// (`pînză` -> `pânză`), `sînt` -> `sunt`. For scans of books printed 1953-1993. Needs --ocr.
    /// Changes the text layer, the hOCR and the text outputs; search the original spelling with
    /// --search-old-orthography instead when you want to keep it.
    #[arg(long)]
    ocr_modern_spelling: bool,

    /// A word list for the recognition (one word per line): names, terms and abbreviations of
    /// this book that the language model does not know. Tesseract only; the native engine
    /// ignores it. Needs --ocr.
    #[arg(long, value_name = "FILE")]
    user_words: Option<PathBuf>,

    /// A pattern file for the recognition (Tesseract `--user-patterns`): shapes of codes and
    /// numbers, e.g. `\d\d\d-\d\d`. Tesseract only. Needs --ocr.
    #[arg(long, value_name = "FILE")]
    user_patterns: Option<PathBuf>,

    /// Disable skew correction.
    #[arg(long)]
    no_deskew: bool,

    /// Fixed skew correction in degrees (clockwise positive); overrides detection.
    #[arg(long, allow_negative_numbers = true)]
    skew: Option<f32>,

    /// Turn the whole loaded sheet by this many degrees (clockwise positive, at most 45) before it
    /// is cut in two, so that a spread scanned crooked gets a vertical gutter. Unlike --skew,
    /// which levels each page after the cut.
    #[arg(long, allow_negative_numbers = true, default_value_t = 0.0)]
    sheet_turn: f32,

    /// Find the --sheet-turn of every sheet by itself (up to ±20°, from the text lines of the
    /// whole sheet) when the sheet has no turn of its own: for a batch of spreads scanned crooked.
    /// A sheet with too little text to judge is left as it is.
    #[arg(long)]
    auto_sheet_turn: bool,

    /// Maximum skew searched, in degrees.
    #[arg(long, default_value_t = 7.0)]
    max_skew: f32,

    /// Use Tesseract's orientation detection (needs the `osd` language data) to turn
    /// pages upright, including 90° vs 270° and upside-down pages.
    #[arg(long)]
    auto_rotate: bool,

    /// Disable automatic detection of sideways pages.
    #[arg(long)]
    no_auto_orient: bool,

    /// Rotate inputs by 0/90/180/270 degrees clockwise before anything else.
    #[arg(long, default_value_t = 0)]
    rotate: u16,

    /// Margin around the content in mm (all sides).
    #[arg(long, default_value_t = 5.0)]
    margin: f32,

    /// Fixed page size: a2-a6, b3-b6, letter, legal, tabloid, or WxH in mm (e.g. 148x210).
    #[arg(long)]
    page_size: Option<String>,

    /// With --page-size: scale the content to fill the page width (8 px of paper left each side).
    #[arg(long)]
    fit_width: bool,

    /// With --page-size: scale the content to fill the page height (8 px of paper left each side).
    #[arg(long)]
    fit_height: bool,

    /// Sauvola sensitivity for black & white output.
    #[arg(long, default_value_t = 0.3)]
    sauvola_k: f32,

    /// Binarisation method: sauvola, wolf, niblack, nick, bradley, bernsen, phansalkar, edgeplus, otsu, auto (per page).
    #[arg(long, default_value = "sauvola")]
    threshold: String,

    /// Invert negative scans (light text on a dark page).
    #[arg(long)]
    invert: bool,

    /// Stretch contrast so paper turns white and ink black.
    #[arg(long)]
    auto_levels: bool,

    /// Unsharp-mask amount, 0–2 (0 = off).
    #[arg(long, default_value_t = 0.0)]
    sharpen: f32,

    /// Make the paper pure white in colour / gray / hybrid output: the lighting is evened out and
    /// every tone close to the paper's goes to 255 (smaller files, clean print). Strokes and
    /// pictures keep their tones. Implies the effect of --normalize.
    #[arg(long)]
    remove_background: bool,

    /// Edge-preserving noise smoothing, 0–1 (0 = off): grain and scanner noise in flat areas are
    /// smoothed, strokes and edges are left alone. Colour / gray / hybrid output.
    #[arg(long, default_value_t = 0.0)]
    denoise: f32,

    /// Deconvolution against a mild blur, 0–1 (0 = off), for soft or slightly out-of-focus
    /// scans. Runs before --sharpen. Amplifies noise: combine with --denoise.
    #[arg(long, default_value_t = 0.0)]
    deblur: f32,

    /// Erase punch / binder holes near the page edge.
    #[arg(long)]
    punch_holes: bool,

    /// Erase fingers holding the page at the border.
    #[arg(long)]
    fingers: bool,

    /// Erase ruled lines (black & white / mixed / hybrid output).
    #[arg(long)]
    remove_lines: bool,

    /// Paint a rectangle with the paper colour on every page: X,Y,WIDTH,HEIGHT in mm from the
    /// top-left (repeatable). For stamps, notes, scanner marks.
    #[arg(long, value_name = "X,Y,W,H")]
    erase: Vec<String>,

    /// Working rectangle X,Y,WIDTH,HEIGHT in mm from the top-left of the loaded scan: everything
    /// outside it is painted with the paper colour before anything is measured (borders, a neighbouring
    /// page, a table edge).
    #[arg(long, value_name = "X,Y,W,H")]
    work_area: Option<String>,

    /// Cut a two-page sheet at this fraction (0-1) of its width instead of the automatic gutter or the
    /// middle (needs splitting on; not used for sheets turned a quarter).
    #[arg(long, value_name = "FRACTION")]
    cut_at: Option<f32>,

    /// With --cut-at: lean the cut line by this many degrees clockwise from vertical (-20 to 20);
    /// each page keeps its side of the slanted line.
    #[arg(
        long,
        value_name = "DEGREES",
        default_value_t = 0.0,
        allow_negative_numbers = true
    )]
    cut_angle: f32,

    /// Keystone (trapezoid) correction of every sheet, vertical: percent of the width (-30 to 30);
    /// positive stretches a top edge that is narrower than the bottom one.
    #[arg(
        long,
        value_name = "PERCENT",
        default_value_t = 0.0,
        allow_negative_numbers = true
    )]
    keystone_v: f32,

    /// Keystone correction, horizontal: percent of the height (-30 to 30); positive stretches a
    /// left edge that is shorter than the right one.
    #[arg(
        long,
        value_name = "PERCENT",
        default_value_t = 0.0,
        allow_negative_numbers = true
    )]
    keystone_h: f32,

    /// Photographs from a phone have no usable resolution: assume each shot is framed on a page
    /// of this size (`A4`, `A5`, `B5`, `Letter`, … or `WIDTHxHEIGHT` in mm) and derive the dpi
    /// from it. Only used for images without a resolution in their header and without --dpi.
    /// An estimate: it is off by the margin left around the page.
    #[arg(long, value_name = "PAPER")]
    phone_paper: Option<String>,

    /// Collect everything written (PDFs, text, …) plus SHA256SUMS.txt and a MANIFEST.txt into a
    /// new folder, or into one zip (`.zip`) or ISO image (`.iso`, ISO 9660 with Joliet long names;
    /// the file name is the volume label), ready to hand over. Refuses to overwrite. Needs --pdf.
    /// (A zip is limited to 3 GiB of content, an ISO file to 4 GiB each.)
    #[arg(long, value_name = "FOLDER|FILE.zip|FILE.iso")]
    package: Option<PathBuf>,

    /// Encrypt a `.zip` --package with AES-256 (WinZip format, opens in 7-Zip and others). The
    /// password is read from the first line of this file, or from the environment variable
    /// LEGATOROCR_PACKAGE_PASSWORD when the file is `-`; never from the command line, where
    /// other users could see it. File names stay visible; only the contents are encrypted.
    #[arg(long, value_name = "FILE", requires = "package")]
    package_password_file: Option<PathBuf>,

    /// Rights statement written into the PDF (copyright holder, licence, contract reference):
    /// XMP `dc:rights` with --pdfa, otherwise the `/Rights` info key plus a visible note icon on
    /// page 2. Needs --pdf.
    #[arg(long, value_name = "TEXT")]
    rights_notice: Option<String>,

    /// Write a `SHA256SUMS.txt` next to the PDF listing every file written (same format as
    /// `sha256sum`), so recipients can verify the files. Needs --pdf.
    #[arg(long)]
    checksums: bool,

    /// Append one JSON Lines record per file written (time, tool version, inputs, SHA-256, size,
    /// retention date, legal hold) to this log. The log is append-only evidence; it deletes nothing.
    #[arg(long, value_name = "FILE")]
    audit_log: Option<PathBuf>,

    /// Retention date (YYYY-MM-DD) recorded in the audit log. Needs --audit-log.
    #[arg(long, value_name = "DATE")]
    retain_until: Option<String>,

    /// Mark the audit-log records as under legal hold (do not destroy). Needs --audit-log.
    #[arg(long)]
    legal_hold: bool,

    /// Check the files listed in a SHA256SUMS file (paths relative to it) and exit: status 0 when
    /// all match, 1 otherwise.
    #[arg(long, value_name = "SHA256SUMS")]
    verify_sums: Option<PathBuf>,

    /// Also write the recognised text next to each PDF as `<pdf name>.txt` (for full-text
    /// indexers such as DocFetcher or Agent Ransack). Needs --pdf and --ocr.
    #[arg(long)]
    txt_each: bool,

    /// Always keep this rectangle as a colour picture (mixed / hybrid output): X,Y,WIDTH,HEIGHT in
    /// mm from the top-left of the deskewed page, like --erase (repeatable). For photos the
    /// automatic detector misses.
    #[arg(long, value_name = "X,Y,W,H")]
    picture_zone: Vec<String>,

    /// Overrule the automatic picture detector inside this rectangle (mixed / hybrid output):
    /// X,Y,WIDTH,HEIGHT in mm like --picture-zone (repeatable). What the detector found there is
    /// cut out of its zones and goes back to the black-and-white layer; a rectangle given with
    /// --picture-zone is not affected.
    #[arg(long, value_name = "X,Y,W,H")]
    no_picture_zone: Vec<String>,

    /// Do not look for pictures automatically (mixed / hybrid output): only the rectangles
    /// given with --picture-zone are kept as colour.
    #[arg(long)]
    no_auto_pictures: bool,

    /// Straighten a bent text line you point out: "X,Y X,Y …" with X and Y as fractions 0–1 of
    /// the deskewed page's width and height (at least two points; repeat for several lines).
    /// Replaces the automatic --dewarp estimate.
    #[arg(long, value_name = "X,Y X,Y …")]
    dewarp_guide: Vec<String>,

    /// Password for encrypted PDF input (user or owner password; also read from the environment
    /// variable LEGATOROCR_PDF_PASSWORD, which keeps it out of the process list). Files that open
    /// with the empty password need none.
    #[arg(long, value_name = "PASSWORD")]
    pdf_password: Option<String>,

    /// Drop one printed colour: off, red, green, blue.
    #[arg(long, default_value = "off")]
    dropout: String,

    /// Fade print showing through thin paper (also levels the lighting).
    #[arg(long)]
    show_through: bool,

    /// Straighten pages photographed at an angle (phone photos on a darker desk).
    #[arg(long)]
    perspective: bool,

    /// Paint white what the levelled page still shows of the table or bag around it (phone
    /// photos); keeps it out of the content box, the layout analysis and the OCR.
    #[arg(long)]
    trim_background: bool,

    /// Smooth halftone screens of printed photographs.
    #[arg(long)]
    descreen: bool,

    /// Despeckle strength 0.25–4 (1 = default).
    #[arg(long, default_value_t = 1.0)]
    despeckle_strength: f32,

    /// Even out uneven lighting / shadows in colour, gray and hybrid output.
    #[arg(long)]
    normalize: bool,

    /// Straighten curved text lines (page curl).
    #[arg(long)]
    dewarp: bool,

    /// Colour for the --erase rectangles instead of the paper tone: `white`, `black` or
    /// `#RRGGBB`. Black on a black & white page makes a black bar (a redaction).
    #[arg(long, value_name = "COLOR")]
    erase_color: Option<String>,

    /// Lift the fold shadow toward a book's spine: the paper tone of each column in the outer
    /// 18 % of both page edges is brought up to the tone of the page's middle (never darkened).
    /// Works on the page after the cut, before binarising, so black & white output benefits too.
    #[arg(long)]
    fold_shadow: bool,

    /// Tags and a target folder from the OCR text, by your own rules (Paperless-style matching):
    /// a rules file with `[name]` blocks, `match = any|all|regex`, `terms` / `pattern`, `tag` and
    /// `folder` (format in the guide and in `classify.rs`). Any / all ignore case and diacritics.
    /// Prints the tags; with --classify-out writes them as JSON, with --sort-originals files the
    /// input there. Needs --ocr.
    #[arg(long, value_name = "RULES")]
    classify: Option<PathBuf>,

    /// With --classify: write the matched rules, tags and folder as one JSON line to this file.
    #[arg(long, value_name = "FILE")]
    classify_out: Option<PathBuf>,

    /// With --classify: copy every input file into DIR/<folder of the first matching rule that
    /// has one>/ (`_unsorted` when none matched). A name that exists is never overwritten (`-2`,
    /// `-3`, …). Works with --watch, so a scan that arrives is processed and filed.
    #[arg(long, value_name = "DIR")]
    sort_originals: Option<PathBuf>,

    /// With --sort-originals: remove the original after the copy has been checked (same size).
    #[arg(long)]
    sort_move: bool,

    /// Marginal dewarping: straighten a bent left margin of a justified text block (the other
    /// direction of --dewarp, which straightens bent lines). Needs at least 8 text lines that
    /// agree on a smooth curve; ragged, indented or already straight text is left alone.
    #[arg(long)]
    dewarp_margin: bool,

    /// Smooth glyph edges in black & white / mixed / hybrid output: the scan is read at FACTOR (2 or
    /// 3) times its resolution by smooth interpolation of the gray values before thresholding, so
    /// letters get curved outlines instead of pixel staircases (the idea of ABBYY PreciseScan, for
    /// low-resolution scans). The output has FACTOR times the dpi: use --output-dpi to cap it.
    /// Costs FACTOR squared the time and memory per page; skipped when that would pass 1200 dpi.
    #[arg(long, value_name = "FACTOR", value_parser = clap::value_parser!(u8).range(2..=3))]
    smooth_glyphs: Option<u8>,

    /// Right-to-left book (Arabic, Hebrew, manga): when a two-page spread is cut in two, the
    /// right-hand page comes first, and the PDF asks viewers for right-to-left reading.
    #[arg(long)]
    right_to_left: bool,

    /// Size / quality trade-off in the style of OCRmyPDF: 0 = lossless pages (JPEG off), 1 =
    /// as set (default), 2 = JPEG quality at most 70 and hybrid background at most 100 dpi,
    /// 3 = JPEG quality at most 50, hybrid background at most 72 dpi and pages at most 200 dpi.
    /// Levels 2 and 3 only lower what the other options set, never raise it.
    #[arg(long, value_parser = clap::value_parser!(u8).range(0..=3))]
    optimize: Option<u8>,

    /// Downsample output to this dpi (never upsamples).
    #[arg(long)]
    output_dpi: Option<u32>,

    /// Picture detection sensitivity for mixed/hybrid (0–1).
    #[arg(long, default_value_t = 0.5)]
    picture_sensitivity: f32,

    /// Resolution of the hybrid background layer.
    #[arg(long, default_value_t = 100)]
    hybrid_dpi: u32,

    /// Where content sits on a fixed-size page: e.g. `center`, `top-left`, `bottom`.
    #[arg(long, default_value = "center")]
    align: String,

    /// Give every page the same size (the largest ordinary page of the book).
    #[arg(long)]
    uniform_size: bool,

    /// Keep tiny specks in black & white output.
    #[arg(long)]
    no_despeckle: bool,

    /// Drop pages where no content was found.
    #[arg(long)]
    skip_blank: bool,

    /// Skip unreadable/corrupt inputs instead of stopping (exit status 2 if any were skipped).
    #[arg(long)]
    keep_going: bool,
}

fn in_range(name: &str, v: f32, lo: f32, hi: f32) -> Result<()> {
    if !v.is_finite() || v < lo || v > hi {
        bail!("--{name} must be between {lo} and {hi}");
    }
    Ok(())
}

/// Output file stems: the input stem, made unique (`001_0003`) when two inputs
/// from different folders share one, so no processed page overwrites another.
fn output_stems(paths: &[PathBuf]) -> Vec<String> {
    let stems: Vec<String> = paths
        .iter()
        .map(|p| {
            p.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("page")
                .to_string()
        })
        .collect();
    stems
        .iter()
        .enumerate()
        .map(|(i, s)| {
            if stems.iter().filter(|o| o.eq_ignore_ascii_case(s)).count() > 1 {
                format!("{s}_{:04}", i + 1)
            } else {
                s.clone()
            }
        })
        .collect()
}

/// Page selection and order helpers.
mod page_order {
    use std::collections::HashSet;

    /// Fronts 0..h, backs h..n in reverse -> f0 b0 f1 b1 ...
    pub fn duplex_adf(n: usize) -> Vec<usize> {
        let h = n / 2;
        (0..h).flat_map(|i| [i, n - 1 - i]).collect()
    }

    /// `1-10,15,20-` (1-based) -> 0-based indices below `n`.
    pub fn parse_range(s: &str, n: usize) -> Result<HashSet<usize>, String> {
        let mut out = HashSet::new();
        for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let (a, b) = match part.split_once('-') {
                Some((a, b)) => (a.trim(), Some(b.trim())),
                None => (part, None),
            };
            let num = |t: &str| {
                t.parse::<usize>()
                    .map_err(|_| format!("`{part}` is not a page range"))
            };
            let lo = if a.is_empty() { 1 } else { num(a)? };
            let hi = match b {
                None => lo,
                Some("") => n,
                Some(b) => num(b)?,
            };
            if lo == 0 || (hi < lo && b != Some("")) {
                return Err(format!("`{part}` is not a page range (pages count from 1)"));
            }
            for p in lo..=hi.min(n) {
                out.insert(p - 1);
            }
        }
        Ok(out)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn orders_and_ranges() {
            assert_eq!(duplex_adf(6), vec![0, 5, 1, 4, 2, 3]);
            let r = parse_range("1-2,5,7-", 8).unwrap();
            let mut v: Vec<_> = r.into_iter().collect();
            v.sort();
            assert_eq!(v, vec![0, 1, 4, 6, 7]);
            assert!(parse_range("0", 5).is_err());
            assert!(parse_range("x", 5).is_err());
            assert!(parse_range("4-", 3).unwrap().is_empty()); // open end past the last page: nothing left
        }
    }
}

/// Canonical, lower-cased paths of the real files behind the inputs. A page of a multi-page
/// file (`book.tif#2`) stands for `book.tif`; the first form never exists on disk.
fn canonical_inputs(inputs: &[PathBuf]) -> Vec<String> {
    inputs
        .iter()
        .filter_map(|p| {
            legatorocr_engine::files::split_frame(p)
                .0
                .canonicalize()
                .ok()
        })
        .map(|p| p.to_string_lossy().to_lowercase())
        .collect()
}

/// Canonical form of a file that may not exist yet: its folder, canonicalised, plus its name.
fn canonical_target(p: &Path) -> Option<String> {
    let parent = p
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .canonicalize()
        .ok()?;
    Some(parent.join(p.file_name()?).to_string_lossy().to_lowercase())
}

/// The first named output file (`--pdf`, `--txt` …) that is also an input.
fn named_output_clobbers_input(
    outputs: &[&Option<PathBuf>],
    inputs: &[PathBuf],
) -> Option<PathBuf> {
    let canon = canonical_inputs(inputs);
    outputs
        .iter()
        .filter_map(|o| o.as_ref())
        .find(|o| canonical_target(o).is_some_and(|t| canon.contains(&t)))
        .cloned()
}

/// The first page-image path (`stem`, `stem_L`, `stem_R` + extension, in `out_dir`) that is one of
/// the input files themselves, compared by canonical path (and case-insensitively, for the
/// case-folding file systems of Windows and macOS).
fn output_clobbers_input(
    out_dir: &Path,
    stems: &[String],
    ext: &str,
    inputs: &[PathBuf],
) -> Option<PathBuf> {
    let dir = out_dir.canonicalize().ok()?;
    let canon = canonical_inputs(inputs);
    for stem in stems {
        for suffix in ["", "_L", "_R"] {
            let cand = dir.join(format!("{stem}{suffix}.{ext}"));
            if canon.contains(&cand.to_string_lossy().to_lowercase()) {
                return Some(cand);
            }
        }
    }
    None
}

fn parse_page_size(s: &str) -> Result<(f32, f32)> {
    if let Some(size) = legatorocr_core::paper_size_mm(s) {
        return Ok(size);
    }
    let lower = s.to_ascii_lowercase();
    let (w, h) = lower
        .split_once('x')
        .context("page size must be a name (a2..a6, b3..b6, letter, legal, tabloid) or WxH")?;
    let num = |t: &str| -> Result<f32> {
        t.trim().parse().map_err(|_| {
            anyhow::anyhow!("--page-size {s:?}: {t:?} is not a number (WxH in mm, or a paper name)")
        })
    };
    let (w, h) = (num(w)?, num(h)?);
    in_range("page-size width", w, 10.0, 2000.0)?;
    in_range("page-size height", h, 10.0, 2000.0)?;
    Ok((w, h))
}

fn main() -> Result<()> {
    // `legatorocr collection …` has its own small command line (new, add, list, run, search).
    if collection::wanted() {
        return collection::main();
    }
    // `legatorocr … | head` closes our stdout early: end quietly like other Unix tools
    // instead of panicking inside println!.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = info
            .payload()
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| info.payload().downcast_ref::<&str>().copied())
            .unwrap_or("");
        if msg.contains("Broken pipe") {
            std::process::exit(0);
        }
        default_hook(info);
    }));
    // The folder with extracted archives is removed on every way out that unwinds, a panic
    // included (`process::exit` paths call `cleanup` themselves).
    struct Scratch;
    impl Drop for Scratch {
        fn drop(&mut self) {
            legatorocr_engine::archive::cleanup();
        }
    }
    let _scratch = Scratch;
    // The command is one large function with many early-return modes; its stack frame outgrew the
    // 1 MB main-thread stack of Windows (found by CI: "main has overflowed its stack"). Run it on a
    // thread with a generous stack (address space is only reserved, not used).
    let worker = std::thread::Builder::new()
        .name("legatorocr-main".into())
        .stack_size(256 << 20)
        .spawn(real_main)
        .context("cannot start the main thread")?;
    match worker.join() {
        Ok(r) => r,
        Err(p) => std::panic::resume_unwind(p),
    }
}

/// Expand `{date}`, `{year}`, `{month}`, `{day}`, `{name}` in an output path and create the
/// folders of a templated path.
/// `to` as a `/`-separated path relative to the folder `from` (both may not exist yet: then the
/// path as given is used). Empty when they are the same folder.
fn relative_dir(from: &Path, to: &Path) -> String {
    let abs = |p: &Path| -> Option<PathBuf> {
        let p = if p.as_os_str().is_empty() {
            Path::new(".")
        } else {
            p
        };
        std::fs::canonicalize(p).ok()
    };
    let slash = |p: &Path| {
        p.components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/")
    };
    let (Some(a), Some(b)) = (abs(from), abs(to)) else {
        return slash(to);
    };
    let (ac, bc): (Vec<_>, Vec<_>) = (a.components().collect(), b.components().collect());
    let common = ac.iter().zip(&bc).take_while(|(x, y)| x == y).count();
    if common == 0 {
        return slash(to);
    }
    let mut parts: Vec<String> = vec!["..".to_string(); ac.len() - common];
    parts.extend(
        bc[common..]
            .iter()
            .map(|c| c.as_os_str().to_string_lossy().into_owned()),
    );
    parts.join("/")
}

fn expand_path(p: &mut Option<PathBuf>, name: &str) -> Result<()> {
    let Some(path) = p.as_ref() else {
        return Ok(());
    };
    let text = path.to_string_lossy().into_owned();
    if !text.contains(['{', '}']) {
        return Ok(());
    }
    let done = legatorocr_engine::naming::expand(&text, name, legatorocr_engine::now_unix())?;
    let path = PathBuf::from(done);
    if done_has_mark(&path) {
        *p = Some(path);
        return Ok(());
    }
    if let Some(parent) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("{}: cannot create the folder", parent.display()))?;
    }
    *p = Some(path);
    Ok(())
}

fn done_has_mark(p: &std::path::Path) -> bool {
    p.to_string_lossy()
        .contains(legatorocr_engine::naming::TITLE_MARK)
}

/// Replace the `{title}` stand-in once OCR text exists, and create the folders.
fn resolve_title(p: &mut Option<PathBuf>, title: &str) -> Result<()> {
    let Some(path) = p.as_ref().filter(|x| done_has_mark(x)) else {
        return Ok(());
    };
    let path = PathBuf::from(
        path.to_string_lossy()
            .replace(legatorocr_engine::naming::TITLE_MARK, title),
    );
    if let Some(parent) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("{}: cannot create the folder", parent.display()))?;
    }
    *p = Some(path);
    Ok(())
}

/// `--watch`: run this program once per new file with the same options.
fn watch_loop(cli: &Cli, dir: &std::path::Path) -> Result<()> {
    let pdf = cli.pdf.as_ref().map(|p| p.to_string_lossy().into_owned());
    if !pdf
        .as_deref()
        .is_some_and(|t| t.contains("{name}") || t.contains("{title}"))
    {
        bail!("--watch needs --pdf with {{name}} (or {{title}}) in it, e.g. --pdf \"out/{{name}}.pdf\", so every file gets its own output");
    }
    if !dir.is_dir() {
        bail!("--watch: {} is not a folder", dir.display());
    }
    // the same command line minus the watch options
    let mut args: Vec<std::ffi::OsString> = Vec::new();
    let mut it = std::env::args_os().skip(1);
    while let Some(a) = it.next() {
        let t = a.to_string_lossy().into_owned();
        if t == "--watch" || t == "--watch-interval" {
            it.next();
        } else if t.starts_with("--watch=")
            || t.starts_with("--watch-interval=")
            || t == "--watch-skip-existing"
        {
        } else {
            args.push(a);
        }
    }
    let exe = std::env::current_exe().context("cannot find this program to run it again")?;
    let mut w = legatorocr_engine::watch::Watcher::new(dir, cli.watch_skip_existing);
    eprintln!("watching {} (Ctrl+C to stop)", dir.display());
    loop {
        for f in w.poll() {
            eprintln!("new file: {}", f.display());
            match std::process::Command::new(&exe)
                .args(&args)
                .arg(&f)
                .status()
            {
                Ok(s) if s.success() => eprintln!("done: {}", f.display()),
                Ok(s) => eprintln!("failed ({s}): {}", f.display()),
                Err(e) => eprintln!("cannot run for {}: {e}", f.display()),
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(cli.watch_interval.max(1)));
    }
}

/// `--check-update`: ask GitHub for the newest release and say which it is. Read-only.
fn check_update() -> Result<()> {
    use legatorocr_engine::update::{self, Outcome};
    legatorocr_engine::offline::refuse("--check-update")?;
    eprintln!(
        "contacting {} (GitHub sees your IP address) ...",
        update::HOST
    );
    let mine = env!("CARGO_PKG_VERSION");
    match update::check(mine)? {
        Outcome::Newest => println!("you have the newest version ({mine})"),
        Outcome::Newer(v) => println!("version {v} is available: {}", update::RELEASES_PAGE),
    }
    Ok(())
}

/// `legatorocr --dump-options`: one line per option for the window's "All options" panel, so the
/// panel always matches the build it ships with. Tab-separated: long name, short name, kind
/// (`flag`, `value`, `repeat` = the flag is given again for each value, `multi` = several values
/// after one flag), value name, allowed values (comma-separated), default, help (one line).
fn dump_options() {
    let cmd = Cli::command();
    for a in cmd.get_arguments() {
        let Some(long) = a.get_long() else { continue };
        if a.is_hide_set() || matches!(long, "help" | "version") {
            continue;
        }
        let takes = a.get_action().takes_values();
        let kind = if !takes {
            "flag"
        } else if matches!(a.get_action(), clap::ArgAction::Append) {
            "repeat"
        } else if a.get_num_args().is_some_and(|n| n.max_values() > 1) {
            "multi"
        } else {
            "value"
        };
        let vname = a
            .get_value_names()
            .map(|v| {
                v.iter()
                    .map(|s| s.to_string())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        let vals = a
            .get_possible_values()
            .iter()
            .filter(|v| !v.is_hide_set())
            .map(|v| v.get_name().to_string())
            .collect::<Vec<_>>()
            .join(",");
        let def = a
            .get_default_values()
            .iter()
            .map(|v| v.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ");
        let clean = |t: &str| t.replace(['\t', '\n', '\r'], " ");
        let help = a
            .get_long_help()
            .or(a.get_help())
            .map(|h| h.to_string())
            .unwrap_or_default();
        println!(
            "{long}\t{}\t{kind}\t{}\t{vals}\t{}\t{}",
            a.get_short().map(String::from).unwrap_or_default(),
            clean(&vname),
            clean(&def),
            clean(&help)
        );
    }
}

fn real_main() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--dump-options") {
        dump_options();
        return Ok(());
    }
    let mut cli = Cli::parse();
    legatorocr_engine::offline::set(cli.offline);
    if cli.check_update {
        return check_update();
    }
    if let Some(addr) = cli.scan_escl.clone() {
        legatorocr_engine::offline::refuse("--scan-escl")?;
        let o = escl::Options {
            dpi: cli.scan_dpi,
            mode: cli.scan_mode.clone(),
            source: cli.scan_source.clone(),
            max_pages: cli.scan_pages,
        };
        let files = escl::scan(&addr, &o, &cli.scan_dir)?;
        eprintln!(
            "scanned {} page(s) into {}",
            files.len(),
            cli.scan_dir.display()
        );
        if cli.scan_only {
            for f in &files {
                println!("{}", f.display());
            }
            return Ok(());
        }
        cli.inputs.extend(files);
    }
    legatorocr_engine::set_accurate(cli.accurate);
    if cli.force_ocr {
        cli.ocr_mode = Some("force".into());
        cli.ocr = true;
    }
    if cli.redo_ocr {
        cli.ocr_mode = Some("redo".into());
        cli.ocr = true;
    }
    if cli.rotate_pages {
        cli.auto_rotate = true;
    }
    if let Some(t) = cli.output_type.as_deref() {
        if t != "pdf" {
            cli.pdfa = true;
            if let Some(n) = t.strip_prefix("pdfa-").and_then(|n| n.parse::<u8>().ok()) {
                cli.pdfa_part = n;
            }
        }
    }
    match cli.optimize {
        Some(0) => cli.pdf_quality = 0,
        Some(2) => apply_optimize_caps(&mut cli, 70, 100, None),
        Some(3) => apply_optimize_caps(&mut cli, 50, 72, Some(200)),
        _ => {}
    }
    if let Some(n) = cli.jobs.filter(|&n| n > 0) {
        // The global pool is built once, before any parallel work. A silly value (`--jobs 99999999999`)
        // used to keep the program busy spawning threads for good; no machine has use for more threads
        // than a few times its cores.
        const MAX_JOBS: usize = 256;
        if n > MAX_JOBS {
            eprintln!("--jobs {n} is more than any machine can use: {MAX_JOBS} threads");
        }
        let _ = rayon::ThreadPoolBuilder::new()
            .num_threads(n.min(MAX_JOBS))
            .build_global();
    }
    // Tesseract passes over a word or pattern file it cannot open without a word, so a typo in the
    // path would silently give the page no help at all: say so here.
    for (flag, path) in [
        ("--user-words", &cli.user_words),
        ("--user-patterns", &cli.user_patterns),
    ] {
        if let Some(p) = path {
            if std::fs::File::open(p).is_err() || !p.is_file() {
                bail!("{flag}: {} is not a file that can be read", p.display());
            }
        }
    }
    let pdfa_level = cli.pdfa_level.to_ascii_uppercase();
    if pdfa_level != "B" {
        if !cli.pdfa {
            bail!("--pdfa-level {pdfa_level} needs --pdfa");
        }
        if pdfa_level == "U" && cli.pdfa_part == 1 {
            bail!("PDF/A-1 has no level U: use --pdfa-part 2 or 3, or --pdfa-level A or B");
        }
        if pdfa_level == "A" {
            if !cli.ocr {
                bail!("--pdfa-level A needs --ocr: the structure tree is the recognised text");
            }
            cli.tagged_pdf = true;
        }
    }
    legatorocr_engine::DEFAULT_PDFA_LEVEL.store(
        pdfa_level.as_bytes()[0],
        std::sync::atomic::Ordering::Relaxed,
    );
    if cli.tagged_pdf && !cli.ocr {
        bail!("--tagged-pdf tags the recognised text; add --ocr");
    }
    if cli.tagged_pdf && cli.pdf.is_none() {
        bail!("--tagged-pdf needs --pdf");
    }
    if let Ok(mut g) = legatorocr_engine::DEFAULT_TAGGED.lock() {
        *g = if cli.tagged_pdf && cli.tagged.is_none() {
            Some(legatorocr_engine::tagstruct::bcp47(&cli.lang))
        } else {
            cli.tagged.clone()
        };
    }
    if !cli.figure.is_empty() {
        if !cli.tagged_pdf {
            bail!("--figure belongs in a tagged PDF: add --tagged-pdf (or --pdfa-level A)");
        }
        legatorocr_engine::figures::set(
            cli.figure
                .iter()
                .map(|f| {
                    legatorocr_engine::figures::parse(f)
                        .map_err(|e| anyhow::anyhow!("--figure {e}"))
                })
                .collect::<Result<Vec<_>>>()?,
        );
    }
    legatorocr_engine::DEFAULT_TAGGED_STRUCT
        .store(cli.tagged_pdf, std::sync::atomic::Ordering::Relaxed);
    legatorocr_engine::DEFAULT_PDFA_PART.store(cli.pdfa_part, std::sync::atomic::Ordering::Relaxed);
    if let Some(dir) = cli.watch.clone() {
        return watch_loop(&cli, &dir);
    }
    if let Some(y) = cli.rights_death_year {
        if cli.rights_notice.is_some() {
            bail!("--rights-death-year and --rights-notice both write the rights notice; use one");
        }
        let today = 1970 + (legatorocr_engine::now_unix() / 31_556_952) as i32;
        cli.rights_notice = Some(legatorocr_engine::rights::notice(
            y,
            today,
            cli.rights_author.as_deref(),
            cli.rights_deed_number
                .as_deref()
                .zip(cli.rights_deed_date.as_deref()),
        )?);
    }
    if let Some(pw) = cli
        .pdf_password
        .clone()
        .or_else(|| std::env::var("LEGATOROCR_PDF_PASSWORD").ok())
    {
        legatorocr_engine::set_pdf_password(&pw);
    }
    {
        let first = cli.inputs.first().cloned();
        let name = first
            .as_deref()
            .and_then(|f| f.file_stem().or_else(|| f.file_name()))
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "scan".into());
        for p in [
            &mut cli.pdf,
            &mut cli.txt,
            &mut cli.hocr,
            &mut cli.alto,
            &mut cli.page_xml,
            &mut cli.json,
            &mut cli.docx,
            &mut cli.epub,
            &mut cli.markdown,
            &mut cli.cbz,
            &mut cli.tei,
            &mut cli.package,
        ] {
            expand_path(p, &name)?;
        }
        if let Some(stem) = cli
            .pdf
            .as_deref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
        {
            if legatorocr_engine::naming::is_generic(&stem) {
                eprintln!("note: {stem:?} says nothing about the content; a name such as \"{{date}}_{{name}}.pdf\" or \"{{year}}/{{month}}/contract_ACME.pdf\" keeps an archive in order");
            }
        }
    }
    if cli.list_profiles {
        for (n, d) in legatorocr_engine::profiles::list() {
            println!("{n:<20} {d}");
        }
        return Ok(());
    }
    if let Some(sums) = &cli.verify_sums {
        let v = legatorocr_engine::checksums::verify(sums)?;
        for n in &v.mismatched {
            println!("MISMATCH  {n}");
        }
        for n in &v.missing {
            println!("MISSING   {n}");
        }
        println!(
            "{} ok, {} mismatched, {} missing",
            v.ok,
            v.mismatched.len(),
            v.missing.len()
        );
        std::process::exit(if v.all_good() { 0 } else { 1 });
    }
    if cli.audit_log.is_none() && (cli.retain_until.is_some() || cli.legal_hold) {
        bail!("--retain-until and --legal-hold need --audit-log");
    }
    if let Some(d) = &cli.retain_until {
        legatorocr_engine::audit::check_date(d)?;
    }
    if (cli.checksums
        || cli.txt_each
        || cli.rights_notice.is_some()
        || cli.bagit.is_some()
        || cli.ocfl.is_some()
        || cli.package.is_some()
        || cli.catalog.is_some()
        || cli.dublin_core)
        && cli.pdf.is_none()
    {
        bail!("--checksums, --txt-each, --rights-notice, --bagit, --ocfl, --package, --catalog and --dublin-core need --pdf");
    }
    if !cli.ocr
        && [
            &cli.pdf,
            &cli.txt,
            &cli.hocr,
            &cli.alto,
            &cli.page_xml,
            &cli.json,
            &cli.docx,
            &cli.epub,
            &cli.markdown,
            &cli.cbz,
            &cli.package,
        ]
        .iter()
        .any(|p| p.as_deref().is_some_and(done_has_mark))
    {
        bail!("{{title}} in an output name is taken from the recognised text; add --ocr");
    }
    if (cli.tables_xlsx.is_some() || cli.tables_html.is_some()) && !cli.ocr {
        bail!("--tables-xlsx and --tables-html read the recognised text; add --ocr");
    }
    if cli.txt_each && !cli.ocr {
        bail!("--txt-each needs --ocr");
    }
    if cli.compare_text {
        let [r, h] = cli.inputs.as_slice() else {
            bail!("--compare-text needs exactly two files: REFERENCE and OCR-OUTPUT");
        };
        let rd = |p: &PathBuf| {
            std::fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))
        };
        let (ta, tb) = (rd(r)?, rd(h)?);
        if let Some(out) = &cli.diff_html {
            let (wa, wb) = (
                legatorocr_engine::textdiff::words(&ta),
                legatorocr_engine::textdiff::words(&tb),
            );
            let ops = legatorocr_engine::textdiff::diff(&wa, &wb);
            let name = |p: &PathBuf| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("?")
                    .to_string()
            };
            write_atomic(
                out,
                legatorocr_engine::textdiff::html(&wa, &wb, &ops, &name(r), &name(h)).as_bytes(),
            )?;
            let sm = legatorocr_engine::textdiff::summary(&ops);
            eprintln!(
                "wrote {} ({} words alike, {} only in the first, {} only in the second)",
                out.display(),
                sm.same,
                sm.only_a,
                sm.only_b
            );
        }
        let x = legatorocr_engine::eval::rates(&ta, &tb);
        println!(
            "CER {:.2}%  WER {:.2}%  (reference: {} characters, {} words)",
            x.cer * 100.0,
            x.wer * 100.0,
            x.ref_chars,
            x.ref_words
        );
        return Ok(());
    }
    if cli.scan_active {
        for f in &cli.inputs {
            let Ok(data) = std::fs::read(f) else {
                println!("{}: cannot read", f.display());
                continue;
            };
            if !data.starts_with(b"%PDF") {
                continue;
            }
            match legatorocr_engine::search::pdf_active_content(data) {
                Ok(hits) => {
                    if hits.is_empty() {
                        println!("{}: nothing active found", f.display());
                    } else {
                        let list: Vec<String> =
                            hits.iter().map(|(k, n)| format!("{k} x{n}")).collect();
                        println!("{}: {}", f.display(), list.join(", "));
                    }
                }
                Err(e) => println!("{}: could not be read ({e})", f.display()),
            }
        }
        return Ok(());
    }
    if let Some(line) = &cli.merkle_verify {
        let f: Vec<&str> = line.split_whitespace().collect();
        let ok = f.len() >= 4
            && match (f[2].parse::<usize>(), f[3].parse::<usize>()) {
                (Ok(m), Ok(n)) => {
                    let path: Vec<String> = f
                        .get(4)
                        .map(|p| p.split(',').map(str::to_string).collect())
                        .unwrap_or_default();
                    legatorocr_engine::merkle::check(
                        f[0],
                        f[1],
                        m,
                        n,
                        &path,
                        cli.merkle_expect.as_deref().unwrap_or(""),
                    )
                }
                _ => false,
            };
        println!(
            "{}",
            if ok {
                "proof is valid: the file belongs to the collection with that root"
            } else {
                "proof does NOT lead to that root"
            }
        );
        std::process::exit(if ok { 0 } else { 1 });
    }
    if let Some(line) = &cli.merkle_verify_consistency {
        use legatorocr_engine::merkle as mk;
        let f: Vec<&str> = line
            .split_whitespace()
            .skip_while(|t| *t == "consistency:")
            .collect();
        let sizes = match (
            f.first().and_then(|t| t.parse::<usize>().ok()),
            f.get(1).and_then(|t| t.parse::<usize>().ok()),
        ) {
            (Some(m), Some(n)) if f.len() <= 3 => Some((m, n)),
            _ => None,
        };
        let Some((m, n)) = sizes else {
            bail!("expected a line like \"consistency: OLD_SIZE NEW_SIZE path,path,...\"");
        };
        let path: Vec<String> = f
            .get(2)
            .map(|p| p.split(',').map(str::to_string).collect())
            .unwrap_or_default();
        match mk::check_consistency_hex(
            m,
            n,
            cli.merkle_old_root.as_deref().unwrap_or(""),
            cli.merkle_expect.as_deref().unwrap_or(""),
            &path,
        ) {
            Ok(()) => {
                println!("proof is valid: the old collection is unchanged inside the new one")
            }
            Err(mk::ProofError::BadInput(e)) => bail!("{e}"),
            Err(e) => {
                println!("proof does NOT hold: {e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if let Some(sums) = &cli.merkle_root {
        use legatorocr_engine::merkle as mk;
        let text = std::fs::read_to_string(sums)
            .with_context(|| format!("{}: cannot read", sums.display()))?;
        let entries = if cli.merkle_keep_order || cli.merkle_consistency.is_some() {
            mk::parse_sums_in_order(&text)?
        } else {
            mk::parse_sums(&text)?
        };
        let leaves = mk::leaves_of(&entries);
        let r = mk::hex(&mk::root(&leaves));
        println!("merkle root of {} file(s): {r}", entries.len());
        if let Some(m) = cli.merkle_consistency {
            let proof = mk::consistency_proof(&leaves, m).map_err(|e| anyhow::anyhow!("{e}"))?;
            println!(
                "old root of the first {m} file(s): {}",
                mk::hex(&mk::root(&leaves[..m]))
            );
            let hexes: Vec<String> = proof.iter().map(|h| mk::hex(h)).collect();
            println!("consistency: {m} {} {}", entries.len(), hexes.join(","));
        }
        if let Some(name) = &cli.merkle_proof {
            let Some(i) = entries.iter().position(|(n, _)| n == name) else {
                bail!("{name} is not listed in {}", sums.display());
            };
            let path: Vec<String> = mk::proof(&leaves, i).iter().map(|h| mk::hex(h)).collect();
            println!(
                "proof: {} {} {} {} {}",
                entries[i].0,
                entries[i].1,
                i,
                entries.len(),
                path.join(",")
            );
        }
        if let Some(e) = &cli.merkle_expect {
            if !e.eq_ignore_ascii_case(&r) {
                println!("root does NOT match the expected value");
                std::process::exit(1);
            }
            println!("root matches the expected value");
        }
        return Ok(());
    }
    if cli.pdfa && cli.encrypt_pdf {
        bail!("PDF/A forbids encryption: use --pdfa or --encrypt-pdf, not both");
    }
    if cli.pdfa && cli.object_streams && cli.pdfa_part == 1 {
        bail!(
            "PDF/A-1 forbids object streams: use --pdfa-part 2 or 3, or leave out --object-streams"
        );
    }
    if cli.sign_pdf.is_some() && cli.object_streams {
        bail!("--object-streams does not apply to --sign-pdf: a file that already has object streams is rewritten as a classic file before it is signed");
    }
    if cli.linearize && cli.object_streams {
        bail!("--linearize cannot be combined with --object-streams");
    }
    legatorocr_engine::tei::set_facsimile_dir(cli.tei_facsimile.clone());
    legatorocr_engine::pdfcrypt::set_linearize(cli.linearize);
    legatorocr_engine::pdfcrypt::set_jbig2(cli.jbig2);
    legatorocr_engine::pdfcrypt::set_compact(cli.object_streams);
    if cli.encrypt_pdf {
        legatorocr_engine::pdfcrypt::set(
            &std::env::var("LEGATOROCR_PDF_USER_PASSWORD").unwrap_or_default(),
            &std::env::var("LEGATOROCR_PDF_OWNER_PASSWORD").unwrap_or_default(),
            legatorocr_engine::pdfcrypt::parse_perms(&cli.pdf_permissions)?,
        )?;
    }
    let plan = legatorocr_engine::pdftools::Plan {
        merge: cli.merge_pdf,
        pages: cli.extract_pages.clone(),
        split_every: cli.split_pdf_every,
        watermark: cli.watermark.clone(),
        number_format: cli.number_pages.clone(),
        header: cli.header.clone(),
        footer: cli.footer.clone(),
        bates: cli.bates.clone(),
        sanitize: cli.sanitize,
        rotate: cli.rotate_pdf.clone(),
        crop_mm: cli.crop_pdf.clone(),
        booklet: cli.booklet,
        info: [
            ("Author", &cli.author),
            ("Subject", &cli.subject),
            ("Keywords", &cli.keywords),
        ]
        .into_iter()
        .filter_map(|(k, v)| v.as_ref().map(|v| (k.to_string(), v.clone())))
        .collect(),
    };
    let only_pdfs = !cli.inputs.is_empty()
        && cli
            .inputs
            .iter()
            .all(|i| i.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")));
    if plan.active() || ((cli.encrypt_pdf || cli.object_streams || cli.linearize) && only_pdfs) {
        let written =
            legatorocr_engine::pdftools::run(&cli.inputs, &cli.out_dir, cli.pdf.as_deref(), &plan)?;
        for w in &written {
            println!("wrote {}", w.display());
        }
        return Ok(());
    }
    if let Some(f) = &cli.timestamp {
        let r = legatorocr_engine::tsa::stamp(f, cli.tsa_url.as_deref().unwrap_or(""))?;
        println!(
            "{}: stamped {} UTC, reply saved as {}",
            f.display(),
            r.gen_time,
            legatorocr_engine::tsa::tsr_path(f).display()
        );
        return Ok(());
    }
    if let Some(f) = &cli.timestamp_verify {
        match legatorocr_engine::tsa::verify(f, cli.tsa_ca.as_deref()) {
            Ok(r) => println!(
                "{}: matches its time stamp of {}{}",
                f.display(),
                r.gen_time,
                if cli.tsa_ca.is_some() {
                    " (signature verified by openssl)"
                } else {
                    " (signature NOT checked: give --tsa-ca)"
                }
            ),
            Err(e) => {
                println!("{}: {e}", f.display());
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if let [i, o] = cli.decode_worker.as_slice() {
        if let Err(e) = legatorocr_engine::isolate::worker(i, o) {
            eprintln!("{e}");
            std::process::exit(2);
        }
        return Ok(());
    }
    if let Some(p) = &cli.plugin {
        legatorocr_engine::plugin::set(Some(p));
    }
    if cli.isolate_decoders {
        legatorocr_engine::isolate::enable(legatorocr_engine::isolate::Config {
            exe: std::env::current_exe()?,
            memory_mb: cli.decoder_memory,
            timeout_s: cli.decoder_timeout,
        });
    }
    if let Some(out) = &cli.integrity_hints {
        let signals = legatorocr_engine::integrity::parse_signals(&cli.integrity_signals)
            .map_err(|e| anyhow::anyhow!(e))?;
        let ocr_o = OcrOptions {
            engine: cli.engine,
            lang: legatorocr_engine::ocr::canonical_lang(&cli.lang),
            psm: cli.psm,
            min_conf: cli.min_conf,
            tesseract: cli.tesseract.clone(),
            tessdata: cli.tessdata.clone(),
            modern_spelling: cli.ocr_modern_spelling,
            user_words: cli.user_words.clone(),
            user_patterns: cli.user_patterns.clone(),
        };
        let want_words = cli.ocr && signals.contains(&"line_size");
        if want_words {
            check_ocr(&ocr_o)?;
        }
        let mut pages = Vec::new();
        for p in &cli.inputs {
            let img = legatorocr_engine::load_image(p)?;
            let g = img.to_luma8();
            let bytes = std::fs::read(p).ok();
            let words = if want_words {
                let pg = legatorocr_core::PageImage::Gray(g.clone());
                legatorocr_engine::ocr::recognize(&pg, cli.dpi.unwrap_or(300), &ocr_o)
                    .map_err(|e| anyhow::anyhow!("OCR failed on {}: {e}", p.display()))?
            } else {
                Vec::new()
            };
            let rep = legatorocr_engine::integrity::analyse(
                &g,
                bytes.as_deref(),
                &words,
                &signals,
                &p.display().to_string(),
            );
            eprintln!("{}: {} region(s) to check", p.display(), rep.hints.len());
            pages.push(rep);
        }
        write_atomic(
            out,
            legatorocr_engine::integrity::to_json(&pages, &signals).as_bytes(),
        )?;
        eprintln!(
            "wrote {} (indicators for a person to check; not a verdict, high false-alarm risk)",
            out.display()
        );
        return Ok(());
    }
    if cli.verify_document {
        for p in &cli.inputs {
            let img = legatorocr_engine::load_image(p)?;
            let g = img.to_luma8();
            println!("{}:", p.display());
            let qr = legatorocr_engine::verifier::qr_read(&g);
            if qr.is_empty() {
                println!("  QR: none read");
            }
            for (q, _) in &qr {
                println!("  QR: {q}");
            }
            // a QR code repeats its three finder squares by design: not a finding
            let cm: Vec<_> = legatorocr_engine::verifier::copy_move(&g, 40, 48)
                .into_iter()
                .filter(|c| {
                    let (cx, cy) = (
                        (c.bbox.0 + c.bbox.2) as i32 / 2,
                        (c.bbox.1 + c.bbox.3) as i32 / 2,
                    );
                    !qr.iter().any(|(_, b)| {
                        cx >= b.0 - 8 && cx <= b.2 + 8 && cy >= b.1 - 8 && cy <= b.3 + 8
                    })
                })
                .collect();
            if cm.is_empty() {
                println!("  copy-move: nothing found");
            }
            if let Some(dq) = std::fs::read(p)
                .ok()
                .and_then(|b| legatorocr_engine::verifier::jpeg_double_quant(&b))
            {
                if dq.likely_double {
                    println!("  double-JPEG: the coefficient histograms show a comb pattern (score {:.1}); this JPEG was probably saved twice  [hint: re-saving is common and harmless; a pasted-in part from another file would need more evidence]", dq.score);
                } else {
                    println!("  double-JPEG: no sign of a second save (score {:.1}; a small or smooth picture, or a second save at a similar or higher quality, hides it)", dq.score);
                }
            }
            let marks = legatorocr_engine::verifier::round_marks(&g, cli.dpi.unwrap_or(300), 0.85);
            if marks.is_empty() {
                println!("  round marks (stamps, seals): none found");
            }
            for m in &marks {
                println!("  round mark: centre ({}, {}), radius {} px, {:.0} % of the outline is ink  [a round stamp or seal, or a large letter O or logo: look at it]", m.cx, m.cy, m.radius, m.coverage * 100.0);
            }
            for c in &cm {
                println!("  copy-move: {} blocks repeat at offset ({}, {}), source area {:?}  [check by eye: repeated letters or stamps are common]", c.blocks, c.dx, c.dy, c.bbox);
            }
        }
        return Ok(());
    }
    if newtools::run(&cli)? {
        return Ok(());
    }
    if let Some(out) = &cli.fuse_frames {
        if cli.inputs.len() < 2 {
            bail!("--fuse-frames needs two or more photos of the same page");
        }
        let frames: Vec<image::RgbImage> = cli
            .inputs
            .iter()
            .map(|p| legatorocr_engine::load_image(p).map(|i| i.to_rgb8()))
            .collect::<Result<_>>()?;
        let r = legatorocr_core::fusion::fuse(&frames, cli.fuse_max_shift, 2500.0)
            .context("no frames")?;
        for (p, s) in cli.inputs.iter().zip(&r.shifts) {
            match s {
                Some((x, y)) => eprintln!("{}: aligned (shift {x},{y})", p.display()),
                None => eprintln!("{}: left out (did not match the first frame)", p.display()),
            }
        }
        r.image
            .save(out)
            .with_context(|| format!("writing {}", out.display()))?;
        println!(
            "wrote {} from {} of {} frames",
            out.display(),
            r.shifts.iter().flatten().count(),
            r.shifts.len()
        );
        return Ok(());
    }
    if let Some(f) = &cli.pades_level {
        let data = std::fs::read(f)?;
        let lv = legatorocr_engine::pades::analyse(&data)?;
        print!("{}", legatorocr_engine::pades::render(&lv));
        let bad = lv.is_empty()
            || lv.iter().any(|l| {
                l.findings
                    .iter()
                    .any(|x| x.severity == legatorocr_engine::pades::Severity::Error)
            });
        std::process::exit(if bad { 1 } else { 0 });
    }
    if let Some(f) = &cli.pades_lt {
        let rd = |v: &[PathBuf]| -> Result<Vec<Vec<u8>>> {
            v.iter()
                .map(|p| std::fs::read(p).with_context(|| format!("reading {}", p.display())))
                .collect()
        };
        let out = match &cli.pdf {
            Some(n) => n.clone(),
            None => f.with_extension("lt.pdf"),
        };
        let r = legatorocr_engine::pades::extend_lt(
            &std::fs::read(f)?,
            &rd(&cli.dss_cert)?,
            &rd(&cli.dss_ocsp)?,
            &rd(&cli.dss_crl)?,
        )?;
        std::fs::write(&out, r)?;
        println!("{}: validation store added", out.display());
        return Ok(());
    }
    if let Some(f) = &cli.pades_lta {
        let url = cli.tsa_url.clone().unwrap_or_default();
        let out = match &cli.pdf {
            Some(n) => n.clone(),
            None => f.with_extension("lta.pdf"),
        };
        let r = legatorocr_engine::pades::add_document_timestamp(&std::fs::read(f)?, &|d| {
            Ok(legatorocr_engine::tsa::request(&url, d)?.0)
        })?;
        std::fs::write(&out, r)?;
        println!("{}: document time stamp added", out.display());
        return Ok(());
    }
    if let Some(f) = &cli.sign_pdf {
        let out = match &cli.pdf {
            Some(n) => n.clone(),
            None => f.with_extension("signed.pdf"),
        };
        legatorocr_engine::sign::sign_pdf(
            f,
            &out,
            cli.sign_p12.as_deref().unwrap(),
            &cli.sign_pass_env,
            cli.sign_name.as_deref(),
            cli.sign_reason.as_deref(),
            cli.tsa_url.as_deref().filter(|_| cli.sign_timestamp),
            cli.sign_visible
                .as_deref()
                .map(|v| {
                    legatorocr_engine::sign::parse_visible(
                        v,
                        cli.sign_name.as_deref(),
                        cli.sign_reason.as_deref(),
                    )
                })
                .transpose()?
                .as_ref(),
            cli.sign_pades,
        )?;
        println!("wrote {}", out.display());
        return Ok(());
    }
    if let Some(f) = &cli.pdfa_check {
        let bytes = std::fs::read(f).with_context(|| format!("cannot read {}", f.display()))?;
        let findings = legatorocr_engine::pdfapreflight::check_bytes(&bytes);
        let mut bad = false;
        for x in &findings {
            println!("{} {}", if x.ok { "ok  " } else { "FAIL" }, x.what);
            bad |= !x.ok;
        }
        if legatorocr_engine::pdfapreflight::have_verapdf(&cli.verapdf) {
            let flavour = String::from_utf8_lossy(&bytes);
            let part = flavour
                .split("pdfaid:part")
                .nth(1)
                .and_then(|s| s.chars().find(|c| c.is_ascii_digit()))
                .unwrap_or('2');
            match legatorocr_engine::pdfapreflight::run_verapdf(
                &cli.verapdf,
                f,
                &format!("{part}b"),
            ) {
                Ok((pass, line)) => {
                    println!("{} veraPDF: {line}", if pass { "ok  " } else { "FAIL" });
                    bad |= !pass;
                }
                Err(e) => {
                    println!("FAIL veraPDF: {e}");
                    bad = true;
                }
            }
        } else {
            println!(
                "note veraPDF not found ({}): only the built-in subset was checked",
                cli.verapdf
            );
        }
        println!(
            "{}: {}",
            f.display(),
            if bad {
                "problems found"
            } else {
                "no problem found by these checks (not a PDF/A validation)"
            }
        );
        std::process::exit(if bad { 1 } else { 0 });
    }
    if let Some(f) = &cli.verify_pdf_signatures {
        let rs =
            legatorocr_engine::sign::verify_pdf(f, cli.sign_ca.as_deref(), cli.tsa_ca.as_deref())?;
        if rs.is_empty() {
            println!("{}: no signature", f.display());
            std::process::exit(1);
        }
        let mut bad = false;
        for r in &rs {
            let note = if r.covers_whole_file {
                ""
            } else {
                " (content was added after this signature)"
            };
            match &r.result {
                Ok(()) => println!(
                    "signature {} [{}]: data matches{}{}",
                    r.index,
                    r.sub_filter,
                    if cli.sign_ca.is_some() {
                        ", chain verified"
                    } else {
                        ", chain NOT checked: give --sign-ca"
                    },
                    note
                ),
                Err(e) => {
                    bad = true;
                    println!("signature {} [{}]: FAILED: {e}", r.index, r.sub_filter);
                }
            }
            match &r.timestamp {
                None => println!("  time stamp inside: none"),
                Some(Ok(t)) => println!(
                    "  time stamp inside: {t} UTC, for this signature{}",
                    if cli.tsa_ca.is_some() {
                        " (authority verified)"
                    } else {
                        " (authority NOT checked: give --tsa-ca)"
                    }
                ),
                Some(Err(e)) => {
                    bad = true;
                    println!("  time stamp inside: FAILED: {e}");
                }
            }
        }
        if bad {
            std::process::exit(1);
        }
        return Ok(());
    }
    if cli.mcp {
        let exe = std::env::current_exe()?;
        legatorocr_engine::mcp::serve(&exe, std::io::stdin().lock(), std::io::stdout().lock())?;
        return Ok(());
    }
    if let (Some(list), None) = (&cli.fadgi_levels, &cli.measure_edge) {
        let m = legatorocr_engine::fadgi::parse_measurements(list)?;
        let r = legatorocr_engine::fadgi::classify(legatorocr_engine::fadgi::CATEGORY, &m)?;
        print!("{}", legatorocr_engine::fadgi::render(&r));
        return Ok(());
    }
    if let Some(f) = &cli.measure_edge {
        let img = image::open(f)
            .with_context(|| format!("reading {}", f.display()))?
            .to_luma8();
        let roi = match &cli.edge_roi {
            Some(r) => {
                let v: Vec<u32> = r
                    .split(',')
                    .map(|t| t.trim().parse())
                    .collect::<Result<_, _>>()
                    .context("--edge-roi: expected X,Y,W,H")?;
                if v.len() != 4 {
                    bail!("--edge-roi: expected X,Y,W,H");
                }
                (v[0], v[1], v[2], v[3])
            }
            None => (0, 0, img.width(), img.height()),
        };
        let Some(r) = legatorocr_core::sfr::measure(&img, roi) else {
            bail!("no clear straight edge in that region (needs a near-vertical edge with strong contrast)");
        };
        println!("edge angle {:.2} deg", r.angle_deg);
        println!("MTF50 {:.3} cycles/pixel", r.mtf50);
        println!("MTF10 {:.3} cycles/pixel", r.mtf10);
        if let Some(d) = cli.dpi {
            println!("MTF50 {:.1} lp/mm at {d} dpi", r.mtf50 * d as f64 / 25.4);
        }
        if let Some(list) = &cli.fadgi_levels {
            // half the sampling frequency is 0.5 cycles per pixel
            let at_half = r
                .curve
                .windows(2)
                .find(|w| w[0].0 <= 0.5 && w[1].0 >= 0.5)
                .map(|w| {
                    let t = (0.5 - w[0].0) / (w[1].0 - w[0].0).max(1e-12);
                    w[0].1 + t * (w[1].1 - w[0].1)
                });
            let mut m = legatorocr_engine::fadgi::Measurements {
                ppi: cli.dpi.map(f64::from),
                mtf50_pct_of_half_sampling: Some(r.mtf50 / 0.5 * 100.0),
                sfr_at_half_sampling: at_half,
                ..Default::default()
            };
            let given = legatorocr_engine::fadgi::parse_measurements(list)?;
            macro_rules! over {
                ($($f:ident),*) => { $(if given.$f.is_some() { m.$f = given.$f; })* };
            }
            over!(
                ppi,
                uniformity_pct,
                delta_e_mean,
                sampling_efficiency_pct,
                sfr_at_half_sampling,
                mtf50_pct_of_half_sampling,
                scale_error_pct,
                sharpening_max_mtf,
                noise_levels
            );
            let rep = legatorocr_engine::fadgi::classify(legatorocr_engine::fadgi::CATEGORY, &m)?;
            print!("{}", legatorocr_engine::fadgi::render(&rep));
        }
        return Ok(());
    }
    if let Some(src) = &cli.backup_from {
        let reports = legatorocr_engine::backup::run(src, &cli.backup_to, cli.backup_read_only)?;
        let mut bad = false;
        for r in &reports {
            println!(
                "{}: {} files, {} bytes verified",
                r.dest.display(),
                r.files,
                r.bytes
            );
            for p in &r.problems {
                bad = true;
                println!("  PROBLEM: {p}");
            }
        }
        print!("{}", legatorocr_engine::backup::checklist(reports.len()));
        if bad {
            std::process::exit(1);
        }
        return Ok(());
    }
    if let Some(f) = &cli.efactura {
        let xml = legatorocr_engine::efactura::read_xml(f)?;
        let inv = legatorocr_engine::efactura::parse(&xml)?;
        let problems = legatorocr_engine::efactura::check(&inv);
        print!("{}", legatorocr_engine::efactura::render(&inv, &problems));
        let mut broken = !problems.is_empty();
        if cli.efactura_rules {
            let violations =
                legatorocr_engine::en16931::check(&legatorocr_engine::en16931::from_ubl(&xml)?);
            for v in &violations {
                println!("RULE {v}");
            }
            if violations.is_empty() {
                println!("rules: no violation among the rules this program checks");
            }
            broken |= !violations.is_empty();
        }
        if broken {
            std::process::exit(1);
        }
        return Ok(());
    }
    if let Some(obj) = &cli.verify_ocfl {
        let problems = legatorocr_engine::ocfl::verify(obj)?;
        if problems.is_empty() {
            println!("{}: OCFL object is intact", obj.display());
            return Ok(());
        }
        for p in &problems {
            println!("{}: {p}", obj.display());
        }
        std::process::exit(1);
    }
    if !cli.extract_project.is_empty() {
        let (pdf, dir) = (&cli.extract_project[0], &cli.extract_project[1]);
        let (proj, n) = legatorocr_engine::embedproject::extract(pdf, dir)?;
        println!(
            "{n} files written to {}; run again with: legatorocr --project {} --pdf NEW.pdf",
            dir.display(),
            proj.display()
        );
        return Ok(());
    }
    if let Some(f) = &cli.verify_epub {
        let data = std::fs::read(f).with_context(|| format!("{}: cannot read", f.display()))?;
        let report = legatorocr_engine::epubverify::check(&data);
        print!("{}", legatorocr_engine::epubverify::render(&report));
        if report.errors() > 0 {
            std::process::exit(1);
        }
        return Ok(());
    }
    if let Some(bag) = &cli.verify_bag {
        let report = legatorocr_engine::bagit::validate(bag)?;
        for f in &report.findings {
            let kind = match f.severity {
                legatorocr_engine::bagit::Severity::Error => "problem",
                legatorocr_engine::bagit::Severity::Warning => "warning",
            };
            println!(
                "{}: {kind} [{}] {}: {}",
                bag.display(),
                f.category.label(),
                f.path,
                f.message
            );
        }
        if report.valid && report.findings.is_empty() {
            println!("{}: bag is intact", bag.display());
        }
        println!(
            "{}: complete: {}, valid: {}",
            bag.display(),
            if report.complete { "yes" } else { "no" },
            if report.valid { "yes" } else { "no" }
        );
        if !report.valid {
            std::process::exit(1);
        }
        return Ok(());
    }
    if let Some(list) = &cli.install_modules {
        return install_modules(
            list,
            cli.yes,
            cli.package_manager.as_deref(),
            &cli.tesseract,
        );
    }
    if cli.doctor {
        let checks = legatorocr_engine::doctor::run(&cli.tesseract);
        print!("{}", legatorocr_engine::doctor::render(&checks));
        return Ok(());
    }
    if cli.ocr_languages {
        let o = OcrOptions {
            lang: "eng".into(),
            ..OcrOptions::default()
        };
        let v = check_ocr(&o).context("no OCR engine is available")?;
        let have = legatorocr_engine::ocr::list_languages(&o)?;
        println!("{v}");
        for (iso, tess, name) in legatorocr_engine::ocr::UI_LANGUAGES {
            if have.iter().any(|h| h == tess) {
                println!("{iso}  {tess}  {name:<11} installed");
            } else {
                println!(
                    "{iso}  {tess}  {name:<11} MISSING — {}",
                    legatorocr_engine::ocr::install_hint(tess)
                );
            }
        }
        return Ok(());
    }
    if (cli.search_regex || cli.search_exact || cli.search_max > 0)
        && cli.search.is_none()
        && cli.search_preset.is_none()
    {
        bail!(
            "--search-regex, --search-exact and --search-max go with --search or --search-preset"
        );
    }
    if cli.search_help {
        for (name, what, pat) in legatorocr_engine::search::PRESETS {
            println!("{name:<9} {what}\n          {pat}");
        }
        println!(
            "\nIn --search text: ? = one letter, * = any letters, `A NEAR/5 B` = within 5 words."
        );
        return Ok(());
    }
    if let Some(name) = &cli.search_preset {
        return run_search(&cli, legatorocr_engine::search::preset(name)?);
    }
    if let Some(q) = &cli.search {
        return run_search(&cli, q);
    }
    if let Some(text) = &cli.make_separator {
        let Some(bc) = legatorocr_core::barcode::render(text, 4, 500) else {
            bail!("--make-separator: use 1–80 printable ASCII characters");
        };
        if bc.width() > 2480 {
            bail!(
                "--make-separator: this text needs a {}-px wide code, more than the 2480-px page; use at most about 45 characters",
                bc.width()
            );
        }
        let mut sheet = image::GrayImage::from_pixel(2480, 3508, image::Luma([255]));
        let (ox, oy) = (
            2480u32.saturating_sub(bc.width()) / 2,
            (3508 - bc.height()) / 2,
        );
        image::imageops::replace(&mut sheet, &bc, ox as i64, oy as i64);
        let safe: String = text
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .take(40)
            .collect();
        let out = std::path::PathBuf::from(format!("separator_{safe}.png"));
        sheet.save(&out)?;
        eprintln!("wrote {} (A4, 300 dpi: print at 100 %)", out.display());
        return Ok(());
    }
    if !matches!(cli.rotate, 0 | 90 | 180 | 270) {
        bail!("--rotate must be 0, 90, 180 or 270");
    }
    if cli.dpi.is_some_and(|d| !(36..=2400).contains(&d)) {
        bail!("--dpi must be between 36 and 2400");
    }
    if cli.pdf_quality > 100 {
        bail!("--pdf-quality must be 0..=100");
    }
    if !(1..=13).contains(&cli.psm) {
        bail!("--psm must be 1..=13 (0 is orientation-only and yields no text)");
    }
    in_range("margin", cli.margin, 0.0, 200.0)?;
    in_range("max-skew", cli.max_skew, 0.0, 15.0)?;
    in_range("sauvola-k", cli.sauvola_k, 0.0, 1.0)?;
    in_range("min-conf", cli.min_conf, 0.0, 100.0)?;
    if let Some(s) = cli.skew {
        in_range("skew", s, -45.0, 45.0)?;
    }
    let threshold = Threshold::from_name(&cli.threshold).with_context(|| {
        format!(
            "unknown --threshold '{}' (sauvola, wolf, niblack, nick, bradley, bernsen, phansalkar, edgeplus, otsu, auto)",
            cli.threshold
        )
    })?;
    in_range("picture-sensitivity", cli.picture_sensitivity, 0.0, 1.0)?;
    in_range("sharpen", cli.sharpen, 0.0, 2.0)?;
    let classify_rules = match &cli.classify {
        None => {
            if cli.classify_out.is_some() || cli.sort_originals.is_some() {
                bail!("--classify-out and --sort-originals need --classify RULES");
            }
            None
        }
        Some(p) => {
            if !cli.ocr {
                bail!("--classify needs --ocr (the rules read the recognised text)");
            }
            let src = std::fs::read_to_string(p)
                .with_context(|| format!("cannot read the rules file {}", p.display()))?;
            Some(
                legatorocr_engine::classify::parse(&src)
                    .map_err(|e| anyhow::anyhow!("{}: {e}", p.display()))?,
            )
        }
    };
    if cli.sort_move && cli.sort_originals.is_none() {
        bail!("--sort-move needs --sort-originals DIR");
    }
    let fill_color =
        match cli.erase_color.as_deref() {
            None => None,
            Some(c) => Some(legatorocr_core::cleanup::parse_color(c).with_context(|| {
                format!("unknown --erase-color '{c}' (white, black or #RRGGBB)")
            })?),
        };
    in_range("denoise", cli.denoise, 0.0, 1.0)?;
    in_range("deblur", cli.deblur, 0.0, 1.0)?;
    in_range("despeckle-strength", cli.despeckle_strength, 0.25, 4.0)?;
    if let Some(d) = cli.output_dpi {
        if !(36..=1200).contains(&d) {
            bail!("--output-dpi must be between 36 and 1200 (got {d})");
        }
    }
    if !(36..=300).contains(&cli.hybrid_dpi) {
        bail!(
            "--hybrid-dpi must be between 36 and 300 (got {})",
            cli.hybrid_dpi
        );
    }
    if !(1..=100).contains(&cli.jpeg_quality) {
        bail!(
            "--jpeg-quality must be between 1 and 100 (got {})",
            cli.jpeg_quality
        );
    }
    let align = parse_align(&cli.align)?;
    let settings = Settings {
        dpi: cli.dpi.unwrap_or(300),
        rotate_quarters: (cli.rotate / 90) as u8,
        auto_orient: !cli.no_auto_orient,
        split: match cli.split {
            Split::Auto => SplitMode::Auto,
            Split::Off => SplitMode::Off,
            Split::Middle => SplitMode::Middle,
        },
        deskew: !cli.no_deskew,
        manual_skew_deg: cli.skew,
        max_skew_deg: cli.max_skew,
        margins_mm: [cli.margin; 4],
        page_size_mm: cli.page_size.as_deref().map(parse_page_size).transpose()?,
        fit_width: cli.fit_width,
        fit_height: cli.fit_height,
        mode: match cli.mode {
            Mode::Color => OutputMode::Color,
            Mode::Gray => OutputMode::Gray,
            Mode::Bw => OutputMode::BlackWhite,
            Mode::Mixed => OutputMode::Mixed,
            Mode::Hybrid => OutputMode::Hybrid,
        },
        sauvola_k: cli.sauvola_k,
        despeckle: !cli.no_despeckle,
        dewarp: cli.dewarp,
        content_adjust_mm: [0.0; 4],
        align,
        threshold,
        normalize_bg: cli.normalize,
        output_dpi: cli.output_dpi,
        picture_sensitivity: cli.picture_sensitivity,
        hybrid_bg_dpi: cli.hybrid_dpi,
        auto_invert: cli.invert,
        auto_levels: cli.auto_levels,
        sharpen: cli.sharpen,
        dewarp_margin: cli.dewarp_margin,
        smooth_glyphs: cli.smooth_glyphs.unwrap_or(0),
        fold_shadow: cli.fold_shadow,
        fill_color,
        right_to_left: cli.right_to_left,
        remove_bg: cli.remove_background,
        denoise: cli.denoise,
        deblur: cli.deblur,
        punch_holes: cli.punch_holes,
        fingers: cli.fingers,
        remove_lines: cli.remove_lines,
        sheet_erase_zones: Vec::new(),
        sheet_orient_locked: false,
        sheet_turn_deg: cli.sheet_turn,
        auto_sheet_turn: cli.auto_sheet_turn,
        sheet_work_mm: match cli.work_area.as_deref() {
            None => None,
            Some(v) => Some(
                legatorocr_core::cleanup::parse_zones(v)
                    .filter(|z| z.len() == 1)
                    .map(|z| z[0])
                    .ok_or_else(|| {
                        anyhow::anyhow!("--work-area needs X,Y,WIDTH,HEIGHT in mm (width and height > 0)")
                    })?,
            ),
        },
        sheet_split_frac: match cli.cut_at {
            None => None,
            Some(f) if f.is_finite() && f > 0.0 && f < 1.0 => Some(f),
            Some(_) => anyhow::bail!("--cut-at needs a fraction between 0 and 1, e.g. 0.45"),
        },
        sheet_split_angle_deg: if cli.cut_angle.is_finite() && cli.cut_angle.abs() <= 20.0 {
            cli.cut_angle
        } else {
            anyhow::bail!("--cut-angle needs degrees between -20 and 20")
        },
        sheet_keystone: if [cli.keystone_v, cli.keystone_h]
            .iter()
            .all(|k| k.is_finite() && k.abs() <= 30.0)
        {
            [cli.keystone_v, cli.keystone_h]
        } else {
            anyhow::bail!("--keystone-v and --keystone-h need percentages between -30 and 30")
        },
        page_keystone: [0.0; 2],
        part_settings: [None, None],
        page_ocr_zones: String::new(),
        page_ocr_ignore: String::new(),
        page_image_boxes: String::new(),
        sheet_dewarp_guides: Vec::new(),
        sheet_picture_zones: Vec::new(),
        sheet_no_picture_zones: Vec::new(),
        no_picture_zones: legatorocr_core::cleanup::parse_zones(&cli.no_picture_zone.join(";"))
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "--no-picture-zone needs X,Y,WIDTH,HEIGHT in mm (width and height > 0)"
                )
            })?,
        auto_pictures: !cli.no_auto_pictures,
        dewarp_guides: legatorocr_core::dewarp::parse_guides(&cli.dewarp_guide.join(";"))
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "--dewarp-guide needs at least two X,Y points (fractions 0-1) separated by spaces"
                )
            })?,
        erase_zones: legatorocr_core::cleanup::parse_zones(&cli.erase.join(";")).ok_or_else(
            || anyhow::anyhow!("--erase needs X,Y,WIDTH,HEIGHT in mm (width and height > 0)"),
        )?,
        picture_zones: legatorocr_core::cleanup::parse_zones(&cli.picture_zone.join(";"))
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "--picture-zone needs X,Y,WIDTH,HEIGHT in mm (width and height > 0)"
                )
            })?,
        dropout: legatorocr_core::Dropout::from_name(&cli.dropout)
            .ok_or_else(|| anyhow::anyhow!("--dropout must be off, red, green or blue"))?,
        despeckle_strength: cli.despeckle_strength,
        show_through: cli.show_through,
        descreen: cli.descreen,
        perspective: cli.perspective,
        trim_background: cli.trim_background,
    };

    let project = cli.project.as_deref().map(Project::load).transpose()?;
    let profile = cli
        .profile
        .as_deref()
        .map(legatorocr_engine::profiles::load)
        .transpose()?;
    if project.is_some() || profile.is_some() {
        // the loaded settings replace the processing options: say so for those given explicitly
        const PROCESSING: &[&str] = &[
            "--mode",
            "--dpi",
            "--margin",
            "--page-size",
            "--split",
            "--no-deskew",
            "--skew",
            "--max-skew",
            "--threshold",
            "--sauvola-k",
            "--sharpen",
            "--lang-auto",
            "--ocr-zone",
            "--ocr-ignore",
            "--figure",
            "--header",
            "--footer",
            "--bates",
            "--sanitize",
            "--rotate-pdf",
            "--crop-pdf",
            "--booklet",
            "--pdfa-check",
            "--verapdf",
            "--dewarp-margin",
            "--smooth-glyphs",
            "--classify",
            "--classify-out",
            "--sort-originals",
            "--sort-move",
            "--fold-shadow",
            "--erase-color",
            "--right-to-left",
            "--remove-background",
            "--denoise",
            "--deblur",
            "--despeckle-strength",
            "--output-dpi",
            "--hybrid-dpi",
            "--dropout",
            "--descreen",
            "--perspective",
            "--trim-background",
            "--dewarp",
            "--fingers",
            "--punch-holes",
            "--remove-lines",
            "--erase",
            "--work-area",
            "--cut-at",
            "--picture-zone",
        ];
        let given: Vec<String> = std::env::args()
            .skip(1)
            .filter_map(|a| {
                let name = a.split('=').next().unwrap_or("").to_string();
                PROCESSING.contains(&name.as_str()).then_some(name)
            })
            .collect();
        if !given.is_empty() {
            eprintln!(
                "warning: --{} settings replace the processing options given on the command line ({}); change them in the {} instead",
                if project.is_some() { "project" } else { "profile" },
                given.join(", "),
                if project.is_some() { "project file" } else { "profile" }
            );
        }
    }
    if cli.skew.is_some() && cli.no_deskew {
        eprintln!("warning: --skew sets the angle by hand and is applied even though --no-deskew is given");
    }
    let settings = match (&project, &profile) {
        (Some(p), _) => p.settings.clone(),
        (None, Some(p)) => p.settings.clone(),
        _ => settings,
    };
    if let Some(name) = &cli.save_profile {
        let p = Project {
            settings: settings.clone(),
            extra: vec![("pdf_quality".into(), cli.pdf_quality.to_string())],
            sheets: Vec::new(),
        };
        let f = legatorocr_engine::profiles::save_user(name, &p)?;
        eprintln!("profile '{name}' saved: {}", f.display());
        if cli.inputs.is_empty() && project.is_none() && cli.pdf.is_none() {
            return Ok(());
        }
    }

    let ocr_opts = OcrOptions {
        engine: cli.engine,
        lang: legatorocr_engine::ocr::canonical_lang(&cli.lang),
        psm: cli.psm,
        min_conf: cli.min_conf,
        tesseract: cli.tesseract.clone(),
        tessdata: cli.tessdata.clone(),
        modern_spelling: cli.ocr_modern_spelling,
        user_words: cli.user_words.clone(),
        user_patterns: cli.user_patterns.clone(),
    };
    if let Some(d) = cli.dpi.filter(|_| cli.ocr) {
        if d < 200 {
            eprintln!("note: {d} dpi is low for OCR; letters are often misread below 200 dpi (pages are enlarged for OCR, but a rescan at 300 dpi is better)");
        } else if d > 400 {
            eprintln!("note: above 400 dpi plain text gets much slower to recognise without becoming more accurate; 300 dpi is enough for most print");
        }
    }
    if cli.ocr {
        let v = check_ocr(&ocr_opts)?;
        eprintln!("OCR engine: {v}, language: {}", cli.lang);
    }
    if cli.auto_rotate {
        let o = OcrOptions {
            lang: "osd".into(),
            ..ocr_opts.clone()
        };
        check_ocr(&o).context("--auto-rotate needs Tesseract with the 'osd' language data")?;
    }
    if let Some(d) = &cli.archive_package {
        if !cli.ocr {
            bail!("--archive-package needs --ocr (it keeps the recognised words)");
        }
        legatorocr_engine::reprocess::prepare(d)?;
        if cli.json.is_none() {
            cli.json = Some(d.join("derived").join("ocr.json"));
        }
    }
    if (cli.txt.is_some()
        || cli.hocr.is_some()
        || cli.alto.is_some()
        || cli.page_xml.is_some()
        || cli.docx.is_some()
        || cli.epub.is_some()
        || cli.markdown.is_some()
        || cli.tei.is_some()
        || cli.json.is_some()
        || cli.passages_jsonl.is_some()
        || cli.fff_out.is_some())
        && !cli.ocr
    {
        bail!("--txt, --hocr, --alto, --page-xml, --json, --docx, --tei, --passages-jsonl and --fff-out need --ocr");
    }
    if (cli.collation_report.is_some() || cli.vote_occurrences.is_some()) && !cli.ocr {
        bail!("--collation-report and --vote-occurrences need --ocr");
    }
    if cli.passages_crops.is_some() && cli.passages_jsonl.is_none() {
        bail!("--passages-crops needs --passages-jsonl");
    }
    if cli.pdf_layers && cli.pdf.is_none() {
        bail!("--pdf-layers needs --pdf");
    }
    if cli
        .article_query
        .as_deref()
        .is_some_and(|q| q.trim().is_empty())
    {
        bail!("--article-query needs a text to look for");
    }
    if cli.article_crops.is_some() != cli.article_query.is_some() {
        bail!("--article-crops and --article-query go together");
    }
    if cli.article_crops.is_some() && !cli.ocr {
        bail!("--article-crops needs --ocr");
    }
    for p in cli
        .txt
        .iter()
        .chain(cli.hocr.iter())
        .chain(cli.alto.iter())
        .chain(cli.json.iter())
        .chain(cli.docx.iter())
        .chain(cli.epub.iter())
        .chain(cli.markdown.iter())
        .chain(cli.cbz.iter())
        .chain(cli.tei.iter())
        .chain(cli.passages_jsonl.iter())
    {
        if !cli.dry_run {
            legatorocr_engine::check_writable(p)?;
        }
    }
    if cli.pdf.is_none()
        && cli.djvu.is_none()
        && matches!(cli.format, Fmt::None)
        && cli.txt.is_none()
        && cli.hocr.is_none()
        && cli.alto.is_none()
        && cli.page_xml.is_none()
        && cli.json.is_none()
        && cli.fff_out.is_none()
        && cli.docx.is_none()
        && cli.epub.is_none()
        && cli.markdown.is_none()
        && cli.cbz.is_none()
        && cli.tei.is_none()
        && cli.passages_jsonl.is_none()
        && cli.article_crops.is_none()
        && cli.report.is_none()
        && cli.multitiff.is_none()
        && !cli.report_outliers
    {
        bail!("nothing to do: give --pdf and/or an image --format");
    }

    // --- run: process → (save images) → OCR → PDF ---------------------------
    // Fail now, not after an hour of OCR: make sure the outputs can be written.
    if let Some(pdf) = cli
        .pdf
        .as_ref()
        .filter(|p| !cli.dry_run && !done_has_mark(p))
    {
        legatorocr_engine::check_writable(pdf)?;
    }
    let mut inputs: Vec<PathBuf> = Vec::new();
    let mut adjusts: Vec<SheetAdj> = Vec::new();
    if let Some(pr) = &project {
        for (p, a) in &pr.sheets {
            inputs.push(p.clone());
            adjusts.push(a.clone());
        }
    }
    for p in &cli.inputs {
        if p.is_dir() {
            let found = collect_images(std::slice::from_ref(p));
            if found.is_empty() {
                bail!("no images (png, jpg, tif, bmp) in folder {}", p.display());
            }
            inputs.extend(found);
        } else {
            // multi-page TIFFs become one sheet per page; anything else is passed on as is
            let pages = collect_images(std::slice::from_ref(p));
            if pages.is_empty() {
                inputs.push(p.clone());
            } else {
                inputs.extend(pages);
            }
        }
    }
    adjusts.resize(inputs.len(), SheetAdj::default());
    if cli.burst {
        if project.is_some() {
            bail!("--burst cannot be combined with --project (its per-page adjustments follow the old order)");
        }
        let imgs: Vec<PathBuf> = inputs
            .iter()
            .filter(|p| {
                !legatorocr_engine::files::is_pdf(&legatorocr_engine::files::split_frame(p).0)
            })
            .cloned()
            .collect();
        if imgs.len() == inputs.len() && !imgs.is_empty() {
            let r = legatorocr_engine::burst::ingest_opts(
                &imgs,
                cli.burst_gap,
                cli.burst_drop_unusable,
            );
            for (u, why) in &r.unusable {
                eprintln!(
                    "--burst: {} {} ({})",
                    if !r.paths.contains(u) {
                        "left out"
                    } else if cli.burst_drop_unusable {
                        "kept (every frame looks unusable):"
                    } else {
                        "looks unusable:"
                    },
                    u.display(),
                    match why {
                        legatorocr_core::quality::Unusable::Dark => "dark frame",
                        legatorocr_core::quality::Unusable::Featureless => "no detail",
                        legatorocr_core::quality::Unusable::Covered => "lens covered?",
                    }
                );
            }
            if let Some(p) = &r.pace {
                eprintln!(
                    "--burst: {} shots, typical {:.0} s between pages (90 % within {:.0} s), {} retake(s); suggested timer: {} s",
                    p.shots, p.median_s, p.p90_s, p.retakes, p.suggested_s
                );
                if let (Some(t), n) = (p.interval_s, p.implied_retakes) {
                    if n > 0 {
                        eprintln!(
                            "--burst: timer rhythm of {t:.0} s; {n} shot(s) missing from it (taken and deleted, usually retakes)"
                        );
                    }
                }
            }
            if r.reordered {
                eprintln!("--burst: pages put in capture-time order (EXIF)");
            }
            for (d, k) in &r.dropped {
                eprintln!(
                    "--burst: left out {} (weaker copy of {})",
                    d.display(),
                    k.display()
                );
            }
            if r.dropped.is_empty() {
                eprintln!("--burst: no repeated frames found");
            }
            inputs = r.paths;
            adjusts = Vec::new();
        } else {
            eprintln!("--burst: only applies to plain image inputs; skipped");
        }
    }
    adjusts.resize(inputs.len(), SheetAdj::default());
    if cli.duplex_adf || cli.reverse || cli.pages.is_some() {
        let n = inputs.len();
        let mut order: Vec<usize> = (0..n).collect();
        if cli.duplex_adf {
            if !n.is_multiple_of(2) {
                bail!("--duplex-adf needs an even number of pages (fronts, then backs); got {n}");
            }
            order = page_order::duplex_adf(n);
        }
        if cli.reverse {
            order.reverse();
        }
        if let Some(r) = &cli.pages {
            let keep =
                page_order::parse_range(r, n).map_err(|e| anyhow::anyhow!("--pages: {e}"))?;
            order.retain(|i| keep.contains(i));
            if order.is_empty() {
                bail!("--pages {r}: no page left (there are {n})");
            }
        }
        inputs = order.iter().map(|&i| inputs[i].clone()).collect();
        adjusts = order.iter().map(|&i| adjusts[i].clone()).collect();
        eprintln!("page selection/order: {} of {n} page(s) used", inputs.len());
    }
    if cli.skip_text || cli.ocr_mode.as_deref() == Some("skip") {
        // inputs are PDF pages as `file.pdf#N`; decide once per file
        let mut seen: std::collections::HashMap<PathBuf, bool> = std::collections::HashMap::new();
        let mut keep = Vec::with_capacity(inputs.len());
        for p in &inputs {
            let base = legatorocr_engine::files::split_frame(p).0;
            let has = legatorocr_engine::files::is_pdf(&base)
                && *seen
                    .entry(base.clone())
                    .or_insert_with(|| legatorocr_engine::search::pdf_has_text(&base));
            keep.push(!has);
        }
        let skipped = keep.iter().filter(|k| !**k).count();
        if skipped > 0 {
            let files = seen.values().filter(|h| **h).count();
            eprintln!(
                "--skip-text: left out {skipped} page(s) of {files} PDF(s) that already have text"
            );
            let mut it = keep.iter();
            inputs.retain(|_| *it.next().unwrap());
            let mut it = keep.iter();
            adjusts.retain(|_| *it.next().unwrap());
            if inputs.is_empty() {
                eprintln!("nothing to do: every PDF already has text");
                return Ok(());
            }
        }
    }
    if let Some(spec) = &cli.shard {
        let (i, n) = spec
            .split_once('/')
            .and_then(|(a, b)| {
                Some((
                    a.trim().parse::<usize>().ok()?,
                    b.trim().parse::<usize>().ok()?,
                ))
            })
            .filter(|&(i, n)| n >= 1 && (1..=n).contains(&i))
            .context("--shard needs I/N with 1 <= I <= N, e.g. 2/4")?;
        let total = inputs.len();
        let (from, to) = ((i - 1) * total / n, i * total / n);
        eprintln!("shard {i}/{n}: pages {}..{} of {total}", from + 1, to);
        inputs = inputs[from..to].to_vec();
        adjusts = adjusts[from..to].to_vec();
    }
    if inputs.is_empty() {
        bail!("the project lists no pages");
    }
    if let Some(f) = &cli.apply_text {
        let src = std::fs::read_to_string(f)
            .with_context(|| format!("--apply-text: cannot read {}", f.display()))?;
        legatorocr_engine::corrections::set(&src);
        let pages = legatorocr_engine::corrections::page_count();
        if pages != inputs.len() {
            eprintln!(
                "--apply-text: {} has {pages} page(s), the run has {} input page(s); extra or missing pages are left as recognised (a split sheet gives more output pages)",
                f.display(),
                inputs.len()
            );
        }
    }
    if let Some(f) = &cli.find_replace {
        let src = std::fs::read_to_string(f)
            .with_context(|| format!("--find-replace: cannot read {}", f.display()))?;
        let rules = legatorocr_engine::textrules::parse(&src)
            .map_err(|e| anyhow::anyhow!("--find-replace {}: {e}", f.display()))?;
        legatorocr_engine::textrules::set_rules(rules);
    }
    if cli.dry_run {
        println!(
            "{} page(s) would be processed, in this order:",
            inputs.len()
        );
        for (i, p) in inputs.iter().enumerate() {
            println!("{:>5}  {}", i + 1, p.display());
        }
        let mut outs: Vec<String> = Vec::new();
        for (name, v) in [
            ("PDF", &cli.pdf),
            ("text", &cli.txt),
            ("hOCR", &cli.hocr),
            ("Word", &cli.docx),
        ] {
            if let Some(p) = v {
                outs.push(format!("{name}: {}", p.display()));
            }
        }
        if !matches!(cli.format, Fmt::None) || outs.is_empty() {
            outs.push(format!("page images in {}", cli.out_dir.display()));
        }
        println!("would write -> {}", outs.join("; "));
        println!("(--dry-run: nothing was processed)");
        return Ok(());
    }
    let mut archive_project: Option<Project> = None;
    if let Some(path) = cli.save_project.as_ref().or(cli.archive_package.as_ref()) {
        let mut pr = Project {
            settings: settings.clone(),
            extra: Vec::new(),
            sheets: Vec::new(),
        };
        pr.extra
            .push(("pdf_quality".into(), cli.pdf_quality.to_string()));
        pr.extra
            .push(("skip_blank".into(), cli.skip_blank.to_string()));
        pr.extra
            .push(("uniform_size".into(), cli.uniform_size.to_string()));
        for (p, a) in inputs.iter().zip(&adjusts) {
            pr.sheets.push((
                std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()),
                a.clone(),
            ));
        }
        if cli.save_project.is_some() {
            pr.save(path)?;
            eprintln!("project saved: {}", path.display());
        }
        if cli.archive_package.is_some() {
            archive_project = Some(pr);
        }
    }
    let stems = output_stems(&inputs);
    let from_project = project.is_some();
    let phone_paper = match &cli.phone_paper {
        Some(n) => Some(legatorocr_engine::files::paper_mm(n).ok_or_else(|| {
            anyhow::anyhow!("--phone-paper: unknown paper '{n}' (A3, A4, A5, A6, B5, Letter, Legal or WIDTHxHEIGHT in mm)")
        })?),
        None => None,
    };
    let sheets: Vec<SheetInput> = inputs
        .iter()
        .zip(&adjusts)
        .map(|(p, a)| {
            // a project fixes the resolution; otherwise read it from the image header
            let dpi = cli
                .dpi
                .or_else(|| if from_project { None } else { detect_dpi(p) })
                .or_else(|| {
                    phone_paper
                        .filter(|_| !from_project)
                        .and_then(|pp| legatorocr_engine::files::dpi_from_paper(p, pp))
                })
                .or_else(|| {
                    if from_project {
                        None
                    } else {
                        legatorocr_engine::files::photo_dpi_guess(p)
                    }
                })
                .unwrap_or(settings.dpi);
            SheetInput {
                path: p.clone(),
                settings: a.apply(&Settings {
                    dpi,
                    ..settings.clone()
                }),
            }
        })
        .collect();
    if cli.report_outliers {
        let out = legatorocr_engine::find_outliers(
            &sheets,
            cli.auto_rotate.then_some(&ocr_opts),
            &AtomicBool::new(false),
        )?;
        if out.is_empty() {
            println!("no outlier pages among {}", sheets.len());
        }
        for (i, (w, h)) in &out {
            println!("{}: {:.0} x {:.0} mm", inputs[*i].display(), w, h);
        }
        return Ok(());
    }
    let save_images = !matches!(cli.format, Fmt::None);
    if cli.cbz.is_some() && !matches!(cli.format, Fmt::Png | Fmt::Jpeg) {
        bail!("--cbz needs --format png or --format jpeg (the pages of the archive)");
    }
    if save_images {
        std::fs::create_dir_all(&cli.out_dir)?;
    }
    let ext = match cli.format {
        Fmt::Png => "png",
        Fmt::Jpeg => "jpg",
        _ => "tif",
    };
    if save_images {
        if let Some(clash) = output_clobbers_input(&cli.out_dir, &stems, ext, &inputs) {
            bail!(
                "the page image {} would overwrite an input scan; choose another folder with -o (or --format none)",
                clash.display()
            );
        }
    }
    if let Some(o) = named_output_clobbers_input(
        &[
            &cli.pdf,
            &cli.txt,
            &cli.hocr,
            &cli.alto,
            &cli.json,
            &cli.passages_jsonl,
            &cli.fff_out,
            &cli.docx,
            &cli.epub,
            &cli.markdown,
            &cli.cbz,
            &cli.multitiff,
            &cli.package,
            &cli.report,
            &cli.save_project,
        ],
        &inputs,
    ) {
        bail!(
            "{} is also an input; choose another output name, it would replace the original scan",
            o.display()
        );
    }
    if cli.multitiff.is_some() && !matches!(settings.mode, legatorocr_core::OutputMode::BlackWhite)
    {
        bail!("--multitiff needs black & white pages (use --mode bw, or a profile / project that is black & white)");
    }
    let first_err: Mutex<Option<String>> = Mutex::new(None);
    let saved_images: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
    if cli.multitiff.is_some()
        && (cli.skip_duplicates || cli.split_on_blank || cli.split_on_barcode || cli.skip_blank)
    {
        bail!("--multitiff writes every processed page; do not combine it with --skip-duplicates, --split-on-blank or --skip-blank");
    }
    type Key = (usize, u8);
    let report_pages: Mutex<Vec<(Key, legatorocr_engine::report::ReportPage)>> =
        Mutex::new(Vec::new());
    let tiff_pages: Mutex<Vec<(Key, Option<legatorocr_engine::g4::G4Strip>)>> =
        Mutex::new(Vec::new());
    // A profile or project carries the PDF quality and two export switches; an explicit
    // command-line flag still wins.
    let given = |flag: &str| {
        std::env::args()
            .skip(1)
            .any(|a| a == flag || a.starts_with(&format!("{flag}=")))
    };
    let carried = |k: &str| {
        project
            .as_ref()
            .and_then(|p| p.get(k))
            .or_else(|| profile.as_ref().and_then(|p| p.get(k)))
            .map(str::to_string)
    };
    let mut pdf_quality = cli.pdf_quality;
    let mut pdf_max_dpi = 0u32;
    if !given("--pdf-quality") {
        if let Some(q) = carried("pdf_quality").and_then(|v| v.parse::<u8>().ok()) {
            pdf_quality = q.min(100);
        }
    }
    let skip_blank = cli.skip_blank || carried("skip_blank").as_deref() == Some("true");
    let uniform_size = cli.uniform_size || carried("uniform_size").as_deref() == Some("true");
    if let Some(mb) = cli.target_size {
        if cli.pdf.is_none() || !(mb.is_finite() && mb > 0.0) {
            bail!("--target-size needs --pdf and a positive number of megabytes");
        }
        if pdf_quality > 0 {
            let target_bytes = (mb as f64 * 1e6) as u64;
            let plan = legatorocr_engine::plan_for_target(
                &sheets,
                cli.auto_rotate.then_some(&ocr_opts),
                target_bytes,
                &AtomicBool::new(false),
            )?;
            pdf_quality = plan.quality;
            pdf_max_dpi = plan.max_dpi;
            let tag = if plan.met {
                "target"
            } else {
                "warning: target"
            };
            eprintln!("{tag} {mb} MB: {}", plan.summary(target_bytes));
        }
    }
    if (cli.split_on_blank || cli.split_on_barcode) && cli.pdf.is_none() {
        bail!("--split-on-blank / --split-on-barcode need --pdf");
    }
    let provenance = if cli.provenance && cli.pdfa {
        eprintln!("note: --provenance is not written into PDF/A files (it would need an XMP extension schema)");
        None
    } else if cli.provenance {
        let args: Vec<String> = std::env::args().skip(1).collect();
        Some(legatorocr_engine::provenance::build(
            &inputs,
            &args,
            legatorocr_engine::now_unix(),
        ))
    } else {
        None
    };
    let mut meta_attachments = Vec::new();
    if cli.embed_project {
        if cli.pdf.is_none() {
            bail!("--embed-project needs --pdf");
        }
        if cli.pdfa && cli.pdfa_part != 3 {
            bail!("--embed-project with --pdfa needs --pdfa-part 3 (PDF/A-1 and -2 do not allow embedded files of this kind)");
        }
        if cli.split_on_blank || cli.split_on_barcode {
            bail!("--embed-project cannot be combined with --split-on-blank / --split-on-barcode (several PDFs)");
        }
        let pairs: Vec<(PathBuf, SheetAdj)> = inputs
            .iter()
            .zip(&adjusts)
            .zip(&sheets)
            .map(|((p, a), sh)| {
                (
                    p.clone(),
                    SheetAdj {
                        dpi: Some(sh.settings.dpi),
                        ..a.clone()
                    },
                )
            })
            .collect();
        let extra = vec![
            ("pdf_quality".to_string(), pdf_quality.to_string()),
            ("skip_blank".to_string(), skip_blank.to_string()),
            ("uniform_size".to_string(), uniform_size.to_string()),
        ];
        let (atts, info) = legatorocr_engine::embedproject::build(&settings, extra, &pairs)?;
        eprintln!(
            "--embed-project: {} original file(s), {} bytes, plus project.lgr ({} bytes)",
            info.files, info.original_bytes, info.project_bytes
        );
        meta_attachments = atts;
    }
    let job = ExportJob {
        sheets: &sheets,
        pdf: cli.pdf.as_ref().map(|pdf_path| PdfExport {
            quality: pdf_quality,
            max_dpi: pdf_max_dpi,
            ocr: cli.ocr.then(|| ocr_opts.clone()),
            title: pdf_path
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.contains(legatorocr_engine::naming::TITLE_MARK))
                .map(str::to_string),
            meta: legatorocr_engine::PdfMeta {
                author: cli.author.clone(),
                subject: cli.subject.clone(),
                keywords: cli.keywords.clone(),
                created_unix: Some(legatorocr_engine::now_unix()),
                rights: cli.rights_notice.clone(),
                provenance: provenance.clone(),
                attachments: meta_attachments,
                right_to_left: cli.right_to_left,
            },
            bookmarks: cli.bookmarks,
            front_matter: cli.front_matter,
            pdfa: cli.pdfa,
        }),
        text_ocr: cli.ocr.then(|| ocr_opts.clone()),
        skip_blank,
        keep_going: cli.keep_going,
        osd: cli.auto_rotate.then(|| ocr_opts.clone()),
        uniform_size,
        skip_duplicates: cli.skip_duplicates,
        split_on_blank: cli.split_on_blank,
        split_on_barcode: cli.split_on_barcode,
    };
    legatorocr_engine::profile::enable(cli.timings);
    legatorocr_engine::ropost::set_enabled(cli.clean_text);
    legatorocr_engine::ropost::set_cedilla(cli.cedilla);
    legatorocr_engine::runninghead::set_enabled(cli.drop_running_heads);
    legatorocr_engine::pagenum::set_enabled(cli.page_labels);
    legatorocr_engine::memcap::set(cli.max_memory);
    if cli.auto_retry {
        if !cli.ocr {
            bail!("--auto-retry needs --ocr");
        }
        legatorocr_engine::autoretry::set_below(cli.auto_retry_below);
        legatorocr_engine::autoretry::set_enabled(true);
    }
    if cli.binarize_by_ocr {
        if !cli.ocr {
            bail!("--binarize-by-ocr needs --ocr");
        }
        legatorocr_engine::altbin::set_enabled(true);
    }
    if cli.form_fields {
        if cli.pdf.is_none() {
            bail!("--form-fields needs --pdf");
        }
        if cli.pdfa {
            bail!("--form-fields cannot be combined with --pdfa (form widgets need appearance streams there)");
        }
        legatorocr_engine::formfields::set_enabled(true);
    }
    if !cli.redact.is_empty() || !cli.redact_regex.is_empty() {
        if !cli.ocr {
            bail!("--redact needs --ocr (it works on the words OCR reads)");
        }
        if !matches!(cli.format, Fmt::None)
            || cli.multitiff.is_some()
            || cli.package.is_some()
            || cli.ocr_cache.is_some()
        {
            bail!("--redact cannot be combined with image output (add --format none), --multitiff, --package or --ocr-cache: those would hold the original pixels or words");
        }
        let pats = legatorocr_engine::redact::compile(&cli.redact, &cli.redact_regex)?;
        legatorocr_engine::redact::set(pats);
        let mut labels: Vec<String> = cli
            .redact
            .iter()
            .map(|n| format!("preset {}", n.trim()))
            .collect();
        labels.extend(cli.redact_regex.iter().map(|r| format!("regex {r:?}")));
        legatorocr_engine::redact::set_labels(labels);
    }
    if cli.bookmarks_headings && !cli.ocr {
        bail!("--bookmarks-headings reads the recognised text; add --ocr");
    }
    legatorocr_engine::headings::set_enabled(cli.bookmarks_headings);
    if let Some(dir) = &cli.ocr_cache {
        if !cli.ocr {
            bail!("--ocr-cache needs --ocr");
        }
        let v = check_ocr(&ocr_opts).context("no OCR engine is available")?;
        legatorocr_engine::ocrcache::set(dir.clone(), &v)
            .with_context(|| format!("{}: cannot create the cache folder", dir.display()))?;
    }
    if !cli.lang_auto.is_empty() {
        if !cli.ocr {
            bail!("--lang-auto needs --ocr");
        }
        let cands = legatorocr_engine::autolang::candidates(&cli.lang_auto)?;
        for c in &cands {
            check_ocr(&OcrOptions {
                lang: c.clone(),
                ..ocr_opts.clone()
            })
            .with_context(|| format!("--lang-auto: language {c}"))?;
        }
        legatorocr_engine::autolang::set(&ocr_opts.lang, cands);
    }
    if !cli.ocr_zone.is_empty() || !cli.ocr_ignore.is_empty() {
        if !cli.ocr {
            bail!("--ocr-zone and --ocr-ignore need --ocr");
        }
        let zones = cli
            .ocr_zone
            .iter()
            .map(|z| {
                legatorocr_engine::ocrzones::parse_zone(z)
                    .map_err(|e| anyhow::anyhow!("--ocr-zone {e}"))
            })
            .collect::<Result<Vec<_>>>()?;
        let ignores = cli
            .ocr_ignore
            .iter()
            .map(|z| {
                legatorocr_engine::ocrzones::parse_rect(z)
                    .map_err(|e| anyhow::anyhow!("--ocr-ignore {e}"))
            })
            .collect::<Result<Vec<_>>>()?;
        for l in zones
            .iter()
            .filter_map(|z| z.lang.as_deref())
            .flat_map(|l| l.split('+'))
            .collect::<std::collections::BTreeSet<_>>()
        {
            check_ocr(&OcrOptions {
                lang: l.into(),
                ..ocr_opts.clone()
            })
            .with_context(|| format!("--ocr-zone: language {l}"))?;
        }
        legatorocr_engine::ocrzones::set(zones, ignores);
    }
    if let Some(spec) = &cli.page_lang {
        if !cli.ocr {
            bail!("--page-lang needs --ocr");
        }
        let rules = legatorocr_engine::pagelang::parse(spec)?;
        for l in rules
            .iter()
            .flat_map(|r| r.lang.split('+'))
            .collect::<std::collections::BTreeSet<_>>()
        {
            check_ocr(&OcrOptions {
                lang: l.into(),
                ..ocr_opts.clone()
            })
            .with_context(|| format!("--page-lang: language {l}"))?;
        }
        legatorocr_engine::pagelang::set(rules);
    }
    legatorocr_engine::qa::enable(cli.quality_report);
    legatorocr_engine::explain::enable(cli.explain);
    legatorocr_engine::certify::enable(cli.certify);
    if cli.doubtful_words.is_some() {
        legatorocr_engine::doubtful::begin(cli.doubtful_conf);
    }
    if cli.proof_sheet.is_some() {
        legatorocr_engine::proofsheet::begin();
    }
    if cli.verify_pack.is_some() {
        legatorocr_engine::verifypack::begin(cli.verify_conf, cli.verify_per_page);
    }
    if let Some(d) = &cli.vectorize {
        legatorocr_engine::vectorize::begin(
            d.clone(),
            cli.vectorize_tolerance,
            cli.vectorize_min_area,
        );
    }
    if cli.djvu.is_some() {
        legatorocr_engine::djvu::set_thumbnails(cli.djvu_thumbnails);
        legatorocr_engine::djvu::begin();
    }
    if let (Some(dir), Some(q)) = (&cli.article_crops, &cli.article_query) {
        legatorocr_engine::articles::begin(dir, q);
    }
    if cli.collation_report.is_some() {
        legatorocr_engine::collation::begin();
    }
    if cli.vote_occurrences.is_some() {
        legatorocr_engine::occurrencevote::begin();
    }
    legatorocr_engine::viewlayers::set_enabled(cli.pdf_layers);
    if cli.passages_jsonl.is_some() {
        let ext_name = match cli.format {
            Fmt::None => "png",
            _ => ext,
        };
        legatorocr_engine::passages::begin(
            ext_name,
            cli.jpeg_quality,
            save_images.then(|| stems.clone()),
        );
    }
    if let Some(d) = &cli.passages_crops {
        std::fs::create_dir_all(d).with_context(|| format!("creating {}", d.display()))?;
        legatorocr_engine::passages::set_crops_dir(d);
    }
    let res = run_export(
        &job,
        &AtomicBool::new(false),
        &|i, pg| {
            let stem = &stems[i];
            let name = match pg.split_index {
                Some(0) => format!("{stem}_L"),
                Some(_) => format!("{stem}_R"),
                None => stem.to_string(),
            };
            eprintln!(
                "{name}: {}x{} px @ {} dpi, skew {:+.2}°{}",
                pg.image.width(),
                pg.image.height(),
                pg.dpi,
                pg.skew_deg,
                if pg.blank { ", blank" } else { "" }
            );
            let key = (i, pg.split_index.unwrap_or(0));
            if cli.report.is_some() {
                report_pages.lock().unwrap().push((
                    key,
                    legatorocr_engine::report::ReportPage::from_page(name.clone(), pg),
                ));
            }
            if cli.multitiff.is_some() {
                let strip = match &pg.image {
                    legatorocr_core::PageImage::Bw(b) => {
                        Some(legatorocr_engine::g4::G4Strip::from_bitimage(b, pg.dpi))
                    }
                    _ => None,
                };
                tiff_pages.lock().unwrap().push((key, strip));
            }
            if save_images {
                let path = cli.out_dir.join(format!("{name}.{ext}"));
                match legatorocr_engine::save_page_image_q(pg, &path, cli.jpeg_quality) {
                    Ok(_) => saved_images.lock().unwrap().push(path),
                    Err(e) => {
                        first_err
                            .lock()
                            .unwrap()
                            .get_or_insert(format!("{}: {e}", path.display()));
                    }
                }
            }
        },
        &|_, _| {},
    )?;
    if cli.apply_text.is_some() {
        let c = legatorocr_engine::corrections::totals();
        eprintln!(
            "--apply-text: {} word(s) changed, {} added, {} removed",
            c.changed, c.added, c.removed
        );
    }
    {
        let title = res
            .text
            .as_deref()
            .and_then(legatorocr_engine::naming::title_from_text)
            .unwrap_or_else(|| "untitled".into());
        for p in [
            &mut cli.pdf,
            &mut cli.txt,
            &mut cli.hocr,
            &mut cli.alto,
            &mut cli.page_xml,
            &mut cli.json,
            &mut cli.docx,
            &mut cli.epub,
            &mut cli.markdown,
            &mut cli.cbz,
            &mut cli.tei,
            &mut cli.package,
        ] {
            resolve_title(p, &title)?;
        }
    }
    if let Some(p) = &cli.fff_out {
        let text = res.text.as_deref().unwrap_or("");
        let first = inputs.first().cloned().unwrap_or_default();
        let sha = if inputs.len() == 1 {
            std::fs::read(&first)
                .map(|b| legatorocr_engine::checksums::sha256_hex(&b))
                .unwrap_or_default()
        } else {
            let all: Vec<String> = inputs
                .iter()
                .filter_map(|i| std::fs::read(i).ok())
                .map(|b| legatorocr_engine::checksums::sha256_hex(&b))
                .collect();
            legatorocr_engine::checksums::sha256_hex(all.join("\n").as_bytes())
        };
        let title = cli
            .fff_title
            .clone()
            .or_else(|| legatorocr_engine::naming::title_from_text(text))
            .unwrap_or_else(|| "untitled".into());
        let file = if inputs.len() == 1 {
            first
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            format!("{} files", inputs.len())
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let json = fff::document_ocr(
            &fff::DocMeta {
                title: &title,
                author: cli.author.as_deref().unwrap_or(""),
                year: cli.fff_year.as_deref().unwrap_or(""),
                lang: &cli.lang,
                file: &file,
                sha256: &sha,
                text,
                engine: "LegatorOCR",
                version: env!("CARGO_PKG_VERSION"),
            },
            now,
        );
        write_atomic(p, json.as_bytes())?;
        eprintln!(
            "wrote {} (FFF envelope document/ocr, {} page(s))",
            p.display(),
            text.split('\x0c').count()
        );
    }
    if cli.tables_xlsx.is_some() || cli.tables_html.is_some() {
        let found = res
            .docx_blocks
            .as_deref()
            .map(legatorocr_engine::tables::find)
            .unwrap_or_default();
        if let Some(p) = &cli.tables_xlsx {
            write_atomic(p, &legatorocr_engine::tables::xlsx(&found))?;
            eprintln!("wrote {} ({} table(s))", p.display(), found.len());
        }
        if let Some(p) = &cli.tables_html {
            let title = p
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            write_atomic(
                p,
                legatorocr_engine::tables::html(&found, &title).as_bytes(),
            )?;
            eprintln!("wrote {} ({} table(s))", p.display(), found.len());
        }
    }
    if cli.ocr_cache.is_some() {
        let (h, m) = legatorocr_engine::ocrcache::stats();
        eprintln!("OCR cache: {h} page(s) reused, {m} recognised");
    }
    if cli.explain {
        for l in legatorocr_engine::explain::report() {
            eprintln!("{l}");
        }
    }
    if cli.auto_retry {
        for l in legatorocr_engine::autoretry::report() {
            eprintln!("{l}");
        }
    }
    if cli.certify {
        match &res.pdf {
            Some(pdf) => {
                let (ok, lines) = legatorocr_engine::certify::check(pdf);
                for l in &lines {
                    eprintln!("{l}");
                }
                if !ok {
                    std::process::exit(1);
                }
            }
            None => eprintln!(
                "--certify needs a single --pdf output (not --split-on-blank / --split-on-barcode)"
            ),
        }
    }
    if cli.verify_text {
        match (&res.pdf, &res.text) {
            (Some(pdf), Some(t)) => match legatorocr_engine::textcheck::check(pdf, t) {
                Ok(r) => eprintln!("{}", r.summary().1),
                Err(e) => eprintln!("text layer check: could not read the PDF back ({e})"),
            },
            _ => eprintln!("--verify-text needs --ocr and a single --pdf output"),
        }
    }
    if cli.timings {
        eprint!("{}", legatorocr_engine::profile::report());
    }
    if cli.quality_report {
        let alerts = legatorocr_engine::qa::report();
        if alerts.is_empty() {
            eprintln!("quality report: nothing stands out");
        } else {
            eprintln!("quality report ({} note(s)):", alerts.len());
            for a in alerts {
                eprintln!("  - {a}");
            }
        }
    }
    let save_error = first_err.into_inner().unwrap();
    for (p, e) in &res.failed {
        eprintln!("SKIPPED {}: {e}", p.display());
    }
    if res.skipped_blank > 0 {
        eprintln!("{} blank page(s) skipped", res.skipped_blank);
    }
    if save_images {
        eprintln!(
            "wrote {} page image(s) to {}",
            res.pages,
            cli.out_dir.display()
        );
    }
    for f in legatorocr_engine::figures::unmatched() {
        eprintln!(
            "warning: --figure for page {} was not used: the PDF has no such page (or it is not written with text)",
            f.page
        );
    }
    if let Some(path) = &cli.report {
        let mut v = report_pages.into_inner().unwrap();
        v.sort_by_key(|(k, _)| *k);
        let pages: Vec<_> = v.into_iter().map(|(_, p)| p).collect();
        let (html, flagged) = legatorocr_engine::report::html(&pages);
        write_atomic(path, html.as_bytes())?;
        eprintln!(
            "wrote {} ({} page(s), {} flagged)",
            path.display(),
            pages.len(),
            flagged
        );
    }
    if let Some(path) = &cli.multitiff {
        let mut v = tiff_pages.into_inner().unwrap();
        v.sort_by_key(|(k, _)| *k);
        if v.iter().any(|(_, s)| s.is_none()) {
            bail!("--multitiff needs black & white pages (use --mode bw)");
        }
        let strips: Vec<_> = v.into_iter().filter_map(|(_, s)| s).collect();
        write_atomic(path, &legatorocr_engine::g4::tiff_g4_multi(&strips))?;
        eprintln!("wrote {} ({} page(s))", path.display(), strips.len());
    }
    if res.skipped_duplicates > 0 {
        eprintln!("{} duplicate page(s) skipped", res.skipped_duplicates);
    }
    let mut written: Vec<PathBuf> = Vec::new();
    let saved_images = saved_images.into_inner().unwrap();
    if let Some(r) = legatorocr_engine::redact::report() {
        eprint!("{r}");
    }
    if let (Some(pdf_path), true) = (&cli.pdf, !res.docs.is_empty()) {
        let stem = pdf_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("document")
            .to_string();
        for (i, bytes) in res.docs.iter().enumerate() {
            let name = res.doc_names.get(i).and_then(|n| n.as_deref());
            let p = pdf_path.with_file_name(legatorocr_engine::doc_file_name(&stem, i, name));
            write_atomic(&p, &legatorocr_engine::pdfcrypt::apply(bytes.clone())?)?;
            eprintln!("wrote {}", p.display());
            written.push(p);
        }
        if cli.txt_each {
            eprintln!("--txt-each: not available with one PDF per document (split); use --txt");
        }
    }
    if let (Some(pdf_path), Some(bytes)) = (&cli.pdf, &res.pdf) {
        write_atomic(
            pdf_path,
            &legatorocr_engine::pdfcrypt::apply(bytes.clone())?,
        )?;
        written.push(pdf_path.clone());
        if let (true, Some(t)) = (cli.txt_each, &res.text) {
            let tp = pdf_path.with_extension("txt");
            write_atomic(&tp, t.replace('\x0c', "\n").as_bytes())?;
            eprintln!("wrote {}", tp.display());
            written.push(tp);
        }
        eprintln!(
            "wrote {} ({} page(s){})",
            pdf_path.display(),
            res.pages,
            if cli.ocr {
                format!(", {} OCR words", res.words)
            } else {
                String::new()
            }
        );
    }
    if !res.running_heads.is_empty() {
        let mut shown: Vec<&str> = Vec::new();
        for (_, t) in &res.running_heads {
            if !shown.contains(&t.as_str()) && shown.len() < 3 {
                shown.push(t);
            }
        }
        eprintln!(
            "{} running head/foot/page-number lines left out of the text (e.g. {})",
            res.running_heads.len(),
            shown
                .iter()
                .map(|t| format!("\"{t}\""))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    if let Some(t) = &res.text {
        let wants_ro = ocr_opts
            .lang
            .split('+')
            .any(|l| l.eq_ignore_ascii_case("ron"));
        if wants_ro {
            if let Some(why) = legatorocr_core::text::romanian_sanity(t) {
                eprintln!("warning: {why}");
            }
        }
    }
    if let (Some(p), Some(t)) = (&cli.txt, &res.text) {
        write_atomic(p, t.as_bytes())?;
        eprintln!("wrote {}", p.display());
        written.push(p.clone());
    }
    if let (Some(p), Some(t)) = (&cli.json, &res.json) {
        write_atomic(p, t.as_bytes())?;
        eprintln!("wrote {}", p.display());
        written.push(p.clone());
    }
    if let (Some(p), Some(t)) = (&cli.hocr, &res.hocr) {
        write_atomic(p, t.as_bytes())?;
        eprintln!("wrote {}", p.display());
        written.push(p.clone());
    }
    if let (Some(p), Some(t)) = (&cli.alto, &res.alto) {
        write_atomic(p, t.as_bytes())?;
        eprintln!("wrote {}", p.display());
        written.push(p.clone());
    }
    if let Some(dir) = &cli.page_xml {
        std::fs::create_dir_all(dir)?;
        for (n, x) in res.page_xml.iter().enumerate() {
            let f = dir.join(format!("page_{:04}.xml", n + 1));
            write_atomic(&f, x.as_bytes())?;
            written.push(f);
        }
        eprintln!(
            "wrote {} PAGE XML file(s) to {}",
            res.page_xml.len(),
            dir.display()
        );
    }
    if let Some(p) = &cli.cbz {
        let mut files = saved_images.clone();
        files.sort();
        let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
        for f in &files {
            let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("page");
            entries.push((name.to_string(), std::fs::read(f)?));
        }
        if entries.is_empty() {
            bail!("--cbz: no page image was written");
        }
        let refs: Vec<(&str, &[u8])> = entries
            .iter()
            .map(|(n, d)| (n.as_str(), d.as_slice()))
            .collect();
        write_atomic(p, &legatorocr_engine::zipmini::write(&refs))?;
        eprintln!("wrote {} ({} page(s))", p.display(), entries.len());
        written.push(p.clone());
    }
    if let (Some(p), Some(b)) = (&cli.markdown, &res.docx_blocks) {
        write_atomic(p, legatorocr_engine::markdown::from_blocks(b).as_bytes())?;
        eprintln!("wrote {}", p.display());
        written.push(p.clone());
    }
    if let (Some(p), Some(b)) = (&cli.epub, &res.docx_blocks) {
        let title = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("LegatorOCR");
        let lang = cli.lang.split(['+', ',']).next().unwrap_or("ro");
        let lang = match lang {
            "ron" => "ro",
            "eng" => "en",
            "deu" => "de",
            "fra" => "fr",
            "hun" => "hu",
            "spa" => "es",
            "ita" => "it",
            o => o,
        };
        write_atomic(p, &legatorocr_engine::epub::from_blocks(b, title, lang))?;
        eprintln!("wrote {}", p.display());
        written.push(p.clone());
    }
    if let (Some(p), Some(t)) = (&cli.docx, res.paragraph_text.as_ref().or(res.text.as_ref())) {
        let pages: Vec<String> = t
            .split('\x0c')
            .map(|s| s.trim_start_matches('\n').to_string())
            .collect();
        let title = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("LegatorOCR");
        let bytes = match &res.docx_blocks {
            Some(b) if !b.is_empty() => legatorocr_engine::docx::from_blocks(b, title),
            _ => legatorocr_engine::docx::from_pages(&pages, title),
        };
        write_atomic(p, &bytes)?;
        eprintln!("wrote {}", p.display());
        written.push(p.clone());
    }
    if let Some(p) = &cli.proof_sheet {
        let title = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Proof sheet");
        match legatorocr_engine::proofsheet::finish(title) {
            Some(h) => {
                write_atomic(p, h.as_bytes())?;
                eprintln!("wrote {}", p.display());
                written.push(p.clone());
            }
            None => eprintln!("--proof-sheet needs --ocr: no page was read, nothing written"),
        }
    }
    if let Some(dir) = &cli.vectorize {
        let f = legatorocr_engine::vectorize::finish();
        eprintln!("wrote {} SVG file(s) to {}", f.len(), dir.display());
        written.extend(f);
    }
    if let Some(p) = &cli.verify_pack {
        let title = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Verificare");
        match legatorocr_engine::verifypack::finish(title) {
            Some(h) => {
                write_atomic(p, h.as_bytes())?;
                eprintln!("wrote {}", p.display());
                written.push(p.clone());
            }
            None => eprintln!(
                "--verify-pack: no word under confidence {} (or no --ocr), nothing written",
                cli.verify_conf
            ),
        }
    }
    if cli.article_crops.is_some() {
        let w = legatorocr_engine::articles::finish();
        for (p, t) in &w {
            let t: String = t.chars().take(60).collect();
            eprintln!("article {} : {t}", p.display());
        }
        eprintln!("{} article image(s) written", w.len());
        written.extend(w.into_iter().map(|(p, _)| p));
    }
    if let Some(p) = &cli.passages_jsonl {
        let ps = legatorocr_engine::passages::finish(cli.clean_text);
        let title = cli.passages_title.clone();
        write_atomic(
            p,
            legatorocr_engine::passages::to_jsonl(&ps, title.as_deref()).as_bytes(),
        )?;
        eprintln!("wrote {} ({} passages)", p.display(), ps.len());
        written.push(p.clone());
    }
    if let Some(rules) = &classify_rules {
        let text = res.text.as_deref().unwrap_or("");
        let o = legatorocr_engine::classify::classify(rules, text);
        let name = cli
            .inputs
            .first()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        eprintln!(
            "classified: rules [{}], tags [{}], folder {}",
            o.rules.join(", "),
            o.tags.join(", "),
            o.folder.as_deref().unwrap_or("-")
        );
        if let Some(p) = &cli.classify_out {
            write_atomic(
                p,
                legatorocr_engine::classify::to_json(&name, &o).as_bytes(),
            )?;
            eprintln!("wrote {}", p.display());
            written.push(p.clone());
        }
        if let Some(dir) = &cli.sort_originals {
            let sub = o.folder.as_deref().unwrap_or("_unsorted");
            for f in cli.inputs.iter().filter(|f| f.is_file()) {
                let to = file_into(f, &dir.join(sub), cli.sort_move)?;
                eprintln!("filed {} -> {}", f.display(), to.display());
            }
        }
    }
    if let Some(p) = &cli.collation_report {
        if let Some(r) = legatorocr_engine::collation::finish() {
            write_atomic(p, r.to_text().as_bytes())?;
            eprintln!(
                "wrote {} ({} finding(s){})",
                p.display(),
                r.findings.len(),
                if r.has_problems() {
                    ": pages missing, doubled or out of order, see the file"
                } else {
                    ""
                }
            );
            written.push(p.clone());
        }
    }
    if let Some(p) = &cli.vote_occurrences {
        if let Some((ps, n)) = legatorocr_engine::occurrencevote::finish() {
            write_atomic(
                p,
                legatorocr_engine::occurrencevote::to_text(&ps, n).as_bytes(),
            )?;
            eprintln!(
                "wrote {} ({} proposal(s) from {n} words; guesses, check before use)",
                p.display(),
                ps.len()
            );
            written.push(p.clone());
        }
    }
    if let Some(p) = &cli.doubtful_words {
        if let Some((tsv, n, total)) = legatorocr_engine::doubtful::finish() {
            write_atomic(p, tsv.as_bytes())?;
            eprintln!(
                "wrote {} ({n} doubtful words of {total} judged)",
                p.display()
            );
            written.push(p.clone());
        }
    }
    if let (Some(p), Some(d)) = (&cli.djvu, &res.djvu) {
        write_atomic(p, d)?;
        eprintln!("wrote {}", p.display());
        written.push(p.clone());
    }
    if let (Some(p), Some(b)) = (&cli.tei, &res.docx_blocks) {
        let title = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("LegatorOCR");
        let lang = cli.lang.split('+').next().map(|l| match l {
            "ron" => "ro",
            "eng" => "en",
            "fra" => "fr",
            "deu" => "de",
            "ita" => "it",
            "spa" => "es",
            "hun" => "hu",
            other => other,
        });
        let xml = match &cli.tei_facsimile {
            Some(dir) if !res.tei_facs.is_empty() => {
                let rel = relative_dir(p.parent().unwrap_or(Path::new("")), dir);
                let pages: Vec<legatorocr_engine::tei::FacsPage> = res
                    .tei_facs
                    .iter()
                    .map(|f| legatorocr_engine::tei::FacsPage {
                        image: if rel.is_empty() {
                            f.image.clone()
                        } else {
                            format!("{rel}/{}", f.image)
                        },
                        width: f.width,
                        height: f.height,
                        blocks: f.blocks.clone(),
                    })
                    .collect();
                legatorocr_engine::tei::render_facs(&pages, title, lang, &[])
            }
            _ => legatorocr_engine::tei::render(b, title, lang, &[]),
        };
        write_atomic(p, xml.as_bytes())?;
        eprintln!("wrote {}", p.display());
        written.push(p.clone());
    }
    if let (Some(dir), Some(pr)) = (&cli.archive_package, archive_project.take()) {
        let mut cmd = String::from("legatorocr --project project.lgr --ocr");
        cmd.push_str(&format!(" --lang {}", cli.lang));
        if cli.pdf.is_some() {
            cmd.push_str(&format!(" --pdf new.pdf --pdf-quality {}", cli.pdf_quality));
        }
        cmd.push_str(" --json new_ocr.json");
        let b = legatorocr_engine::reprocess::finish(
            dir,
            pr,
            &written,
            legatorocr_engine::now_unix(),
            &cmd,
        )?;
        eprintln!(
            "archive package: {} ({} files, {} originals)",
            dir.display(),
            b.files,
            b.originals
        );
    }
    if cli.mrz {
        match res.text.as_deref() {
            None => eprintln!("--mrz: no OCR text was produced"),
            Some(t) => {
                let found = legatorocr_engine::mrz::find_with(t, !cli.mrz_no_repair);
                if found.is_empty() {
                    println!("mrz: none found");
                }
                for m in &found {
                    println!(
                        "mrz {}: {} {} {} | number {} | nationality {} | born {} | sex {} | expires {} | {}",
                        m.format, m.doc_type, m.country, m.surname, m.number, m.nationality, m.birth, m.sex, m.expiry,
                        if m.failed.is_empty() { "all check digits agree".to_string() } else { format!("CHECK FAILED: {}", m.failed.join(", ")) }
                    );
                    for r in &m.repairs {
                        println!("mrz {}: repaired {r}", m.format);
                    }
                    for w in &m.warnings {
                        println!("mrz {}: warning {w}", m.format);
                    }
                    if m.name_truncated {
                        println!(
                            "mrz {}: the name field ends in a letter: the name was cut to fit",
                            m.format
                        );
                    }
                }
            }
        }
    }
    if let Some(dest) = &cli.package {
        let password: Option<String> = match &cli.package_password_file {
            None => None,
            Some(f) if f.as_os_str() == "-" => Some(
                std::env::var("LEGATOROCR_PACKAGE_PASSWORD")
                    .context("--package-password-file -: LEGATOROCR_PACKAGE_PASSWORD is not set")?,
            ),
            Some(f) => Some(
                std::fs::read_to_string(f)
                    .with_context(|| format!("{}: cannot read the password file", f.display()))?
                    .lines()
                    .next()
                    .unwrap_or("")
                    .to_string(),
            ),
        };
        let p = legatorocr_engine::package::build_with(
            dest,
            &written,
            legatorocr_engine::now_unix(),
            cli.rights_notice.as_deref().unwrap_or(""),
            password.as_deref(),
        )?;
        eprintln!(
            "package: {} ({} files, {} bytes of content)",
            p.dest.display(),
            p.files,
            p.bytes
        );
    }
    if let (true, Some(pdf_path)) = (cli.checksums, &cli.pdf) {
        let base = pdf_path
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
            .unwrap_or_else(|| std::path::Path::new("."));
        let (inside, outside) = legatorocr_engine::checksums::below(base, &written);
        for f in &outside {
            eprintln!(
                "note: {} is outside {}: not listed in SHA256SUMS.txt",
                f.display(),
                base.display()
            );
        }
        let sums = legatorocr_engine::checksums::render(base, &inside)?;
        let sp = base.join("SHA256SUMS.txt");
        if inside.is_empty() {
            eprintln!("note: nothing to list: SHA256SUMS.txt not written");
        } else {
            // a folder that collects several documents keeps the hashes of the earlier ones
            let merged = match std::fs::read_to_string(&sp) {
                Ok(old) => legatorocr_engine::checksums::merge(&old, &sums),
                Err(_) => sums,
            };
            write_atomic(&sp, merged.as_bytes())?;
            eprintln!(
                "wrote {} ({} file(s) added or updated)",
                sp.display(),
                inside.len()
            );
            // the sums file is itself a file this run wrote
            written.push(sp.clone());
        }
    }
    if let Some(bag) = &cli.bagit {
        let s =
            legatorocr_engine::bagit::write(bag, &written, legatorocr_engine::now_unix(), None)?;
        eprintln!(
            "bag: {} ({} files, {} bytes)",
            bag.display(),
            s.files,
            s.bytes
        );
    }
    if let Some(obj) = &cli.ocfl {
        let id = cli.ocfl_id.clone().unwrap_or_else(|| {
            cli.pdf
                .as_ref()
                .and_then(|p| p.file_name())
                .map_or("legatorocr".into(), |n| {
                    n.to_string_lossy().replace(' ', "_")
                })
        });
        // an OCFL id is a URI
        let id = if id.contains(':') {
            id
        } else {
            format!("urn:legatorocr:{id}")
        };
        let s = legatorocr_engine::ocfl::write(obj, &written, &id, legatorocr_engine::now_unix())?;
        eprintln!(
            "ocfl: {} ({} files, {} bytes)",
            obj.display(),
            s.files,
            s.bytes
        );
    }
    if cli.catalog.is_some() || cli.dublin_core {
        let pdfs: Vec<PathBuf> = written
            .iter()
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")))
            .cloned()
            .collect();
        let rows = legatorocr_engine::catalog::rows(&pdfs, None)?;
        if let Some(c) = &cli.catalog {
            let is_csv = c.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv"));
            let text = if is_csv {
                legatorocr_engine::catalog::csv(&rows)
            } else {
                legatorocr_engine::catalog::html(&rows, "Catalog")
            };
            write_atomic(c, text.as_bytes())?;
            eprintln!("wrote {} ({} file(s))", c.display(), rows.len());
            written.push(c.clone());
        }
        if cli.dublin_core {
            let first = legatorocr_engine::ocr::canonical_lang(&cli.lang);
            let first = first.split('+').next().unwrap_or("").to_string();
            let language = legatorocr_engine::ocr::UI_LANGUAGES
                .iter()
                .find(|(_, t, _)| *t == first)
                .map(|(iso, _, _)| iso.to_string())
                .or_else(|| (!first.is_empty()).then_some(first));
            let m = legatorocr_engine::catalog::Meta {
                author: cli.author.clone(),
                subject: cli.subject.clone(),
                keywords: cli.keywords.clone(),
                rights: cli.rights_notice.clone(),
                language,
            };
            for (r, p) in rows.iter().zip(&pdfs) {
                let f = legatorocr_engine::catalog::write_dublin_core(p, r, &m)?;
                eprintln!("wrote {}", f.display());
                written.push(f);
            }
        }
    }
    if let Some(log) = &cli.audit_log {
        let o = legatorocr_engine::audit::Options {
            retain_until: cli.retain_until.clone(),
            legal_hold: cli.legal_hold,
            note: String::new(),
        };
        // every file this run wrote, page images and the sums file included
        let mut logged = written.clone();
        logged.extend(saved_images.iter().cloned());
        let text = legatorocr_engine::audit::render(
            concat!("LegatorOCR ", env!("CARGO_PKG_VERSION")),
            &cli.inputs,
            &logged,
            legatorocr_engine::now_unix(),
            &o,
        )?;
        legatorocr_engine::audit::append(log, &text)?;
        eprintln!(
            "audit log: {} record(s) appended to {}",
            logged.len(),
            log.display()
        );
    }
    if let Some(e) = save_error {
        legatorocr_engine::archive::cleanup();
        bail!("saving page image failed (the PDF and text outputs above were written): {e}");
    }
    if !res.failed.is_empty() {
        eprintln!("{} input(s) could not be processed", res.failed.len());
        legatorocr_engine::archive::cleanup();
        std::process::exit(2);
    }
    Ok(())
}

fn run_search(cli: &Cli, query: &str) -> Result<()> {
    if cli.inputs.is_empty() {
        bail!("--search needs at least one file or folder to look in");
    }
    let o = legatorocr_engine::search::SearchOptions {
        regex: cli.search_regex || cli.search_preset.is_some(),
        exact: cli.search_exact,
        max_hits: cli.search_max,
        query: cli.search_query,
        old_orthography: cli.search_old_orthography,
    };
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    let mut write_err = None;
    let s = legatorocr_engine::search::search(&cli.inputs, query, &o, &mut |h| {
        use std::io::Write;
        let page = h.page.map(|p| format!(" p.{p}")).unwrap_or_default();
        if let Err(e) = writeln!(out, "{}{page}:{}: {}", h.source, h.line, h.text) {
            write_err.get_or_insert(e);
        }
    })?;
    use std::io::Write;
    let _ = out.flush();
    if let Some(e) = write_err {
        if e.kind() != std::io::ErrorKind::BrokenPipe {
            return Err(e.into());
        }
    }
    eprintln!(
        "{} hit(s) in {} file(s){}",
        s.hits,
        s.files,
        if s.truncated {
            " (stopped at the limit)"
        } else {
            ""
        }
    );
    if s.image_only_pdfs > 0 {
        eprintln!(
            "{} PDF(s) are scans without a text layer: run them through LegatorOCR with --ocr first",
            s.image_only_pdfs
        );
    }
    if s.unreadable > 0 {
        eprintln!("{} file(s) could not be read", s.unreadable);
    }
    if s.hits == 0 {
        legatorocr_engine::archive::cleanup();
        // 1: looked everywhere, nothing there; 2: nothing found, but some files were not read
        std::process::exit(if s.unreadable > 0 { 2 } else { 1 });
    }
    Ok(())
}

fn parse_align(s: &str) -> Result<(HAlign, VAlign)> {
    let (mut h, mut v) = (HAlign::Center, VAlign::Center);
    for part in s.to_ascii_lowercase().split('-') {
        match part {
            "center" | "centre" => {}
            "left" => h = HAlign::Left,
            "right" => h = HAlign::Right,
            "top" => v = VAlign::Top,
            "bottom" => v = VAlign::Bottom,
            _ => bail!("--align: '{s}' is not valid (e.g. center, top-left, bottom-right)"),
        }
    }
    Ok((h, v))
}

/// `--install-modules`: print (or, with `--yes`, run) the commands that install the optional
/// helpers, then show the doctor report again.
fn install_modules(list: &str, yes: bool, manager: Option<&str>, tesseract: &Path) -> Result<()> {
    use legatorocr_engine::install as inst;
    let manager = match manager {
        Some(n) => inst::Manager::parse(n).with_context(|| {
            format!("unknown package manager '{n}' (apt, dnf, pacman, brew, winget)")
        })?,
        None => inst::detect().context(
            "no supported package manager found (apt, dnf, pacman, brew, winget); \
             name one with --package-manager, or install the helpers by hand: see --doctor",
        )?,
    };
    let modules = match inst::parse_modules(list)? {
        Some(m) => m,
        None => inst::missing_modules(&legatorocr_engine::doctor::run(tesseract)),
    };
    if modules.is_empty() {
        println!("Nothing to install: every optional helper is already present.");
        return Ok(());
    }
    let steps = inst::plan(&modules, manager);
    let sudo = inst::needs_sudo();
    println!(
        "Modules: {}  (package manager: {})",
        modules
            .iter()
            .map(|m| m.name())
            .collect::<Vec<_>>()
            .join(", "),
        manager.name()
    );
    if !yes {
        for s in &steps {
            println!("  {}", s.display(sudo));
        }
        println!("Nothing was run. Add --yes to run these commands.");
        return Ok(());
    }
    let outcomes = inst::run(&steps, &mut |c| println!("\n$ {c}"));
    println!();
    for o in &outcomes {
        println!(
            "[{}] {}  ({})",
            if o.ok { "ok    " } else { "FAILED" },
            o.command,
            o.detail
        );
    }
    let failed = outcomes.iter().filter(|o| !o.ok).count();
    println!("\nAfter the install:");
    print!(
        "{}",
        legatorocr_engine::doctor::render(&legatorocr_engine::doctor::run(tesseract))
    );
    if failed > 0 {
        eprintln!("{failed} command(s) failed; the others were still run. A failed package name is usually a distribution that names it differently.");
        std::process::exit(1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colliding_stems_get_unique_names() {
        let v = output_stems(&["a/001.png".into(), "b/001.PNG".into(), "b/002.png".into()]);
        assert_eq!(v, ["001_0001", "001_0002", "002"]);
    }

    #[test]
    fn page_sizes() {
        assert_eq!(parse_page_size("A5").unwrap(), (148.0, 210.0));
        assert_eq!(parse_page_size("100x150").unwrap(), (100.0, 150.0));
        for bad in ["0x0", "100000x100000", "nanx5", "5", "axb"] {
            assert!(parse_page_size(bad).is_err(), "{bad}");
        }
    }
}

/// `--optimize` 2 and 3: lower the JPEG quality, the hybrid background resolution and (level 3)
/// the page resolution to these limits. A lossless setting (`--pdf-quality 0`) and any value
/// already below the limit are left alone.
fn apply_optimize_caps(cli: &mut Cli, quality: u8, hybrid_dpi: u32, page_dpi: Option<u32>) {
    if cli.pdf_quality > quality {
        cli.pdf_quality = quality;
    }
    cli.hybrid_dpi = cli.hybrid_dpi.min(hybrid_dpi);
    if let Some(cap) = page_dpi {
        cli.output_dpi = Some(cli.output_dpi.map_or(cap, |d| d.min(cap)));
    }
}

#[cfg(test)]
mod optimize_tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn optimize_levels_only_lower_things() {
        // the option struct is large: parse it on a thread with a roomy stack, as `main` does
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(optimize_levels_only_lower_things_body)
            .unwrap()
            .join()
            .unwrap();
    }

    fn optimize_levels_only_lower_things_body() {
        let mut c = Cli::parse_from([
            "legatorocr",
            "x.png",
            "--optimize",
            "3",
            "--hybrid-dpi",
            "60",
        ]);
        apply_optimize_caps(&mut c, 50, 72, Some(200));
        assert_eq!(
            (c.pdf_quality, c.hybrid_dpi, c.output_dpi),
            (50, 60, Some(200))
        );
        let mut c = Cli::parse_from([
            "legatorocr",
            "x.png",
            "--pdf-quality",
            "0",
            "--output-dpi",
            "150",
        ]);
        apply_optimize_caps(&mut c, 70, 100, None);
        assert_eq!(
            (c.pdf_quality, c.hybrid_dpi, c.output_dpi),
            (0, 100, Some(150))
        );
        assert!(Cli::try_parse_from(["legatorocr", "x.png", "--optimize", "4"]).is_err());
    }
}

/// Copy `file` into `dir` (created) without overwriting: `name.pdf`, `name-2.pdf`, … With
/// `remove_original` the source is deleted once the copy has the same size.
fn file_into(
    file: &std::path::Path,
    dir: &std::path::Path,
    remove_original: bool,
) -> Result<PathBuf> {
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let ext = file.extension().and_then(|s| s.to_str());
    let mut to = dir.join(file.file_name().context("no file name")?);
    let mut n = 1;
    while to.exists() {
        n += 1;
        to = dir.join(match ext {
            Some(e) => format!("{stem}-{n}.{e}"),
            None => format!("{stem}-{n}"),
        });
    }
    std::fs::copy(file, &to).with_context(|| format!("cannot copy to {}", to.display()))?;
    if remove_original {
        if std::fs::metadata(file)?.len() == std::fs::metadata(&to)?.len() {
            std::fs::remove_file(file)
                .with_context(|| format!("copied, but cannot remove {}", file.display()))?;
        } else {
            bail!(
                "the copy {} differs in size; the original was kept",
                to.display()
            );
        }
    }
    Ok(to)
}

#[cfg(test)]
mod file_into_tests {
    use super::*;

    #[test]
    fn files_are_copied_without_overwriting_and_moved_only_when_asked() {
        let d = std::env::temp_dir().join(format!("lgr-fi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let src = d.join("a.pdf");
        std::fs::write(&src, b"hello").unwrap();
        let t1 = file_into(&src, &d.join("out/F"), false).unwrap();
        let t2 = file_into(&src, &d.join("out/F"), false).unwrap();
        assert_eq!(t1.file_name().unwrap(), "a.pdf");
        assert_eq!(t2.file_name().unwrap(), "a-2.pdf");
        assert!(src.exists());
        let t3 = file_into(&src, &d.join("out/F"), true).unwrap();
        assert_eq!(t3.file_name().unwrap(), "a-3.pdf");
        assert!(!src.exists());
        assert_eq!(std::fs::read(&t3).unwrap(), b"hello");
        let _ = std::fs::remove_dir_all(&d);
    }
}
