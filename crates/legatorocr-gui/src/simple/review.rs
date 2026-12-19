//! Corrections on the result page: the text of each page as a person edits it, and what that does
//! to the words the files are made from.
//!
//! The editor holds one text per page in the order the engine read it. Nothing is read again: the
//! edited text is laid back onto the words of the page (the engine's own alignment), so every file
//! made from words follows a correction at once, and a word nobody touched keeps its box and its
//! confidence.

use legatorocr_engine::corrections::Counts;
use legatorocr_engine::retext::{self, PageText};
use std::ops::Range;
use std::time::{Duration, Instant};

/// A word the engine read with less confidence than this (0–100) is marked for a second look.
pub const UNSURE_BELOW: f32 = 70.0;
/// A page's words are re-laid after the person stopped typing for this long.
pub const RELAY_AFTER: Duration = Duration::from_millis(350);
/// The files are written after the person stopped typing for this long.
pub const SAVE_AFTER: Duration = Duration::from_millis(1500);

pub struct PageEdit {
    /// As read.
    pub orig: PageText,
    /// What is in the editor.
    pub text: String,
    /// The words for the files: `orig` with `text` laid on it.
    pub shown: PageText,
    pub counts: Counts,
    /// `text` is newer than `shown`.
    stale_since: Option<Instant>,
    original_text: String,
}

impl PageEdit {
    fn new(orig: PageText) -> PageEdit {
        let text = retext::page_text(&orig);
        PageEdit {
            shown: orig.clone(),
            counts: Counts::default(),
            stale_since: None,
            original_text: text.clone(),
            text,
            orig,
        }
    }

    /// The text differs from what the engine read.
    pub fn is_changed(&self) -> bool {
        self.text != self.original_text
    }

    /// Words (by order in the text) the engine was unsure of and nobody has looked at since.
    pub fn unsure_count(&self) -> usize {
        self.shown
            .words
            .iter()
            .filter(|w| w.conf >= 0.0 && w.conf < UNSURE_BELOW)
            .count()
    }
}

pub struct Review {
    pub pages: Vec<PageEdit>,
    pub current: usize,
    /// When the text last changed and has not been written to the files yet.
    unsaved_since: Option<Instant>,
    /// How many times the text changed (so a save that ran while the person kept typing is not
    /// taken for the latest one).
    pub revision: u64,
}

impl Review {
    pub fn new(pages: Vec<PageText>) -> Review {
        Review {
            pages: pages.into_iter().map(PageEdit::new).collect(),
            current: 0,
            unsaved_since: None,
            revision: 0,
        }
    }

    pub fn go(&mut self, page: usize) {
        self.current = page.min(self.pages.len().saturating_sub(1));
    }

    /// The editor changed the text of page `i`.
    pub fn edited(&mut self, i: usize, now: Instant) {
        if let Some(p) = self.pages.get_mut(i) {
            p.stale_since.get_or_insert(now);
            self.unsaved_since = Some(now);
            self.revision += 1;
        }
    }

    /// Lay the text back on the words of every page whose editing has paused. Returns true when
    /// something was re-laid.
    pub fn relay(&mut self, now: Instant, force: bool) -> bool {
        let mut any = false;
        for p in &mut self.pages {
            let due = p
                .stale_since
                .is_some_and(|t| force || now.duration_since(t) >= RELAY_AFTER);
            if due {
                let (shown, counts) = retext::apply_text(&p.orig, &p.text);
                p.shown = shown;
                p.counts = counts;
                p.stale_since = None;
                any = true;
            }
        }
        any
    }

    /// Text typed but not yet written to the files, and the pause that must pass first.
    pub fn save_due(&self, now: Instant) -> bool {
        self.unsaved_since
            .is_some_and(|t| now.duration_since(t) >= SAVE_AFTER)
    }

    pub fn has_unsaved(&self) -> bool {
        self.unsaved_since.is_some()
    }

    /// The time until the next timer (re-laying or saving) fires, so the window can sleep.
    pub fn next_timer(&self, now: Instant) -> Option<Duration> {
        let relay = self
            .pages
            .iter()
            .filter_map(|p| p.stale_since)
            .map(|t| (t + RELAY_AFTER).saturating_duration_since(now))
            .min();
        let save = self
            .unsaved_since
            .map(|t| (t + SAVE_AFTER).saturating_duration_since(now));
        match (relay, save) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// The corrected words of all pages, for making files. Call after [`Review::relay`] with
    /// `force`.
    pub fn snapshot(&self) -> Vec<PageText> {
        self.pages.iter().map(|p| p.shown.clone()).collect()
    }

    /// Mark everything up to `revision` as written.
    pub fn saved(&mut self, revision: u64) {
        if revision == self.revision {
            self.unsaved_since = None;
        }
    }

    /// The pages whose text was changed, for putting the corrections into the PDF's text layer:
    /// `(sheet, half, text)`.
    pub fn fixes(&self) -> Vec<(usize, Option<u8>, String)> {
        self.pages
            .iter()
            .filter(|p| p.is_changed())
            .map(|p| (p.orig.sheet, p.orig.split, p.text.clone()))
            .collect()
    }

    pub fn changed_pages(&self) -> usize {
        self.pages.iter().filter(|p| p.is_changed()).count()
    }

    /// Words changed, added and removed over all pages.
    pub fn totals(&self) -> Counts {
        let mut t = Counts::default();
        for p in &self.pages {
            t.changed += p.counts.changed;
            t.added += p.counts.added;
            t.removed += p.counts.removed;
        }
        t
    }

    pub fn unsure_total(&self) -> usize {
        self.pages.iter().map(PageEdit::unsure_count).sum()
    }

    /// The next page after `from` (wrapping round) that still has an unsure word.
    pub fn next_unsure(&self, from: usize) -> Option<usize> {
        let n = self.pages.len();
        (1..=n)
            .map(|d| (from + d) % n)
            .find(|&i| self.pages[i].unsure_count() > 0)
    }
}

/// Byte ranges of the words in `text` that the engine was unsure of. The words of the page and the
/// words of the text are matched one for one in reading order; when the numbers differ (the text
/// was changed since the words were laid) nothing is marked rather than the wrong words.
pub fn unsure_ranges(text: &str, shown: &PageText) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut tokens = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices() {
        match (c.is_whitespace(), start) {
            (false, None) => start = Some(i),
            (true, Some(s)) => {
                tokens.push(s..i);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        tokens.push(s..text.len());
    }
    if tokens.len() != shown.words.len() {
        return out;
    }
    for (r, w) in tokens.into_iter().zip(&shown.words) {
        if w.conf >= 0.0 && w.conf < UNSURE_BELOW && text[r.clone()] == w.text {
            out.push(r);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use legatorocr_core::Word;

    fn word(t: &str, x: u32, line: u32, conf: f32) -> Word {
        Word {
            text: t.into(),
            x,
            y: 10 + line * 40,
            w: 10 * t.chars().count() as u32,
            h: 30,
            conf,
            line,
        }
    }

    fn page(sheet: usize, half: Option<u8>, words: &[(&str, f32)]) -> PageText {
        let mut x = 0;
        let ws = words
            .iter()
            .map(|(t, c)| {
                let w = word(t, x, 0, *c);
                x += w.w + 10;
                w
            })
            .collect();
        PageText {
            words: ws,
            width: 600,
            height: 800,
            dpi: 300,
            sheet,
            split: half,
        }
    }

    #[test]
    fn a_page_starts_as_read_and_is_not_changed() {
        let r = Review::new(vec![page(0, None, &[("Salut", 95.0), ("lume", 40.0)])]);
        assert_eq!(r.pages[0].text, "Salut lume");
        assert!(!r.pages[0].is_changed());
        assert_eq!(r.unsure_total(), 1);
        assert!(!r.has_unsaved());
        assert_eq!(r.changed_pages(), 0);
        assert!(r.fixes().is_empty());
    }

    #[test]
    fn a_correction_waits_for_a_pause_then_reaches_the_words() {
        let mut r = Review::new(vec![page(2, Some(1), &[("Salut", 95.0), ("Iume", 40.0)])]);
        let t0 = Instant::now();
        r.pages[0].text = "Salut lume".into();
        r.edited(0, t0);
        assert!(r.has_unsaved());
        // still typing: the words are as read
        assert!(!r.relay(t0 + Duration::from_millis(100), false));
        assert_eq!(r.pages[0].shown.words[1].text, "Iume");
        // paused
        assert!(r.relay(t0 + RELAY_AFTER, false));
        assert_eq!(r.pages[0].shown.words[1].text, "lume");
        assert_eq!(
            r.pages[0].shown.words[1].conf, 100.0,
            "a word a person typed is sure"
        );
        assert_eq!(r.pages[0].counts.changed, 1);
        assert_eq!(r.unsure_total(), 0);
        assert!(r.pages[0].is_changed());
        assert_eq!(r.fixes(), vec![(2, Some(1), "Salut lume".to_string())]);
        // the files wait a little longer
        assert!(!r.save_due(t0 + RELAY_AFTER));
        assert!(r.save_due(t0 + SAVE_AFTER));
        // the original is never touched, so putting the old text back puts everything back
        r.pages[0].text = "Salut Iume".into();
        r.edited(0, t0);
        r.relay(t0, true);
        assert_eq!(r.pages[0].shown.words[1].text, "Iume");
        assert!(!r.pages[0].is_changed());
    }

    #[test]
    fn a_save_that_ran_during_typing_does_not_clear_the_newer_change() {
        let mut r = Review::new(vec![page(0, None, &[("a", 99.0)])]);
        let t = Instant::now();
        r.pages[0].text = "ab".into();
        r.edited(0, t);
        let rev = r.revision;
        r.pages[0].text = "abc".into();
        r.edited(0, t);
        r.saved(rev);
        assert!(r.has_unsaved(), "the save was of an older text");
        r.saved(r.revision);
        assert!(!r.has_unsaved());
    }

    #[test]
    fn the_timer_is_the_nearest_of_relaying_and_saving() {
        let mut r = Review::new(vec![page(0, None, &[("a", 99.0)])]);
        let t = Instant::now();
        assert_eq!(r.next_timer(t), None);
        r.pages[0].text = "b".into();
        r.edited(0, t);
        assert_eq!(r.next_timer(t), Some(RELAY_AFTER));
        r.relay(t + RELAY_AFTER, false);
        assert_eq!(
            r.next_timer(t + RELAY_AFTER),
            Some(SAVE_AFTER - RELAY_AFTER)
        );
    }

    #[test]
    fn the_next_unsure_page_wraps_round() {
        let r = Review::new(vec![
            page(0, None, &[("a", 90.0)]),
            page(1, None, &[("b", 10.0)]),
            page(2, None, &[("c", 90.0)]),
        ]);
        assert_eq!(r.next_unsure(0), Some(1));
        assert_eq!(
            r.next_unsure(1),
            Some(1),
            "wraps back to itself when it is the only one"
        );
        assert_eq!(r.next_unsure(2), Some(1));
        let none = Review::new(vec![page(0, None, &[("a", 90.0)])]);
        assert_eq!(none.next_unsure(0), None);
    }

    #[test]
    fn unsure_words_are_marked_by_where_they_stand_in_the_text() {
        let p = page(0, None, &[("Aceasta", 95.0), ("esfe", 30.0), ("ună", 20.0)]);
        let text = "Aceasta esfe ună";
        let r = unsure_ranges(text, &p);
        assert_eq!(
            r.iter().map(|r| &text[r.clone()]).collect::<Vec<_>>(),
            ["esfe", "ună"]
        );
        // multi-byte text: ranges are byte ranges on char boundaries
        let p = page(0, None, &[("ș", 10.0), ("ț", 99.0)]);
        let r = unsure_ranges("ș  ț", &p);
        assert_eq!(r, vec![0..2]);
        // the text no longer matches the words: nothing is marked
        let p = page(0, None, &[("a", 10.0), ("b", 10.0)]);
        assert!(unsure_ranges("a b c", &p).is_empty());
        // a word that was changed is not marked even if its slot was
        assert!(unsure_ranges("x b", &p).iter().all(|r| *r != (0..1)));
    }

    #[test]
    fn totals_add_up_over_pages() {
        let mut r = Review::new(vec![
            page(0, None, &[("a", 90.0), ("b", 90.0)]),
            page(1, None, &[("c", 90.0)]),
        ]);
        let t = Instant::now();
        r.pages[0].text = "x b".into();
        r.edited(0, t);
        r.pages[1].text = "c d".into();
        r.edited(1, t);
        r.relay(t, true);
        let c = r.totals();
        assert_eq!((c.changed, c.added, c.removed), (1, 1, 0));
        assert_eq!(r.changed_pages(), 2);
        assert_eq!(r.snapshot().len(), 2);
    }
}
