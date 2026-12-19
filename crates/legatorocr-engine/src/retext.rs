//! Text outputs from recognised words, and the same outputs again after a hand correction.
//!
//! The window's Simple mode reads the pages once. Every page then leaves its words as a
//! [`PageText`]; the Word, OpenDocument, EPUB, HTML, Markdown, plain-text and Excel files are made
//! from them here. When somebody fixes a page, the corrected text is aligned with the words **as
//! first recognised** ([`apply_text`]), so editing twice never compounds an earlier guess, and
//! the files are written again without reading a picture again. Layout (paragraphs, headings,
//! tables, columns) comes from where the words stand on the page, not from the text typed in the
//! editor: a correction changes words, not the structure.
use crate::corrections::{self, Counts};
use crate::docx::{self, Block};
use crate::{epub, markdown, odt, tables};
use legatorocr_core::Word;

/// One page as OCR read it: the words with their boxes and the size of the page they sit on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageText {
    pub words: Vec<Word>,
    /// Pixels of the processed page the boxes refer to.
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
    /// Where the page came from: the index of the sheet in the job and, for a sheet cut into two
    /// pages, which half (0 left, 1 right). Lets a caller match the page with the picture it saved.
    pub sheet: usize,
    pub split: Option<u8>,
}

/// The files that can be made from words alone (a PDF needs the page pictures too).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Format {
    Docx,
    Odt,
    Txt,
    Markdown,
    Html,
    Epub,
    Xlsx,
}

impl Format {
    pub const ALL: [Format; 7] = [
        Format::Docx,
        Format::Odt,
        Format::Txt,
        Format::Markdown,
        Format::Html,
        Format::Epub,
        Format::Xlsx,
    ];

    /// File name extension, also the stable id used in settings files.
    pub fn ext(self) -> &'static str {
        match self {
            Format::Docx => "docx",
            Format::Odt => "odt",
            Format::Txt => "txt",
            Format::Markdown => "md",
            Format::Html => "html",
            Format::Epub => "epub",
            Format::Xlsx => "xlsx",
        }
    }

    pub fn from_ext(s: &str) -> Option<Format> {
        Format::ALL.into_iter().find(|f| f.ext() == s)
    }
}

/// `ron`, `eng+fra`, `fr` … → the BCP 47 tag of the first language (`ro`, `en`, `fr`).
pub fn bcp47(ocr_lang: &str) -> &str {
    let first = ocr_lang.split(['+', ',']).next().unwrap_or("").trim();
    match first {
        "ron" => "ro",
        "eng" => "en",
        "deu" => "de",
        "fra" => "fr",
        "hun" => "hu",
        "spa" => "es",
        "ita" => "it",
        "por" => "pt",
        "" => "ro",
        o => o,
    }
}

/// The page's text as the proof window shows it: words in the order the engine produced them,
/// one line per recognised line. This is the text a person corrects.
pub fn page_text(p: &PageText) -> String {
    legatorocr_ocr::words_to_text(&p.words)
}

/// Align a corrected page text with the words as first recognised. Pure: `orig` is not changed,
/// so the same text always gives the same page.
pub fn apply_text(orig: &PageText, text: &str) -> (PageText, Counts) {
    let (words, c) = corrections::align(orig.words.clone(), text);
    (
        PageText {
            words,
            ..orig.clone()
        },
        c,
    )
}

/// Paragraphs, headings, tables and columns of one page, found from the word positions.
pub fn page_blocks(p: &PageText) -> Vec<Block> {
    docx::blocks_with_tables(&p.words, &[])
        .into_iter()
        .map(|g| g.block)
        .collect()
}

pub fn blocks(pages: &[PageText]) -> Vec<Vec<Block>> {
    pages.iter().map(page_blocks).collect()
}

fn flat(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn text_of(blocks: &[Block], out: &mut String) {
    for b in blocks {
        match b {
            Block::Para(t) | Block::Head(t) => {
                let t = flat(t);
                if !t.is_empty() {
                    out.push_str(&t);
                    out.push_str("\n\n");
                }
            }
            Block::Table(rows) => {
                for r in rows {
                    let cells: Vec<String> = r.iter().map(|c| flat(c)).collect();
                    out.push_str(&cells.join("\t"));
                    out.push('\n');
                }
                out.push('\n');
            }
            Block::Columns(cols) => {
                for c in cols {
                    text_of(c, out);
                }
            }
            Block::Image(_) => {}
        }
    }
}

/// Plain text: one paragraph per block, blank line between paragraphs, table rows tab-separated,
/// pages separated by a form feed (as the engine's own text files do).
pub fn plain_text(pages: &[Vec<Block>]) -> String {
    pages
        .iter()
        .map(|p| {
            let mut s = String::new();
            text_of(p, &mut s);
            s.trim_end().to_string()
        })
        .collect::<Vec<_>>()
        .join("\n\x0c")
}

fn page_word(lang: &str) -> &'static str {
    match lang {
        "ro" | "it" => "Pagina",
        "es" | "pt" => "Página",
        "de" => "Seite",
        "hu" => "Oldal",
        _ => "Page",
    }
}

/// A self-contained HTML5 page: one `main`, the title as `h1`, headings as `h2`, tables, a marker
/// (`doc-pagebreak`) where each scanned page began. Dark/light follow the reader's setting and the
/// colours keep a contrast above 4.5:1.
pub fn html_document(pages: &[Vec<Block>], title: &str, lang: &str) -> String {
    let mut body = String::new();
    let mut toc = Vec::new();
    let mut n = 0;
    for (i, p) in pages.iter().enumerate() {
        body.push_str(&format!(
            "<hr class=\"pb\" role=\"doc-pagebreak\" id=\"p{k}\" aria-label=\"{w} {k}\">\n",
            k = i + 1,
            w = page_word(lang)
        ));
        epub::blocks_html(p, &mut body, &mut toc, i, &mut n);
    }
    format!(
        "<!DOCTYPE html>\n<html lang=\"{l}\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta name=\"generator\" content=\"LegatorOCR\"><title>{t}</title>\
         <style>body{{max-width:46em;margin:2em auto;padding:0 1em;font:1.1rem/1.6 system-ui,sans-serif;color:#111;background:#fff}}\
         h1,h2{{line-height:1.25}}table{{border-collapse:collapse;margin:1em 0}}td{{border:1px solid #767676;padding:.25em .6em}}\
         hr.pb{{border:0;border-top:1px dashed #767676;margin:2em 0}}\
         @media (prefers-color-scheme:dark){{body{{color:#eee;background:#1b1b1b}}td,hr.pb{{border-color:#9a9a9a}}}}</style>\
         </head><body><main><h1>{t}</h1>\n{body}</main></body></html>\n",
        l = epub::esc(lang),
        t = epub::esc(title)
    )
}

/// One file from the blocks of all pages. `lang` is a BCP 47 tag, `title` the document's name.
/// Excel gives an error when no table was found on any page (no empty workbook is made).
pub fn render_blocks(
    f: Format,
    pages: &[Vec<Block>],
    title: &str,
    lang: &str,
) -> Result<Vec<u8>, String> {
    if pages.iter().all(|p| p.is_empty()) {
        return Err("no text recognised".into());
    }
    Ok(match f {
        Format::Docx => docx::from_blocks(pages, title),
        Format::Odt => odt::from_blocks(pages, title, lang),
        Format::Txt => plain_text(pages).into_bytes(),
        Format::Markdown => markdown::from_blocks(pages).into_bytes(),
        Format::Html => html_document(pages, title, lang).into_bytes(),
        Format::Epub => epub::from_blocks(pages, title, lang),
        Format::Xlsx => {
            let found = tables::find(pages);
            if found.is_empty() {
                return Err("no table found".into());
            }
            tables::xlsx(&found)
        }
    })
}

/// [`render_blocks`] from the pages' words.
pub fn render(f: Format, pages: &[PageText], title: &str, lang: &str) -> Result<Vec<u8>, String> {
    render_blocks(f, &blocks(pages), title, lang)
}

/// Words the engine was unsure about (confidence known and below `below`), per page: page index
/// (0-based) and how many. Pages without any are left out.
pub fn doubtful_words(pages: &[PageText], below: f32) -> Vec<(usize, usize)> {
    pages
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let n = p
                .words
                .iter()
                .filter(|w| {
                    w.conf >= 0.0 && w.conf < below && w.text.chars().any(char::is_alphanumeric)
                })
                .count();
            (n > 0).then_some((i, n))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(text: &str, x: u32, y: u32, line: u32, conf: f32) -> Word {
        Word {
            text: text.into(),
            x,
            y,
            w: 10 * text.chars().count() as u32,
            h: 20,
            conf,
            line,
        }
    }

    fn page() -> PageText {
        PageText {
            words: vec![
                w("Bună", 10, 10, 1, 96.0),
                w("ziua", 70, 10, 1, 40.0),
                w("lume", 10, 40, 2, 90.0),
            ],
            width: 600,
            height: 800,
            dpi: 300,
            ..PageText::default()
        }
    }

    fn zip_entry(zip: &[u8], name: &str) -> String {
        let list = crate::zipmini::list(zip).expect("zip");
        let e = list.iter().find(|e| e.name == name).expect(name);
        String::from_utf8(crate::zipmini::read(zip, e).unwrap()).unwrap()
    }

    #[test]
    fn format_ids_round_trip() {
        for f in Format::ALL {
            assert_eq!(Format::from_ext(f.ext()), Some(f));
        }
        assert_eq!(Format::from_ext("pdf"), None);
        let mut seen = std::collections::HashSet::new();
        assert!(Format::ALL.iter().all(|f| seen.insert(f.ext())));
    }

    #[test]
    fn language_tags_follow_the_first_language() {
        assert_eq!(bcp47("ron+eng"), "ro");
        assert_eq!(bcp47("fra"), "fr");
        assert_eq!(bcp47("eng,ron"), "en");
        assert_eq!(bcp47(""), "ro");
        assert_eq!(bcp47("lat"), "lat");
    }

    #[test]
    fn a_correction_changes_the_words_and_never_the_original() {
        let p = page();
        assert_eq!(page_text(&p), "Bună ziua\nlume");
        let (fixed, c) = apply_text(&p, "Bună seara\nlume");
        assert_eq!(page_text(&fixed), "Bună seara\nlume");
        assert_eq!(c.changed, 1);
        // the box of the corrected word is the one of the word it replaced
        assert_eq!((fixed.words[1].x, fixed.words[1].y), (70, 10));
        assert_eq!(page_text(&p), "Bună ziua\nlume");
        // editing again starts from the original: asking for the first text restores it
        let (again, _) = apply_text(&p, "Bună ziua\nlume");
        assert_eq!(again, p);
    }

    #[test]
    fn every_text_format_carries_the_corrected_word() {
        let (fixed, _) = apply_text(&page(), "Bună seara\nlume");
        for f in Format::ALL {
            let r = render(f, std::slice::from_ref(&fixed), "Test", "ro");
            match f {
                Format::Xlsx => assert_eq!(r.unwrap_err(), "no table found"),
                Format::Txt | Format::Markdown | Format::Html => {
                    let s = String::from_utf8(r.unwrap()).unwrap();
                    assert!(s.contains("seara"), "{f:?}");
                    assert!(!s.contains("ziua"), "{f:?}");
                }
                Format::Docx => {
                    let z = r.unwrap();
                    let x = zip_entry(&z, "word/document.xml");
                    assert!(x.contains("seara") && !x.contains("ziua"));
                }
                Format::Odt => {
                    let z = r.unwrap();
                    assert!(zip_entry(&z, "content.xml").contains("seara"));
                }
                Format::Epub => {
                    let z = r.unwrap();
                    assert!(zip_entry(&z, "OEBPS/content.xhtml").contains("seara"));
                }
            }
        }
    }

    #[test]
    fn nothing_recognised_is_an_error_not_an_empty_file() {
        let empty = PageText::default();
        for f in Format::ALL {
            assert_eq!(
                render(f, std::slice::from_ref(&empty), "t", "ro").unwrap_err(),
                "no text recognised",
                "{f:?}"
            );
        }
    }

    #[test]
    fn tables_become_tab_separated_rows_and_a_workbook() {
        let pages = vec![vec![
            Block::Head("Cifre".into()),
            Block::Table(vec![
                vec!["a".into(), "b".into()],
                vec!["1".into(), "2".into()],
            ]),
        ]];
        assert_eq!(plain_text(&pages), "Cifre\n\na\tb\n1\t2");
        assert!(render_blocks(Format::Xlsx, &pages, "t", "ro").is_ok());
        let h = html_document(&pages, "t", "ro");
        assert!(h.contains("<table>") && h.contains("<h2 id=\"h1\">Cifre</h2>"));
    }

    #[test]
    fn html_is_escaped_and_marks_pages() {
        let pages = vec![
            vec![Block::Para("a < b & \"c\"".into())],
            vec![Block::Para("doi".into())],
        ];
        let h = html_document(&pages, "T <&>", "fr");
        assert!(h.contains("<html lang=\"fr\">"));
        assert!(h.contains("<title>T &lt;&amp;&gt;</title>"));
        assert!(h.contains("a &lt; b &amp; &quot;c&quot;"));
        assert!(h.contains("id=\"p2\" aria-label=\"Page 2\""));
    }

    #[test]
    fn doubtful_words_are_counted_per_page() {
        let mut p2 = page();
        p2.words[0].conf = 99.0;
        p2.words[1].conf = 99.0;
        let d = doubtful_words(&[page(), p2], 60.0);
        assert_eq!(d, vec![(0, 1)]);
    }
}
