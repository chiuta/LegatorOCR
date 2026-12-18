//! `--collation-report FILE` (with `--ocr`): a check of the run's page order from what is printed
//! on the pages. The printed page numbers (the same detection as `--page-labels`) must count up
//! by one per page; where they jump, repeat or go back, a leaf is missing, doubled or out of
//! place, and the report says between which pages. When the book prints catchwords (the first
//! word of the next page repeated alone at the foot of a page, common before about 1800), they are
//! checked too.
//!
//! What it cannot see: pages without a printed number are only bridged (three unnumbered pages
//! between 12 and 16 are fine; whether they are the right three is unknown); a number OCR misread
//! is reported as a probable misread when its two neighbours agree with each other, otherwise it
//! shows as a jump; roman numerals and signature marks (A2, B3) are not read. A clean report is
//! evidence of order, not proof of completeness: the first and last leaves can be missing unseen.

use legatorocr_core::Word;
use std::sync::Mutex;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageInfo {
    pub printed: Option<u32>,
    /// A lone word on the last text line (a catchword candidate), lower-cased letters only.
    pub catchword: Option<String>,
    /// First words of the first two text lines (the second in case the first line is a running head).
    pub first_words: Vec<String>,
}

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphabetic())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

impl PageInfo {
    pub fn from_words(words: &[Word], page_h: u32) -> PageInfo {
        let printed = legatorocr_core::quality::detect_page_number(words, page_h);
        let mut lines: Vec<u32> = words.iter().map(|w| w.line).collect();
        lines.sort_unstable();
        lines.dedup();
        let line = |l: u32| -> Vec<&Word> { words.iter().filter(|w| w.line == l).collect() };
        let is_num = |ws: &[&Word]| ws.iter().all(|w| norm(&w.text).is_empty());
        // last line that is not just the page number
        let catchword = lines
            .iter()
            .rev()
            .map(|l| line(*l))
            .find(|ws| !is_num(ws))
            .and_then(|ws| {
                let n = norm(&ws[0].text);
                (ws.len() == 1 && n.chars().count() >= 2 && ws[0].y > page_h / 2).then_some(n)
            });
        let first_words = lines
            .iter()
            .map(|l| line(*l))
            .filter(|ws| !is_num(ws))
            .take(2)
            .filter_map(|ws| ws.iter().map(|w| norm(&w.text)).find(|n| !n.is_empty()))
            .collect();
        PageInfo {
            printed,
            catchword,
            first_words,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// Printed numbers skip: this many leaves' pages are not in the run.
    Missing(u32),
    /// The same printed number on two pages in a row.
    Duplicate,
    /// The printed number goes back.
    OutOfOrder,
    /// More pages than the numbers allow for (unnumbered plates or inserts, or doubled pages).
    Extra(u32),
    /// A number that disagrees with both neighbours, which agree with each other.
    Misread,
    /// The catchword at the foot of a page is not how the next page begins.
    Catchword,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    /// Page of the run (from 1) after which, or at which, the problem lies.
    pub page: usize,
    pub kind: Kind,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub pages: usize,
    pub numbered: usize,
    pub catchwords_checked: usize,
    pub findings: Vec<Finding>,
}

pub fn check(pages: &[PageInfo]) -> Report {
    let mut seq: Vec<(usize, u32)> = pages
        .iter()
        .enumerate()
        .filter_map(|(i, p)| p.printed.map(|n| (i, n)))
        .collect();
    let numbered = seq.len();
    let mut findings = Vec::new();
    // a number both of whose neighbours agree with each other but not with it: a misread
    let mut k = 1;
    while k + 1 < seq.len() {
        let ((i0, a), (i1, b), (i2, c)) = (seq[k - 1], seq[k], seq[k + 1]);
        let fits =
            |x: (usize, u32), y: (usize, u32)| y.1 as i64 - x.1 as i64 == y.0 as i64 - x.0 as i64;
        if fits((i0, a), (i2, c)) && !fits((i0, a), (i1, b)) {
            findings.push(Finding {
                page: i1 + 1,
                kind: Kind::Misread,
                detail: format!("page {} carries \"{b}\" where the pages around it count {}; probably a misread number", i1 + 1, a as usize + (i1 - i0)),
            });
            seq.remove(k);
        } else {
            k += 1;
        }
    }
    for w in seq.windows(2) {
        let ((i, a), (j, b)) = (w[0], w[1]);
        let (dv, di) = (b as i64 - a as i64, (j - i) as i64);
        let between = format!(
            "between page {} (printed {a}) and page {} (printed {b})",
            i + 1,
            j + 1
        );
        if dv == di {
            continue;
        }
        let f = if dv > di {
            Finding {
                page: i + 1,
                kind: Kind::Missing((dv - di) as u32),
                detail: format!("{} printed page(s) missing {between}", dv - di),
            }
        } else if dv == 0 && di == 1 {
            Finding {
                page: j + 1,
                kind: Kind::Duplicate,
                detail: format!(
                    "pages {} and {} both carry the printed number {a}",
                    i + 1,
                    j + 1
                ),
            }
        } else if dv <= 0 {
            Finding {
                page: j + 1,
                kind: Kind::OutOfOrder,
                detail: format!("printed numbers go back {between}"),
            }
        } else {
            Finding { page: i + 1, kind: Kind::Extra((di - dv) as u32), detail: format!("{} more page(s) than the numbers allow {between} (unnumbered plates, inserts or doubled pages)", di - dv) }
        };
        findings.push(f);
    }
    // catchwords, only when the book clearly uses them
    let pairs: Vec<(usize, &String, bool)> = pages
        .windows(2)
        .enumerate()
        .filter_map(|(i, w)| {
            let c = w[0].catchword.as_ref()?;
            if w[1].first_words.is_empty() {
                return None;
            }
            Some((
                i,
                c,
                w[1].first_words
                    .iter()
                    .any(|f| f == c || f.starts_with(c.as_str()) || c.starts_with(f.as_str())),
            ))
        })
        .collect();
    let hits = pairs.iter().filter(|p| p.2).count();
    let mut checked = 0;
    if hits >= 5 && hits * 10 >= pairs.len() * 6 {
        checked = pairs.len();
        for (i, c, ok) in &pairs {
            if !ok {
                findings.push(Finding {
                    page: i + 1,
                    kind: Kind::Catchword,
                    detail: format!(
                        "page {} ends with the catchword \"{c}\" but page {} begins \"{}\"",
                        i + 1,
                        i + 2,
                        pages[i + 1].first_words[0]
                    ),
                });
            }
        }
    }
    findings.sort_by_key(|f| f.page);
    Report {
        pages: pages.len(),
        numbered,
        catchwords_checked: checked,
        findings,
    }
}

impl Report {
    pub fn to_text(&self) -> String {
        let mut s = format!(
            "Collation report: {} page(s), {} with a printed number read, {} catchword link(s) checked\n",
            self.pages, self.numbered, self.catchwords_checked
        );
        if self.numbered < 3 {
            s.push_str("Too few printed page numbers were read to judge the order.\n");
        } else if self.findings.is_empty() {
            s.push_str("No break in the printed numbering was found. (Unnumbered pages, and leaves missing before the first or after the last number, cannot be seen.)\n");
        }
        for f in &self.findings {
            let tag = match f.kind {
                Kind::Missing(_) => "MISSING",
                Kind::Duplicate => "DUPLICATE",
                Kind::OutOfOrder => "ORDER",
                Kind::Extra(_) => "extra",
                Kind::Misread => "misread?",
                Kind::Catchword => "CATCHWORD",
            };
            s.push_str(&format!("{tag:10} {}\n", f.detail));
        }
        s
    }

    /// True when something a person must look at was found (missing, doubled, out of order, catchword).
    pub fn has_problems(&self) -> bool {
        self.findings
            .iter()
            .any(|f| !matches!(f.kind, Kind::Extra(_) | Kind::Misread))
    }
}

static STATE: Mutex<Option<Vec<(usize, PageInfo)>>> = Mutex::new(None);

pub fn begin() {
    *STATE.lock().unwrap() = Some(Vec::new());
}

pub fn enabled() -> bool {
    STATE.lock().unwrap().is_some()
}

/// Note one page (`page` counts from 1 in output order; pages may arrive out of order).
pub fn record(page: usize, words: &[Word], page_h: u32) {
    if let Some(v) = STATE.lock().unwrap().as_mut() {
        v.push((page, PageInfo::from_words(words, page_h)));
    }
}

pub fn finish() -> Option<Report> {
    let mut v = STATE.lock().unwrap().take()?;
    v.sort_by_key(|p| p.0);
    Some(check(&v.into_iter().map(|p| p.1).collect::<Vec<_>>()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nums(v: &[i32]) -> Vec<PageInfo> {
        v.iter()
            .map(|n| PageInfo {
                printed: (*n > 0).then_some(*n as u32),
                ..Default::default()
            })
            .collect()
    }
    fn kinds(v: &[i32]) -> Vec<(usize, Kind)> {
        check(&nums(v))
            .findings
            .into_iter()
            .map(|f| (f.page, f.kind))
            .collect()
    }

    #[test]
    fn order_problems_are_named_and_placed() {
        assert!(
            kinds(&[0, 1, 2, 3, 0, 5, 6]).is_empty(),
            "an unnumbered page inside a run is bridged"
        );
        assert_eq!(kinds(&[1, 2, 5, 6]), vec![(2, Kind::Missing(2))]);
        assert_eq!(kinds(&[7, 8, 8, 9]), vec![(3, Kind::Duplicate)]);
        assert_eq!(kinds(&[7, 8, 5, 6]), vec![(3, Kind::OutOfOrder)]);
        assert_eq!(kinds(&[7, 8, 0, 0, 9, 10]), vec![(2, Kind::Extra(2))]);
        // 13 read as 18: the neighbours 12 and 14 agree, so it is a misread, not two breaks
        assert_eq!(kinds(&[11, 12, 18, 14, 15]), vec![(3, Kind::Misread)]);
        let r = check(&nums(&[1, 2, 5, 6]));
        assert!(
            r.has_problems()
                && r.to_text().contains("MISSING")
                && r.to_text()
                    .contains("page 2 (printed 2) and page 3 (printed 5)")
        );
        assert!(!check(&nums(&[11, 12, 18, 14, 15])).has_problems());
        assert!(check(&nums(&[0, 4])).to_text().contains("Too few"));
    }

    #[test]
    fn catchwords_are_checked_only_when_the_book_uses_them() {
        let mk = |cw: &str, first: &str| PageInfo {
            printed: None,
            catchword: (!cw.is_empty()).then(|| cw.to_string()),
            first_words: vec![first.to_string()],
        };
        let mut book: Vec<PageInfo> = [
            "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota", "kappa",
            "lambda", "omicron",
        ]
        .windows(2)
        .map(|w| mk(w[1], w[0]))
        .collect();
        assert_eq!(check(&book).catchwords_checked, 10);
        assert!(check(&book).findings.is_empty());
        book.remove(3); // a leaf gone
        let r = check(&book);
        assert_eq!(r.findings.len(), 1);
        assert_eq!(
            (r.findings[0].page, r.findings[0].kind.clone()),
            (3, Kind::Catchword)
        );
        // a modern book: a short last line now and then is not a catchword system
        let modern = vec![mk("end", "the"), mk("", "a"), mk("so", "it"), mk("", "we")];
        assert_eq!(check(&modern).catchwords_checked, 0);
    }

    #[test]
    fn page_info_from_words() {
        let w = |t: &str, x: u32, y: u32, line: u32| Word {
            text: t.into(),
            x,
            y,
            w: 40,
            h: 20,
            conf: 90.0,
            line,
        };
        let words = vec![
            w("HEAD", 100, 40, 0),
            w("First", 100, 100, 1),
            w("line", 160, 100, 1),
            w("more", 100, 900, 2),
            w("text", 160, 900, 2),
            w("Next,", 700, 950, 3),
            w("17", 400, 985, 4),
        ];
        let p = PageInfo::from_words(&words, 1000);
        assert_eq!(p.printed, Some(17));
        assert_eq!(p.catchword.as_deref(), Some("next"));
        assert_eq!(p.first_words, vec!["head".to_string(), "first".to_string()]);
    }
}
