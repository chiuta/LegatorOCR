//! `--vote-occurrences FILE` (with `--ocr`): proposals from the book's own repetition. A printed
//! book says the same words many times in the same typeface; a word OCR was unsure of and that
//! differs by one letter (or by a classic confusion such as `rn`/`m`) from a form the same run
//! read confidently several times is probably that form. The proposals are written as a
//! `wrong => right` list in the format of `--find-replace`, each with its evidence in a comment,
//! for a person to prune; the text of this run is not changed.
//!
//! This is not the two-engine vote that ROADMAP 4.2 tested and rejected: no second engine is
//! involved, only this run's own confident readings. Limits: it judges spellings, not pictures
//! (two real words one letter apart, `casa`/`casă`, `form`/`from`, are proposed when one is rare
//! and unsure; that is why nothing is applied); names and numbers are left out; a form with two
//! possible corrections is skipped; nothing is measured on real pages yet.

use legatorocr_core::Word;
use std::collections::HashMap;
use std::sync::Mutex;

struct Seen {
    page: usize,
    raw: String,
    conf: f32,
}

#[derive(Default)]
struct State {
    sure: HashMap<String, u32>,
    unsure: Vec<Seen>,
    words: usize,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

const SURE: f32 = 85.0;
const UNSURE: f32 = 60.0;

pub fn begin() {
    *STATE.lock().unwrap() = Some(State::default());
}

pub fn enabled() -> bool {
    STATE.lock().unwrap().is_some()
}

fn core(t: &str) -> &str {
    t.trim_matches(|c: char| !c.is_alphanumeric())
}

pub fn record(page: usize, words: &[Word]) {
    let mut g = STATE.lock().unwrap();
    let Some(st) = g.as_mut() else { return };
    for w in words {
        let c = core(&w.text);
        if c.chars().count() < 4 || !c.chars().all(|ch| ch.is_alphabetic()) {
            continue;
        }
        st.words += 1;
        if w.conf >= SURE {
            *st.sure.entry(c.to_lowercase()).or_default() += 1;
        } else if w.conf >= 0.0 && w.conf < UNSURE {
            st.unsure.push(Seen {
                page,
                raw: c.to_string(),
                conf: w.conf,
            });
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    pub wrong: String,
    pub right: String,
    /// Confident readings of `right` in this run.
    pub support: u32,
    /// Pages (from 1) where `wrong` was read, with the engine's confidence.
    pub seen: Vec<(usize, f32)>,
}

const PAIRS: [(&str, &str); 6] = [
    ("rn", "m"),
    ("m", "rn"),
    ("cl", "d"),
    ("d", "cl"),
    ("vv", "w"),
    ("li", "h"),
];

/// Forms one edit away in the ways OCR goes wrong: one letter replaced, or a confusion pair.
fn neighbours(w: &str, sure: &HashMap<String, u32>, min: u32) -> Vec<(String, u32)> {
    let ch: Vec<char> = w.chars().collect();
    let mut out: Vec<(String, u32)> = sure
        .iter()
        .filter(|(k, n)| {
            **n >= min
                && k.chars().count() == ch.len()
                && k.chars().zip(&ch).filter(|(a, b)| a != *b).count() == 1
        })
        .map(|(k, n)| (k.clone(), *n))
        .collect();
    for (a, b) in PAIRS {
        let mut from = 0;
        while let Some(i) = w[from..].find(a) {
            let at = from + i;
            let cand = format!("{}{}{}", &w[..at], b, &w[at + a.len()..]);
            if let Some(n) = sure.get(&cand) {
                if *n >= min && !out.iter().any(|o| o.0 == cand) {
                    out.push((cand, *n));
                }
            }
            from = at + a.len();
        }
    }
    out
}

fn recase(model: &str, lower: &str) -> String {
    let mut m = model.chars();
    let first_up = m.next().is_some_and(|c| c.is_uppercase());
    if first_up && m.clone().count() > 0 && m.all(|c| c.is_uppercase()) {
        lower.to_uppercase()
    } else if first_up {
        let mut c = lower.chars();
        c.next()
            .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
            .unwrap_or_default()
    } else {
        lower.to_string()
    }
}

/// The proposals, most supported first, and the number of words looked at.
pub fn finish() -> Option<(Vec<Proposal>, usize)> {
    let st = STATE.lock().unwrap().take()?;
    let mut by: HashMap<String, Proposal> = HashMap::new();
    for s in &st.unsure {
        let low = s.raw.to_lowercase();
        // a form this run also read confidently is not a misreading; capitalised words inside the
        // unsure list are as likely names as errors
        if st.sure.get(&low).copied().unwrap_or(0) >= 2 {
            continue;
        }
        if let Some(p) = by.get_mut(&s.raw) {
            p.seen.push((s.page, s.conf));
            continue;
        }
        let n = neighbours(&low, &st.sure, 3);
        if n.len() != 1 {
            continue;
        }
        by.insert(
            s.raw.clone(),
            Proposal {
                wrong: s.raw.clone(),
                right: recase(&s.raw, &n[0].0),
                support: n[0].1,
                seen: vec![(s.page, s.conf)],
            },
        );
    }
    let mut v: Vec<Proposal> = by.into_values().filter(|p| p.wrong != p.right).collect();
    v.sort_by(|a, b| {
        b.support
            .cmp(&a.support)
            .then_with(|| a.wrong.cmp(&b.wrong))
    });
    Some((v, st.words))
}

/// The list in the `--find-replace` format, evidence in comments.
pub fn to_text(ps: &[Proposal], words: usize) -> String {
    let mut s = format!(
        "# Proposals from --vote-occurrences: {} from {words} words. Each line is a GUESS from this run's own\n# repetition; delete the lines that are wrong, then use the file with --find-replace.\n",
        ps.len()
    );
    for p in ps {
        let seen: Vec<String> = p
            .seen
            .iter()
            .take(6)
            .map(|(pg, c)| format!("p.{pg} conf {c:.0}"))
            .collect();
        s.push_str(&format!(
            "# \"{}\" read confidently {} times; \"{}\" read unsurely: {}{}\n{} => {}\n",
            p.right.to_lowercase(),
            p.support,
            p.wrong,
            seen.join(", "),
            if p.seen.len() > 6 { ", ..." } else { "" },
            p.wrong,
            p.right
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(t: &str, conf: f32) -> Word {
        Word {
            text: t.into(),
            x: 0,
            y: 0,
            w: 10,
            h: 10,
            conf,
            line: 0,
        }
    }

    // one test: the collector is a process-wide state
    #[test]
    fn unsure_words_are_matched_to_the_books_own_confident_forms() {
        begin();
        let mut page1 = vec![
            w("biblioteca", 95.0),
            w("biblioteca,", 92.0),
            w("Biblioteca", 90.0),
            w("modern", 96.0),
            w("modern", 96.0),
            w("modern", 96.0),
        ];
        page1.extend([
            w("casa", 95.0),
            w("casa", 95.0),
            w("casa", 95.0),
            w("masa", 95.0),
            w("masa", 95.0),
            w("masa", 95.0),
        ]);
        record(1, &page1);
        record(
            2,
            &[
                w("bibliofeca", 40.0),
                w("Bibliofeca.", 35.0),
                w("modem", 30.0),
                w("nasa", 20.0),
                w("Ionescu", 30.0),
                w("1984", 10.0),
                w("biblioteca", 50.0),
            ],
        );
        let (p, n) = finish().expect("on");
        assert!(n >= 14);
        let get = |x: &str| p.iter().find(|q| q.wrong == x).map(|q| q.right.clone());
        assert_eq!(get("bibliofeca").as_deref(), Some("biblioteca"));
        assert_eq!(
            get("Bibliofeca").as_deref(),
            Some("Biblioteca"),
            "case follows the word as read"
        );
        assert_eq!(get("modem").as_deref(), Some("modern"), "rn/m confusion");
        assert_eq!(get("nasa"), None, "two candidates (casa, masa): skipped");
        assert_eq!(get("Ionescu"), None);
        assert_eq!(
            get("biblioteca"),
            None,
            "a form read confidently elsewhere is not an error"
        );
        let t = to_text(&p, n);
        assert!(
            t.contains("bibliofeca => biblioteca\n")
                && t.lines()
                    .filter(|l| !l.starts_with('#'))
                    .all(|l| l.contains(" => "))
        );
        assert!(finish().is_none());
    }
}
