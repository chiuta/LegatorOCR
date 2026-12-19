//! `--lang-auto ron,eng,fra`: choose the OCR language of every page from a short list.
//!
//! Every candidate reads the page. When the words that were read are clearly the small common
//! words of one language (`langid`), that language wins: the text itself tells which language it
//! is, whichever engine read it (the built-in engine and Tesseract do not give comparable
//! confidences, and a Tesseract that lacks one language's data leaves that language to the
//! built-in engine, which would otherwise win every page). When no language stands out, the
//! candidate with the most *confidently read characters* (the sum over words of confidence/100
//! times word length, words of at least two letters) wins: a language that does not fit the page
//! produces few words or low confidences, so it loses even when it reads many words. Within one
//! per cent of each other, the candidate whose text fits its language better wins, then the first
//! one. The page is read once per candidate, so the time grows with the length of the list; with
//! `--ocr-cache` a repeated run costs nothing.
//! Pages that `--page-lang` names, and zones with their own language, are not touched.

use legatorocr_core::{PageImage, Word};
use legatorocr_ocr::{OcrError, OcrOptions};
use std::sync::Mutex;

type Config = (String, Vec<String>); // (the general --ocr-lang, candidates)
static CFG: Mutex<Option<Config>> = Mutex::new(None);
/// How many pages each candidate won since the last [`take_wins`].
static WINS: Mutex<Vec<(String, usize)>> = Mutex::new(Vec::new());

fn note_win(lang: &str) {
    if let Ok(mut w) = WINS.lock() {
        match w.iter_mut().find(|(l, _)| l == lang) {
            Some(e) => e.1 += 1,
            None => w.push((lang.to_string(), 1)),
        }
    }
}

/// Which candidate read how many pages best since the last call, most pages first, and start
/// counting again. Pages where no candidate read anything (blank pages) count for nobody.
pub fn take_wins() -> Vec<(String, usize)> {
    let mut v = WINS
        .lock()
        .map(|mut w| std::mem::take(&mut *w))
        .unwrap_or_default();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v
}

/// Canonical, valid and distinct candidates, at least two.
pub fn candidates(list: &[String]) -> anyhow::Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for l in list {
        let c = legatorocr_ocr::canonical_lang(l.trim());
        if !legatorocr_ocr::valid_lang(&c) {
            anyhow::bail!("--lang-auto: invalid language {l:?} (e.g. ron or ron+eng)");
        }
        if !out.contains(&c) {
            out.push(c);
        }
    }
    if out.len() < 2 {
        anyhow::bail!("--lang-auto needs at least two different languages");
    }
    Ok(out)
}

pub fn set(base_lang: &str, candidates: Vec<String>) {
    if let Ok(mut c) = CFG.lock() {
        *c = (candidates.len() > 1).then(|| (base_lang.to_string(), candidates));
    }
}

fn config() -> Option<Config> {
    CFG.lock().ok().and_then(|c| c.clone())
}

pub fn active() -> bool {
    config().is_some()
}

/// Number of characters the engine was sure about.
pub fn confident_chars(words: &[Word]) -> f32 {
    words
        .iter()
        .filter(|w| w.conf >= 0.0)
        .map(|w| {
            let n = w.text.chars().filter(|c| c.is_alphanumeric()).count();
            if n >= 2 {
                n as f32 * w.conf / 100.0
            } else {
                0.0
            }
        })
        .sum()
}

/// The words fit one language at least this well (the share of words that are its common words);
/// texts in a language usually reach 0.3-0.4, other languages stay below 0.15.
const DECISIVE_FIT: f32 = 0.12;
/// ... and at least this many times better than they fit the next language.
const DECISIVE_RATIO: f32 = 1.75;

/// The candidate that read the page best, from each one's (confident characters, language fit).
fn choose(reads: &[(f32, f32)]) -> Option<usize> {
    let best_fit = (0..reads.len()).max_by(|&a, &b| reads[a].1.total_cmp(&reads[b].1))?;
    let next_fit = reads
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != best_fit)
        .map(|(_, r)| r.1)
        .fold(0.0, f32::max);
    let fit = reads[best_fit].1;
    if fit >= DECISIVE_FIT && fit >= DECISIVE_RATIO * next_fit {
        return Some(best_fit);
    }
    let mut best = 0;
    for (i, &(score, fit)) in reads.iter().enumerate().skip(1) {
        let (best_score, best_fit) = reads[best];
        if score > best_score * 1.01 || (score >= best_score * 0.99 && fit > best_fit) {
            best = i;
        }
    }
    Some(best)
}

pub fn recognize(
    page: &PageImage,
    dpi: u32,
    o: &OcrOptions,
    inner: crate::ocrzones::Inner,
) -> Result<Vec<Word>, OcrError> {
    let Some((base, cands)) = config() else {
        return inner(page, dpi, o);
    };
    if o.lang != base {
        return inner(page, dpi, o); // a language chosen by --page-lang
    }
    let mut reads: Vec<(f32, f32)> = Vec::new();
    let mut words: Vec<(Vec<Word>, &str)> = Vec::new();
    let mut last_err = None;
    for l in &cands {
        let opt = OcrOptions {
            lang: l.clone(),
            ..o.clone()
        };
        match inner(page, dpi, &opt) {
            Ok(w) => {
                let fit = crate::langid::fit(w.iter().map(|x| x.text.as_str()), l);
                reads.push((confident_chars(&w), fit));
                words.push((w, l.as_str()));
            }
            Err(e) => last_err = Some(e),
        }
    }
    match (choose(&reads), last_err) {
        (Some(i), _) => {
            let (w, l) = words.swap_remove(i);
            if reads[i].0 > 0.0 {
                note_win(l);
            }
            Ok(w)
        }
        (None, Some(e)) => Err(e),
        (None, None) => inner(page, dpi, o),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as M;
    static LOCK: M<()> = M::new(());

    fn w(t: &str, conf: f32) -> Word {
        Word {
            text: t.into(),
            x: 0,
            y: 0,
            w: 10,
            h: 10,
            conf,
            line: 1,
        }
    }

    fn page() -> PageImage {
        PageImage::Gray(image::GrayImage::new(10, 10))
    }

    #[test]
    fn confident_characters_beat_many_doubtful_words() {
        let sure = [w("bonjour", 95.0), w("monde", 90.0)];
        let doubtful = [w("bon", 30.0), w("jo", 20.0), w("ur", 25.0), w("m", 99.0)];
        assert!(confident_chars(&sure) > 10.0);
        assert!(confident_chars(&doubtful) < 2.0);
        assert_eq!(confident_chars(&[w("x", 100.0), w("ab", -1.0)]), 0.0);
    }

    #[test]
    fn the_best_language_wins_and_page_lang_is_left_alone() {
        let _g = LOCK.lock().unwrap();
        set("ron", vec!["ron".into(), "eng".into(), "fra".into()]);
        // each language "reads" the page with different confidence
        let inner = |_: &PageImage, _: u32, o: &OcrOptions| {
            Ok(match o.lang.as_str() {
                "ron" => vec![w("xx", 20.0)],
                "eng" => vec![w("hello", 60.0)],
                _ => vec![w("bonjour", 96.0), w("monde", 92.0)],
            })
        };
        let base = OcrOptions {
            lang: "ron".into(),
            ..OcrOptions::default()
        };
        let _ = take_wins();
        let got = recognize(&page(), 300, &base, &inner).unwrap();
        assert_eq!(got[0].text, "bonjour");
        recognize(&page(), 300, &base, &inner).unwrap();
        assert_eq!(take_wins(), vec![("fra".to_string(), 2)]);
        assert!(take_wins().is_empty());
        // a language that --page-lang chose is not second-guessed
        let chosen = OcrOptions {
            lang: "eng".into(),
            ..OcrOptions::default()
        };
        let got = recognize(&page(), 300, &chosen, &inner).unwrap();
        assert_eq!(got[0].text, "hello");
        // a single candidate is no list: inactive
        set("ron", vec!["ron".into()]);
        assert!(!active());
        set("ron", vec![]);
    }

    #[test]
    fn a_reader_that_reads_every_language_alike_lets_the_text_decide() {
        let _g = LOCK.lock().unwrap();
        set("ron", vec!["ron".into(), "eng".into(), "fra".into()]);
        let words = |t: &str| t.split(' ').map(|x| w(x, 90.0)).collect::<Vec<_>>();
        let english = "the committee may issue a certificate and the file is complete";
        let inner = |_: &PageImage, _: u32, _: &OcrOptions| Ok(words(english));
        let base = OcrOptions {
            lang: "ron".into(),
            ..OcrOptions::default()
        };
        let _ = take_wins();
        recognize(&page(), 300, &base, &inner).unwrap();
        assert_eq!(take_wins(), vec![("eng".to_string(), 1)]);
        // a page with nothing to tell the languages apart keeps the first candidate
        let inner = |_: &PageImage, _: u32, _: &OcrOptions| Ok(words("12 34 56"));
        recognize(&page(), 300, &base, &inner).unwrap();
        assert_eq!(take_wins(), vec![("ron".to_string(), 1)]);
        set("ron", vec![]);
    }

    #[test]
    fn candidate_lists_are_checked() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            candidates(&v(&["ron", "eng", "ron"])).unwrap(),
            v(&["ron", "eng"])
        );
        assert!(candidates(&v(&["ron"])).is_err());
        assert!(candidates(&v(&["ron", "e n g"])).is_err());
    }

    #[test]
    fn all_failing_candidates_give_the_error() {
        let _g = LOCK.lock().unwrap();
        set("ron", vec!["ron".into(), "eng".into()]);
        let inner = |_: &PageImage, _: u32, _: &OcrOptions| Err(OcrError::Failed("boom".into()));
        let base = OcrOptions {
            lang: "ron".into(),
            ..OcrOptions::default()
        };
        assert!(recognize(&page(), 300, &base, &inner).is_err());
        set("ron", vec![]);
    }

    #[test]
    fn the_words_decide_when_they_clearly_fit_one_language() {
        // (confident characters, fit) of ron, eng, fra
        // the built-in engine (ron) is surer of everything than Tesseract is, but only the English
        // reading is made of English words
        assert_eq!(
            choose(&[(640.0, 0.01), (610.0, 0.40), (600.0, 0.0)]),
            Some(1)
        );
        assert_eq!(
            choose(&[(650.0, 0.14), (600.0, 0.0), (630.0, 0.40)]),
            Some(2)
        );
        // nothing stands out: the confident characters decide, then the fit within one per cent
        assert_eq!(
            choose(&[(500.0, 0.05), (640.0, 0.04), (600.0, 0.03)]),
            Some(1)
        );
        assert_eq!(
            choose(&[(600.0, 0.05), (601.0, 0.06), (600.0, 0.02)]),
            Some(1)
        );
        // two languages fit almost alike (a mixed page): not decisive
        assert_eq!(
            choose(&[(600.0, 0.30), (700.0, 0.25), (500.0, 0.0)]),
            Some(1)
        );
        // a blank page, or a list that is empty
        assert_eq!(choose(&[(0.0, 0.0), (0.0, 0.0)]), Some(0));
        assert_eq!(choose(&[]), None);
    }

    #[test]
    fn a_clear_fit_beats_a_higher_confidence_from_another_engine() {
        let _g = LOCK.lock().unwrap();
        set("ron", vec!["ron".into(), "eng".into(), "fra".into()]);
        let text = "the recognition of the diploma is an administrative procedure that is decided \
                    by the authority and the person may be granted the right to practise";
        let read = |conf: f32| text.split(' ').map(|t| w(t, conf)).collect::<Vec<_>>();
        let inner = |_: &PageImage, _: u32, o: &OcrOptions| {
            Ok(match o.lang.as_str() {
                "ron" => read(98.0),
                "eng" => read(90.0),
                _ => read(88.0),
            })
        };
        let base = OcrOptions {
            lang: "ron".into(),
            ..OcrOptions::default()
        };
        let _ = take_wins();
        recognize(&page(), 300, &base, &inner).unwrap();
        assert_eq!(take_wins(), vec![("eng".to_string(), 1)]);
        set("ron", Vec::new());
    }

    /// Calibration by hand: `LEGATOROCR_E2E_PAGES=a.png:b.png cargo test --release -p
    /// legatorocr-engine autolang_scores -- --ignored --nocapture` prints, for every page and
    /// candidate language, the engine that read it, the characters it was sure about and how well
    /// the words fit the language.
    #[test]
    #[ignore = "needs sample pages (LEGATOROCR_E2E_PAGES)"]
    fn autolang_scores_from_the_environment() {
        let Some(pages) = std::env::var_os("LEGATOROCR_E2E_PAGES") else {
            return;
        };
        for p in std::env::split_paths(&pages) {
            let page = PageImage::Gray(image::open(&p).unwrap().to_luma8());
            for l in ["ron", "eng", "fra"] {
                let o = OcrOptions {
                    lang: l.into(),
                    ..OcrOptions::default()
                };
                let engine = legatorocr_ocr::effective_engine(&o);
                let w = legatorocr_ocr::recognize(&page, 300, &o).unwrap();
                let sure = confident_chars(&w);
                let fit = crate::langid::fit(w.iter().map(|x| x.text.as_str()), l);
                println!(
                    "{} {l}: {engine:?} words {} sure {sure:.1} fit {fit:.3}",
                    p.display(),
                    w.len()
                );
            }
        }
    }
}
