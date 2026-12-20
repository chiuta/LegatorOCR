//! Simple mode: what the person chooses (kind of document, file formats, language) and what each
//! choice means for the engine. Pure data and rules, no window code, so it can be tested.

use crate::settings::UiSettings;
use legatorocr_engine::project::{Project, HEADER};
use legatorocr_engine::retext::Format as TextFormat;
use std::path::{Path, PathBuf};

/// What kind of paper the pages came from. Each kind starts from the settings that suit it; the
/// presets are starting points taken from the engine's own profiles, not measured on real samples.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum DocType {
    /// Letters, reports, articles, contracts: one page per scan.
    Printed,
    /// Books and magazines scanned or photographed two pages at a time.
    Book,
    Newspaper,
    /// Tables, forms, invoices, statements.
    Form,
    /// Yellowed, stained or faint prints.
    Old,
    /// Pages photographed with a phone.
    Photo,
}

impl DocType {
    pub const ALL: [DocType; 6] = [
        DocType::Printed,
        DocType::Book,
        DocType::Newspaper,
        DocType::Form,
        DocType::Old,
        DocType::Photo,
    ];

    pub fn id(self) -> &'static str {
        match self {
            DocType::Printed => "printed",
            DocType::Book => "book",
            DocType::Newspaper => "newspaper",
            DocType::Form => "form",
            DocType::Old => "old",
            DocType::Photo => "photo",
        }
    }

    pub fn from_id(s: &str) -> Option<DocType> {
        DocType::ALL.into_iter().find(|t| t.id() == s)
    }

    /// Key of the name in the text table; the one-line explanation is the same key + `_hint`.
    pub fn name_key(self) -> &'static str {
        match self {
            DocType::Printed => "simple.type.printed",
            DocType::Book => "simple.type.book",
            DocType::Newspaper => "simple.type.newspaper",
            DocType::Form => "simple.type.form",
            DocType::Old => "simple.type.old",
            DocType::Photo => "simple.type.photo",
        }
    }

    pub fn hint_key(self) -> &'static str {
        match self {
            DocType::Printed => "simple.type.printed_hint",
            DocType::Book => "simple.type.book_hint",
            DocType::Newspaper => "simple.type.newspaper_hint",
            DocType::Form => "simple.type.form_hint",
            DocType::Old => "simple.type.old_hint",
            DocType::Photo => "simple.type.photo_hint",
        }
    }

    /// The settings of a project file (`key = value` lines, as the engine's profiles).
    fn body(self) -> &'static str {
        match self {
            DocType::Printed => "mode = mixed\nthreshold = auto\nauto_levels = true\nsplit = off\n",
            DocType::Book => {
                "mode = mixed\nthreshold = auto\nauto_levels = true\nsplit = auto\ndewarp = true\nfold_shadow = true\npunch_holes = true\n"
            }
            DocType::Newspaper => {
                "mode = bw\nthreshold = wolf\ndewarp = true\ndespeckle_strength = 1.6\nauto_levels = true\nsplit = off\n"
            }
            DocType::Form => {
                "mode = bw\nthreshold = auto\nauto_levels = true\ndespeckle = true\nsplit = off\n"
            }
            DocType::Old => {
                "mode = mixed\nthreshold = wolf\nnormalize = true\nshow_through = true\ndespeckle_strength = 1.6\nauto_levels = true\nsplit = off\n"
            }
            DocType::Photo => {
                "mode = color\nnormalize = true\nauto_levels = true\nperspective = true\ntrim_background = true\nsplit = off\nmax_skew = 15\nfingers = true\nsharpen = 0.5\n"
            }
        }
    }

    /// Put this kind's settings on `s` (everything that is not about OCR or the PDF is replaced).
    pub fn apply(self, s: &mut UiSettings) {
        let text = format!("{HEADER}\n{}", self.body());
        if let Ok(p) = Project::parse(&text, None) {
            s.apply_project(&p);
        }
    }

    /// The formats offered first when the person has not ticked any yet.
    pub fn suggested(self) -> &'static [OutFormat] {
        match self {
            DocType::Form => &[OutFormat::Xlsx, OutFormat::Docx],
            DocType::Book => &[OutFormat::Docx, OutFormat::Pdf],
            _ => &[OutFormat::Docx],
        }
    }
}

/// A file the person can ask for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum OutFormat {
    Docx,
    Pdf,
    Txt,
    Odt,
    Xlsx,
    Epub,
    Html,
    Markdown,
}

impl OutFormat {
    pub const ALL: [OutFormat; 8] = [
        OutFormat::Docx,
        OutFormat::Pdf,
        OutFormat::Txt,
        OutFormat::Odt,
        OutFormat::Xlsx,
        OutFormat::Epub,
        OutFormat::Html,
        OutFormat::Markdown,
    ];
    /// Shown at once; the others sit behind "More formats".
    pub const COMMON: usize = 6;

    pub fn ext(self) -> &'static str {
        match self {
            OutFormat::Pdf => "pdf",
            f => f.text().map_or("", |t| t.ext()),
        }
    }

    /// The format when it is made from words alone (everything but the PDF).
    pub fn text(self) -> Option<TextFormat> {
        Some(match self {
            OutFormat::Docx => TextFormat::Docx,
            OutFormat::Odt => TextFormat::Odt,
            OutFormat::Txt => TextFormat::Txt,
            OutFormat::Markdown => TextFormat::Markdown,
            OutFormat::Html => TextFormat::Html,
            OutFormat::Epub => TextFormat::Epub,
            OutFormat::Xlsx => TextFormat::Xlsx,
            OutFormat::Pdf => return None,
        })
    }

    pub fn from_id(s: &str) -> Option<OutFormat> {
        OutFormat::ALL.into_iter().find(|f| f.ext() == s)
    }

    pub fn name_key(self) -> &'static str {
        match self {
            OutFormat::Docx => "simple.fmt.docx",
            OutFormat::Pdf => "simple.fmt.pdf",
            OutFormat::Txt => "simple.fmt.txt",
            OutFormat::Odt => "simple.fmt.odt",
            OutFormat::Xlsx => "simple.fmt.xlsx",
            OutFormat::Epub => "simple.fmt.epub",
            OutFormat::Html => "simple.fmt.html",
            OutFormat::Markdown => "simple.fmt.md",
        }
    }

    pub fn hint_key(self) -> &'static str {
        match self {
            OutFormat::Docx => "simple.fmt.docx_hint",
            OutFormat::Pdf => "simple.fmt.pdf_hint",
            OutFormat::Txt => "simple.fmt.txt_hint",
            OutFormat::Odt => "simple.fmt.odt_hint",
            OutFormat::Xlsx => "simple.fmt.xlsx_hint",
            OutFormat::Epub => "simple.fmt.epub_hint",
            OutFormat::Html => "simple.fmt.html_hint",
            OutFormat::Markdown => "simple.fmt.md_hint",
        }
    }
}

/// The language the pages are read in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LangChoice {
    /// Romanian, English or French, chosen for every page by how well each reads it.
    Auto,
    Ro,
    En,
    Fr,
    /// Several languages on the same page.
    RoEn,
    RoFr,
    EnFr,
}

impl LangChoice {
    pub const ALL: [LangChoice; 7] = [
        LangChoice::Auto,
        LangChoice::Ro,
        LangChoice::En,
        LangChoice::Fr,
        LangChoice::RoEn,
        LangChoice::RoFr,
        LangChoice::EnFr,
    ];

    pub fn id(self) -> &'static str {
        match self {
            LangChoice::Auto => "auto",
            LangChoice::Ro => "ro",
            LangChoice::En => "en",
            LangChoice::Fr => "fr",
            LangChoice::RoEn => "ro+en",
            LangChoice::RoFr => "ro+fr",
            LangChoice::EnFr => "en+fr",
        }
    }

    pub fn from_id(s: &str) -> Option<LangChoice> {
        LangChoice::ALL.into_iter().find(|l| l.id() == s)
    }

    pub fn name_key(self) -> &'static str {
        match self {
            LangChoice::Auto => "simple.lang.auto",
            LangChoice::Ro => "simple.lang.ro",
            LangChoice::En => "simple.lang.en",
            LangChoice::Fr => "simple.lang.fr",
            LangChoice::RoEn => "simple.lang.ro_en",
            LangChoice::RoFr => "simple.lang.ro_fr",
            LangChoice::EnFr => "simple.lang.en_fr",
        }
    }

    /// The OCR language string (`ron+eng`). With `Auto` it is the base the candidates replace.
    pub fn ocr_lang(self) -> &'static str {
        match self {
            LangChoice::Auto | LangChoice::Ro => "ron",
            LangChoice::En => "eng",
            LangChoice::Fr => "fra",
            LangChoice::RoEn => "ron+eng",
            LangChoice::RoFr => "ron+fra",
            LangChoice::EnFr => "eng+fra",
        }
    }

    /// Languages tried on every page with `Auto`.
    pub fn candidates(self) -> Option<Vec<String>> {
        (self == LangChoice::Auto).then(|| vec!["ron".into(), "eng".into(), "fra".into()])
    }
}

/// What is kept between runs (in the user's settings file).
#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    /// The window starts in Simple mode.
    pub simple: bool,
    pub doc_type: DocType,
    pub formats: Vec<OutFormat>,
    /// The person ticked or cleared a format themself: stop suggesting formats for the kind.
    pub formats_touched: bool,
    pub lang: LangChoice,
    /// Read every line three times (slower; the built-in engine only).
    pub careful: bool,
    /// `None` = next to the pages that were read.
    pub out_dir: Option<PathBuf>,
    pub pdfa: bool,
    /// Romanian text in today's spelling (sînt → sunt).
    pub modern_ro: bool,
    pub high_contrast: bool,
    pub reduce_motion: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            simple: true,
            doc_type: DocType::Printed,
            formats: vec![OutFormat::Docx],
            formats_touched: false,
            lang: LangChoice::Auto,
            careful: false,
            out_dir: None,
            pdfa: false,
            modern_ro: false,
            high_contrast: false,
            reduce_motion: false,
        }
    }
}

impl Prefs {
    /// Key/value pairs for the settings file.
    pub fn to_pairs(&self) -> Vec<(String, String)> {
        let b = |v: bool| if v { "1" } else { "0" }.to_string();
        let mut v = vec![
            ("simple_mode".to_string(), b(self.simple)),
            ("simple_type".to_string(), self.doc_type.id().to_string()),
            (
                "simple_formats".to_string(),
                self.formats
                    .iter()
                    .map(|f| f.ext())
                    .collect::<Vec<_>>()
                    .join(","),
            ),
            (
                "simple_formats_touched".to_string(),
                b(self.formats_touched),
            ),
            ("simple_lang".to_string(), self.lang.id().to_string()),
            ("simple_careful".to_string(), b(self.careful)),
            ("simple_pdfa".to_string(), b(self.pdfa)),
            ("simple_modern_ro".to_string(), b(self.modern_ro)),
            ("contrast".to_string(), b(self.high_contrast)),
            ("reduce_motion".to_string(), b(self.reduce_motion)),
        ];
        if let Some(d) = &self.out_dir {
            v.push((
                "simple_outdir".to_string(),
                d.to_string_lossy().into_owned(),
            ));
        }
        v
    }

    /// Read what `to_pairs` wrote. Anything missing or unreadable keeps its default.
    pub fn from_get(get: impl Fn(&str) -> Option<String>) -> Prefs {
        let mut p = Prefs::default();
        let flag = |k: &str, d: bool| {
            get(k).map_or(d, |v| matches!(v.as_str(), "1" | "true" | "yes" | "on"))
        };
        p.simple = flag("simple_mode", p.simple);
        if let Some(t) = get("simple_type").and_then(|v| DocType::from_id(&v)) {
            p.doc_type = t;
        }
        if let Some(v) = get("simple_formats") {
            let mut f: Vec<OutFormat> = v
                .split(',')
                .filter_map(|s| OutFormat::from_id(s.trim()))
                .collect();
            f.sort();
            f.dedup();
            p.formats = f;
        }
        p.formats_touched = flag("simple_formats_touched", p.formats_touched);
        if let Some(l) = get("simple_lang").and_then(|v| LangChoice::from_id(&v)) {
            p.lang = l;
        }
        p.careful = flag("simple_careful", p.careful);
        p.pdfa = flag("simple_pdfa", p.pdfa);
        p.modern_ro = flag("simple_modern_ro", p.modern_ro);
        p.high_contrast = flag("contrast", p.high_contrast);
        p.reduce_motion = flag("reduce_motion", p.reduce_motion);
        p.out_dir = get("simple_outdir")
            .filter(|v| !v.is_empty() && !v.chars().any(char::is_control))
            .map(PathBuf::from);
        p
    }

    pub fn has(&self, f: OutFormat) -> bool {
        self.formats.contains(&f)
    }

    /// Tick or clear one format; the list stays in the order of [`OutFormat::ALL`].
    pub fn set_format(&mut self, f: OutFormat, on: bool) {
        self.formats.retain(|x| *x != f);
        if on {
            self.formats.push(f);
            self.formats.sort();
        }
        self.formats_touched = true;
    }

    /// Choose the kind of document; formats follow it until the person picks their own.
    pub fn set_type(&mut self, t: DocType) {
        self.doc_type = t;
        if !self.formats_touched {
            self.formats = t.suggested().to_vec();
            self.formats.sort();
        }
    }
}

/// A file name for people and every file system: no path separators or characters Windows
/// refuses, no leading/trailing dots or spaces, at most 80 characters.
pub fn clean_name(s: &str) -> String {
    let mut o: String = s
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    o = o
        .trim_matches(|c: char| c == '.' || c.is_whitespace())
        .to_string();
    if o.chars().count() > 80 {
        o = o
            .chars()
            .take(80)
            .collect::<String>()
            .trim_end()
            .to_string();
    }
    // nothing but punctuation (or nothing at all) names no one
    if o.chars().any(char::is_alphanumeric) {
        o
    } else {
        "LegatorOCR".to_string()
    }
}

/// The name the results are saved under: the file's name for one file, else the folder's. Pages
/// taken out of an archive sit in a private folder with a made-up name, so they get the program's.
pub fn output_stem(inputs: &[PathBuf]) -> String {
    let bases: Vec<PathBuf> = inputs
        .iter()
        .map(|p| legatorocr_engine::files::split_frame(p).0)
        .collect();
    let Some(first) = bases.first() else {
        return clean_name("");
    };
    if first.starts_with(legatorocr_engine::archive::work_dir()) {
        return clean_name("");
    }
    let stem = if bases.iter().all(|b| b == first) {
        first.file_stem()
    } else {
        first.parent().and_then(|d| d.file_name())
    };
    clean_name(
        &stem
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
    )
}

/// Where results go when the person did not choose: next to the first page, unless that is the
/// private folder an archive was unpacked into (or cannot be written), then the home folder.
pub fn default_out_dir(inputs: &[PathBuf]) -> PathBuf {
    let home = || {
        std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
    };
    let Some(first) = inputs.first() else {
        return home();
    };
    let dir = legatorocr_engine::files::split_frame(first)
        .0
        .parent()
        .map(Path::to_path_buf);
    match dir {
        Some(d) if d.is_dir() && !d.starts_with(legatorocr_engine::archive::work_dir()) => d,
        _ => home(),
    }
}

/// A name that no file with any of these extensions has yet: `stem`, else `stem (2)`, `stem (3)` …
/// Nothing the person already has is ever replaced.
pub fn free_stem(dir: &Path, stem: &str, exts: &[&str]) -> String {
    let taken = |s: &str| exts.iter().any(|e| dir.join(format!("{s}.{e}")).exists());
    if !taken(stem) {
        return stem.to_string();
    }
    (2..10_000)
        .map(|n| format!("{stem} ({n})"))
        .find(|s| !taken(s))
        .unwrap_or_else(|| format!("{stem} (copy)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("legatorocr-simple-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn ids_are_unique_and_round_trip() {
        for t in DocType::ALL {
            assert_eq!(DocType::from_id(t.id()), Some(t));
        }
        for f in OutFormat::ALL {
            assert_eq!(OutFormat::from_id(f.ext()), Some(f));
        }
        for l in LangChoice::ALL {
            assert_eq!(LangChoice::from_id(l.id()), Some(l));
            assert!(legatorocr_engine::ocr::valid_lang(l.ocr_lang()));
        }
        assert_eq!(OutFormat::Pdf.text(), None);
        assert_eq!(OutFormat::Markdown.ext(), "md");
        assert!(OutFormat::COMMON < OutFormat::ALL.len());
    }

    /// A key the engine does not know is ignored without a word, so check that each line of each
    /// preset comes back from the parsed settings with the same value.
    #[test]
    fn every_preset_line_is_understood_by_the_engine() {
        for t in DocType::ALL {
            let text = format!("{HEADER}\n{}", t.body());
            let p = Project::parse(&text, None).unwrap_or_else(|e| panic!("{t:?}: {e}"));
            let back = legatorocr_engine::project::settings_to_pairs(&p.settings);
            for line in t.body().lines().filter(|l| !l.trim().is_empty()) {
                let (k, v) = line.split_once('=').expect("key = value");
                let (k, v) = (k.trim(), v.trim());
                let got = back
                    .iter()
                    .find(|(bk, _)| *bk == k)
                    .unwrap_or_else(|| panic!("{t:?}: the engine does not know the key `{k}`"));
                let same = got.1 == v
                    || matches!((got.1.parse::<f32>(), v.parse::<f32>()), (Ok(a), Ok(b)) if (a - b).abs() < 1e-6);
                assert!(same, "{t:?}: `{k} = {v}` came back as `{}`", got.1);
            }
        }
    }

    #[test]
    fn every_kind_of_document_gives_valid_settings() {
        for t in DocType::ALL {
            let mut s = UiSettings::default();
            let before = s.clone();
            t.apply(&mut s);
            assert_ne!(
                format!("{s:?}"),
                format!("{before:?}"),
                "{t:?} changed nothing (does its project text parse?)"
            );
        }
        let mut s = UiSettings::default();
        DocType::Book.apply(&mut s);
        assert!(s.dewarp);
        assert!(matches!(s.split, crate::settings::SplitChoice::Auto));
        let mut s = UiSettings::default();
        DocType::Printed.apply(&mut s);
        assert!(matches!(s.split, crate::settings::SplitChoice::Off));
        let mut s = UiSettings::default();
        DocType::Photo.apply(&mut s);
        assert!(s.perspective && s.fingers);
        assert!(matches!(s.mode, crate::settings::ModeChoice::Color));
    }

    #[test]
    fn formats_follow_the_kind_until_the_person_chooses() {
        let mut p = Prefs::default();
        p.set_type(DocType::Form);
        assert_eq!(p.formats, vec![OutFormat::Docx, OutFormat::Xlsx]);
        p.set_format(OutFormat::Pdf, true);
        p.set_type(DocType::Printed);
        assert!(
            p.has(OutFormat::Pdf) && p.has(OutFormat::Xlsx),
            "own choice kept"
        );
        p.set_format(OutFormat::Pdf, false);
        assert!(!p.has(OutFormat::Pdf));
        p.set_format(OutFormat::Txt, true);
        p.set_format(OutFormat::Txt, true);
        assert_eq!(
            p.formats.iter().filter(|f| **f == OutFormat::Txt).count(),
            1
        );
    }

    #[test]
    fn preferences_survive_the_settings_file() {
        let mut p = Prefs {
            simple: false,
            ..Prefs::default()
        };
        p.set_type(DocType::Newspaper);
        p.set_format(OutFormat::Epub, true);
        p.lang = LangChoice::RoFr;
        p.careful = true;
        p.pdfa = true;
        p.modern_ro = true;
        p.high_contrast = true;
        p.out_dir = Some(PathBuf::from("/tmp/ieșire cu spații"));
        let pairs = p.to_pairs();
        let back = Prefs::from_get(|k| pairs.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone()));
        assert_eq!(back, p);
        // nothing stored: the defaults, which start in Simple mode with a Word file
        let d = Prefs::from_get(|_| None);
        assert!(d.simple && d.formats == vec![OutFormat::Docx]);
        // damaged values fall back one by one
        let d = Prefs::from_get(|k| match k {
            "simple_type" => Some("nonsense".into()),
            "simple_formats" => Some("docx,zzz,docx,pdf".into()),
            "simple_lang" => Some("klingon".into()),
            "simple_outdir" => Some("a\u{7}b".into()),
            _ => None,
        });
        assert_eq!(d.doc_type, DocType::Printed);
        assert_eq!(d.formats, vec![OutFormat::Docx, OutFormat::Pdf]);
        assert_eq!(d.lang, LangChoice::Auto);
        assert_eq!(d.out_dir, None);
    }

    #[test]
    fn names_are_safe_everywhere() {
        assert_eq!(clean_name("a/b\\c:d*e?"), "a_b_c_d_e_");
        assert_eq!(clean_name("  ..raport.. "), "raport");
        assert_eq!(clean_name(""), "LegatorOCR");
        assert_eq!(clean_name("\u{0}"), "LegatorOCR");
        assert_eq!(clean_name(&"ă".repeat(200)).chars().count(), 80);
    }

    #[test]
    fn the_name_comes_from_the_file_or_the_folder() {
        let d = tmp("stem");
        let pdf = d.join("Raport 2026.pdf");
        std::fs::write(&pdf, b"x").unwrap();
        let page = |n: u32| PathBuf::from(format!("{}#{n}", pdf.display()));
        assert_eq!(output_stem(&[page(3), page(4)]), "Raport 2026");
        let sub = d.join("Scanări");
        std::fs::create_dir_all(&sub).unwrap();
        let (a, b) = (sub.join("001.png"), sub.join("002.png"));
        std::fs::write(&a, b"x").unwrap();
        std::fs::write(&b, b"x").unwrap();
        assert_eq!(output_stem(&[a.clone(), b]), "Scanări");
        assert_eq!(output_stem(&[a]), "001");
        assert_eq!(output_stem(&[]), "LegatorOCR");
        let inside = legatorocr_engine::archive::work_dir()
            .join("x")
            .join("p.png");
        assert_eq!(output_stem(&[inside]), "LegatorOCR");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn nothing_that_exists_is_replaced() {
        let d = tmp("free");
        assert_eq!(free_stem(&d, "Raport", &["docx", "pdf"]), "Raport");
        std::fs::write(d.join("Raport.pdf"), b"x").unwrap();
        assert_eq!(free_stem(&d, "Raport", &["docx", "pdf"]), "Raport (2)");
        assert_eq!(free_stem(&d, "Raport", &["docx"]), "Raport");
        std::fs::write(d.join("Raport (2).docx"), b"x").unwrap();
        assert_eq!(free_stem(&d, "Raport", &["docx", "pdf"]), "Raport (3)");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn results_go_next_to_the_pages() {
        let d = tmp("outdir");
        let f = d.join("scan.png");
        std::fs::write(&f, b"x").unwrap();
        assert_eq!(default_out_dir(&[f]), d);
        let _ = std::fs::remove_dir_all(&d);
        assert!(default_out_dir(&[]).is_absolute());
    }
}
