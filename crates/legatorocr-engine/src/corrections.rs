//! Put a hand-corrected text (from `--proof-sheet`, pages separated by a form feed) back onto
//! the recognised words of each page, so the PDF text layer, the plain text and hOCR carry the
//! corrections while every word keeps a box.
//!
//! The corrected page is compared with the recognised words, in the order the text output lists them, by a longest
//! common subsequence of whole tokens. Between two equal tokens the differing stretch of
//! `k` old words and `m` new tokens is resolved so: the first `min(k, m)` old words take the
//! new texts one by one; surplus old words are dropped; surplus new tokens share the box of the
//! last old word in proportion to their length; with no old word in the stretch the new tokens
//! take the box of the neighbouring word (the text layer is invisible, so overlap is harmless).
//! This is a heuristic: a box is only as exact as the one-to-one pairing. A page whose corrected
//! text is empty is left as recognised, and pages beyond the corrected file are untouched.

use legatorocr_core::Word;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

static PAGES: Mutex<Option<Vec<String>>> = Mutex::new(None);
/// Corrected text keyed by where the page came from: `(sheet, 0 = whole sheet, 1 = left half,
/// 2 = right half)`. A sheet that is cut in two gives two pages with the same sheet number, which
/// the list above cannot tell apart.
type Keyed = HashMap<(usize, u8), String>;
static KEYED: Mutex<Option<Keyed>> = Mutex::new(None);
static CHANGED: AtomicUsize = AtomicUsize::new(0);
static ADDED: AtomicUsize = AtomicUsize::new(0);
static REMOVED: AtomicUsize = AtomicUsize::new(0);

/// Largest `old × new` table the alignment will build in one piece (words per page squared). A
/// bigger page is first cut at the words that occur once on each side (see `large_matches`), so a
/// correction is never dropped just because the page is dense.
const MAX_CELLS: usize = 4_000_000;

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Counts {
    pub changed: usize,
    pub added: usize,
    pub removed: usize,
}

/// Load the corrected text; pages are separated by a form feed.
pub fn set(text: &str) {
    let mut pages: Vec<String> = text.split('\x0c').map(str::to_string).collect();
    // a trailing form feed after the last page is not another page
    if pages.len() > 1 && pages.last().is_some_and(|p| p.trim().is_empty()) {
        pages.pop();
    }
    *PAGES.lock().unwrap() = Some(pages);
}

/// Load corrected text for pages named by their origin: `(sheet, half of a cut sheet, text)`.
/// A page that is not listed is left as recognised. Replaces what [`set`] loaded.
pub fn set_keyed(pages: Vec<(usize, Option<u8>, String)>) {
    let m: Keyed = pages
        .into_iter()
        .map(|(sheet, half, t)| ((sheet, half.map_or(0, |h| h.min(1) + 1)), t))
        .collect();
    *PAGES.lock().unwrap() = None;
    *KEYED.lock().unwrap() = Some(m);
}

/// Forget the corrected text and the totals (the window applies it to one export only).
pub fn clear() {
    *PAGES.lock().unwrap() = None;
    *KEYED.lock().unwrap() = None;
    CHANGED.store(0, Ordering::Relaxed);
    ADDED.store(0, Ordering::Relaxed);
    REMOVED.store(0, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    PAGES.lock().unwrap().is_some() || KEYED.lock().unwrap().is_some()
}

/// How many pages the loaded text has.
pub fn page_count() -> usize {
    PAGES.lock().unwrap().as_ref().map_or(0, Vec::len)
}

/// Totals over all pages so far.
pub fn totals() -> Counts {
    Counts {
        changed: CHANGED.load(Ordering::Relaxed),
        added: ADDED.load(Ordering::Relaxed),
        removed: REMOVED.load(Ordering::Relaxed),
    }
}

/// Apply the corrected text of the page that came from sheet `index` (0-based), `half` being which
/// half of a cut sheet it is. With text loaded by [`set_keyed`] the page is looked up by both;
/// otherwise this is [`apply`] on the sheet number.
pub fn apply_page(index: usize, half: Option<u8>, words: Vec<Word>) -> Vec<Word> {
    let keyed = KEYED
        .lock()
        .unwrap()
        .as_ref()
        .map(|m| m.get(&(index, half.map_or(0, |h| h.min(1) + 1))).cloned());
    match keyed {
        None => apply(index, words),
        Some(None) => words,
        Some(Some(text)) => {
            let (out, c) = align(words, &text);
            CHANGED.fetch_add(c.changed, Ordering::Relaxed);
            ADDED.fetch_add(c.added, Ordering::Relaxed);
            REMOVED.fetch_add(c.removed, Ordering::Relaxed);
            out
        }
    }
}

/// Apply the corrected text of page `index` (0-based) to its words.
pub fn apply(index: usize, words: Vec<Word>) -> Vec<Word> {
    let text = match PAGES.lock().unwrap().as_ref().and_then(|p| p.get(index)) {
        Some(t) => t.clone(),
        None => return words,
    };
    let (out, c) = align(words, &text);
    CHANGED.fetch_add(c.changed, Ordering::Relaxed);
    ADDED.fetch_add(c.added, Ordering::Relaxed);
    REMOVED.fetch_add(c.removed, Ordering::Relaxed);
    out
}

/// The alignment itself (pure).
pub fn align(words: Vec<Word>, corrected: &str) -> (Vec<Word>, Counts) {
    let new_t: Vec<&str> = corrected.split_whitespace().collect();
    if new_t.is_empty() || words.is_empty() {
        return (words, Counts::default());
    }
    // the text file lists the words in the order the engine produced them (`words_to_text`), so
    // that is the order to compare in, not a re-sorted one: with another order words that moved
    // would be dropped and added again
    let order: Vec<usize> = (0..words.len()).collect();
    let n = order.len();
    let m = new_t.len();
    let old_t: Vec<&str> = order.iter().map(|&i| words[i].text.as_str()).collect();
    let mut matches = if n.saturating_mul(m) <= MAX_CELLS {
        lcs_matches(&old_t, &new_t)
    } else {
        large_matches(&old_t, &new_t)
    };
    matches.push((n, m)); // sentinel: the stretch after the last match

    // replacement words per old word (by original index); None = keep as it is
    let mut repl: Vec<Option<Vec<Word>>> = vec![None; words.len()];
    let mut counts = Counts::default();
    let (mut a, mut c) = (0usize, 0usize);
    for &(mi, mj) in &matches {
        let (k, mm) = (mi - a, mj - c);
        if k > 0 || mm > 0 {
            gap(
                &words,
                &order,
                a,
                k,
                &new_t[c..c + mm],
                &mut repl,
                &mut counts,
            );
        }
        a = mi + 1;
        c = mj + 1;
    }
    let mut out = Vec::with_capacity(words.len());
    for (idx, wd) in words.into_iter().enumerate() {
        match repl[idx].take() {
            None => out.push(wd),
            Some(list) => out.extend(list),
        }
    }
    (out, counts)
}

/// Longest common subsequence of whole tokens: the index pairs `(old, new)` that stay.
fn lcs_matches(old_t: &[&str], new_t: &[&str]) -> Vec<(usize, usize)> {
    let (n, m) = (old_t.len(), new_t.len());
    // longest common subsequence table, suffix form
    let w = m + 1;
    let mut dp = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i * w + j] = if old_t[i] == new_t[j] {
                dp[(i + 1) * w + j + 1] + 1
            } else {
                dp[(i + 1) * w + j].max(dp[i * w + j + 1])
            };
        }
    }
    let mut matches: Vec<(usize, usize)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if old_t[i] == new_t[j] {
            matches.push((i, j));
            i += 1;
            j += 1;
        } else if dp[(i + 1) * w + j] >= dp[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    matches
}

/// The matches for a page too large for one table: the words both texts share at the start and at
/// the end, then the middle cut at words that occur exactly once on each side and keep their order
/// (the anchors), each stretch between two anchors solved by itself. A stretch that is still too
/// large and has no anchor keeps no match, so its words are replaced one by one in order: the
/// corrected text is kept, only the boxes under it are less exact.
fn large_matches(old_t: &[&str], new_t: &[&str]) -> Vec<(usize, usize)> {
    let (n, m) = (old_t.len(), new_t.len());
    let mut out = Vec::new();
    let mut p = 0;
    while p < n && p < m && old_t[p] == new_t[p] {
        out.push((p, p));
        p += 1;
    }
    let mut q = 0;
    while q < n - p && q < m - p && old_t[n - 1 - q] == new_t[m - 1 - q] {
        q += 1;
    }
    stretch_matches(&old_t[p..n - q], &new_t[p..m - q], p, p, &mut out);
    out.extend((0..q).map(|t| (n - q + t, m - q + t)));
    out
}

fn stretch_matches(
    old_t: &[&str],
    new_t: &[&str],
    old_at: usize,
    new_at: usize,
    out: &mut Vec<(usize, usize)>,
) {
    if old_t.is_empty() || new_t.is_empty() {
        return;
    }
    if old_t.len().saturating_mul(new_t.len()) <= MAX_CELLS {
        out.extend(
            lcs_matches(old_t, new_t)
                .into_iter()
                .map(|(i, j)| (i + old_at, j + new_at)),
        );
        return;
    }
    // words that occur once in each text and so can only mean each other
    let mut once_old: HashMap<&str, Option<usize>> = HashMap::new();
    for (i, t) in old_t.iter().enumerate() {
        once_old
            .entry(t)
            .and_modify(|v| *v = None)
            .or_insert(Some(i));
    }
    let mut once_new: HashMap<&str, Option<usize>> = HashMap::new();
    for (j, t) in new_t.iter().enumerate() {
        once_new
            .entry(t)
            .and_modify(|v| *v = None)
            .or_insert(Some(j));
    }
    let mut pairs: Vec<(usize, usize)> = once_old
        .iter()
        .filter_map(|(t, i)| Some((((*i)?), (*once_new.get(t)?)?)))
        .collect();
    pairs.sort_unstable();
    let chain = longest_rising(&pairs);
    if chain.is_empty() {
        return;
    }
    let (mut a, mut b) = (0, 0);
    for &(i, j) in &chain {
        stretch_matches(&old_t[a..i], &new_t[b..j], old_at + a, new_at + b, out);
        out.push((old_at + i, new_at + j));
        a = i + 1;
        b = j + 1;
    }
    stretch_matches(&old_t[a..], &new_t[b..], old_at + a, new_at + b, out);
}

/// From pairs sorted by their first number, the longest run whose second numbers rise.
fn longest_rising(pairs: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut tails: Vec<usize> = Vec::new(); // index into `pairs` ending the best run of each length
    let mut prev: Vec<Option<usize>> = vec![None; pairs.len()];
    for (k, &(_, j)) in pairs.iter().enumerate() {
        let at = tails.partition_point(|&t| pairs[t].1 < j);
        if at > 0 {
            prev[k] = Some(tails[at - 1]);
        }
        if at == tails.len() {
            tails.push(k);
        } else {
            tails[at] = k;
        }
    }
    let mut run = Vec::new();
    let mut cur = tails.last().copied();
    while let Some(k) = cur {
        run.push(pairs[k]);
        cur = prev[k];
    }
    run.reverse();
    run
}

fn with_text(w: &Word, text: &str) -> Word {
    Word {
        text: text.to_string(),
        conf: 100.0,
        ..w.clone()
    }
}

/// Resolve one stretch: old words `order[a..a+k]`, new tokens `new`.
fn gap(
    words: &[Word],
    order: &[usize],
    a: usize,
    k: usize,
    new: &[&str],
    repl: &mut [Option<Vec<Word>>],
    counts: &mut Counts,
) {
    let m = new.len();
    if k == 0 {
        // pure insertion: use the neighbouring word's box (previous, else next)
        let anchor = if a > 0 { order[a - 1] } else { order[a] };
        let list = repl[anchor].get_or_insert_with(|| vec![words[anchor].clone()]);
        for t in new {
            list.push(with_text(&words[anchor], t));
        }
        counts.added += m;
        return;
    }
    let paired = k.min(m);
    for p in 0..paired {
        let idx = order[a + p];
        let is_last_paired_with_surplus = p + 1 == paired && m > k;
        if is_last_paired_with_surplus {
            // this old word takes the remaining tokens, sharing its box by length
            let toks = &new[p..];
            let total: usize = toks.iter().map(|t| t.chars().count().max(1)).sum();
            let wd = &words[idx];
            let (mut x, mut used) = (wd.x, 0usize);
            let mut list = Vec::with_capacity(toks.len());
            for (q, t) in toks.iter().enumerate() {
                let len = t.chars().count().max(1);
                used += len;
                let end = if q + 1 == toks.len() {
                    wd.x + wd.w
                } else {
                    wd.x + (wd.w as u64 * used as u64 / total as u64) as u32
                };
                let mut nw = with_text(wd, t);
                nw.x = x;
                nw.w = end.saturating_sub(x).max(1);
                x = end;
                list.push(nw);
            }
            counts.changed += 1;
            counts.added += toks.len() - 1;
            repl[idx] = Some(list);
        } else {
            counts.changed += 1;
            repl[idx] = Some(vec![with_text(&words[idx], new[p])]);
        }
    }
    for p in paired..k {
        repl[order[a + p]] = Some(Vec::new());
        counts.removed += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, x: u32, line: u32) -> Word {
        Word {
            text: text.into(),
            x,
            y: 10 + line * 40,
            w: 10 * text.chars().count() as u32,
            h: 30,
            conf: 50.0,
            line,
        }
    }

    fn page(texts: &[&str]) -> Vec<Word> {
        let mut x = 0;
        texts
            .iter()
            .map(|t| {
                let w = word(t, x, 0);
                x += w.w + 10;
                w
            })
            .collect()
    }

    fn texts(w: &[Word]) -> Vec<&str> {
        w.iter().map(|w| w.text.as_str()).collect()
    }

    #[test]
    fn same_text_changes_nothing() {
        let w = page(&["a", "bb", "ccc"]);
        let (o, c) = align(w.clone(), "a bb\nccc  ");
        assert_eq!(o, w);
        assert_eq!(c, Counts::default());
    }

    #[test]
    fn substitution_keeps_the_box_and_marks_it_checked() {
        let w = page(&["cartea", "esle", "buna"]);
        let (o, c) = align(w.clone(), "cartea este buna");
        assert_eq!(texts(&o), ["cartea", "este", "buna"]);
        assert_eq!(
            (o[1].x, o[1].y, o[1].w, o[1].h),
            (w[1].x, w[1].y, w[1].w, w[1].h)
        );
        assert_eq!(o[1].conf, 100.0);
        assert_eq!(o[0].conf, 50.0, "an untouched word keeps its confidence");
        assert_eq!(
            c,
            Counts {
                changed: 1,
                added: 0,
                removed: 0
            }
        );
    }

    #[test]
    fn deleted_word_is_dropped() {
        let (o, c) = align(page(&["un", "zgomot", "text"]), "un text");
        assert_eq!(texts(&o), ["un", "text"]);
        assert_eq!(
            c,
            Counts {
                changed: 0,
                added: 0,
                removed: 1
            }
        );
    }

    #[test]
    fn inserted_word_takes_the_neighbour_box() {
        let w = page(&["un", "text"]);
        let (o, c) = align(w.clone(), "un mic text");
        assert_eq!(texts(&o), ["un", "mic", "text"]);
        assert_eq!((o[1].x, o[1].w), (w[0].x, w[0].w));
        assert_eq!(
            c,
            Counts {
                changed: 0,
                added: 1,
                removed: 0
            }
        );
    }

    #[test]
    fn one_word_split_in_two_shares_its_box() {
        let w = page(&["unmic", "text"]);
        let (o, c) = align(w.clone(), "un mic text");
        assert_eq!(texts(&o), ["un", "mic", "text"]);
        assert_eq!(o[0].x, w[0].x);
        assert_eq!(o[0].x + o[0].w, o[1].x, "the pieces touch");
        assert_eq!(o[1].x + o[1].w, w[0].x + w[0].w, "and fill the old box");
        assert!(o[0].w < o[1].w, "shared by length: 2 letters against 3");
        assert_eq!(
            c,
            Counts {
                changed: 1,
                added: 1,
                removed: 0
            }
        );
    }

    #[test]
    fn compares_in_the_order_the_text_output_lists_the_words() {
        // vector order a, b, c although `c` sits on line 0 to the right of `a`: the text file reads
        // "a b c", so nothing may change (a sort by line and x would drop and re-add words)
        let w = vec![word("a", 0, 0), word("b", 0, 1), word("c", 50, 0)];
        let (o, c) = align(w.clone(), "a b c");
        assert_eq!(o, w);
        assert_eq!(c, Counts::default());
        let (o, c) = align(vec![word("doi", 100, 0), word("unu", 0, 0)], "doi 2");
        assert_eq!(texts(&o), ["doi", "2"]);
        assert_eq!(c.changed, 1);
    }

    /// A dense page: more than `MAX_CELLS` word pairs. Every correction must still arrive, with the
    /// untouched words and their boxes as they were.
    #[test]
    fn a_page_too_dense_for_one_table_still_takes_its_corrections() {
        let n = 3000;
        let toks: Vec<String> = (0..n).map(|i| format!("w{i}")).collect();
        let refs: Vec<&str> = toks.iter().map(String::as_str).collect();
        let w = page(&refs);
        assert!(n * n > MAX_CELLS);
        let mut edited: Vec<String> = toks.clone();
        edited[5] = "primul".into();
        edited[1500] = "mijloc".into();
        edited.remove(2990);
        edited.insert(10, "nou".into());
        let (out, c) = align(w.clone(), &edited.join(" "));
        let got: Vec<&str> = out.iter().map(|x| x.text.as_str()).collect();
        let want: Vec<&str> = edited.iter().map(String::as_str).collect();
        assert_eq!(got, want);
        assert_eq!((c.changed, c.added, c.removed), (2, 1, 1));
        // a word nobody touched keeps its own box
        let before = w.iter().find(|x| x.text == "w2000").unwrap();
        let after = out.iter().find(|x| x.text == "w2000").unwrap();
        assert_eq!((before.x, before.y, before.w), (after.x, after.y, after.w));
    }

    #[test]
    fn a_dense_page_replaced_by_other_words_keeps_the_new_text() {
        let n = 2500;
        let toks: Vec<String> = (0..n).map(|i| format!("a{i}")).collect();
        let refs: Vec<&str> = toks.iter().map(String::as_str).collect();
        let w = page(&refs);
        let other: Vec<String> = (0..n).map(|i| format!("b{i}")).collect();
        let (out, c) = align(w, &other.join(" "));
        let got: Vec<&str> = out.iter().map(|x| x.text.as_str()).collect();
        let want: Vec<&str> = other.iter().map(String::as_str).collect();
        assert_eq!(
            got, want,
            "the text is the person's even when the boxes cannot be matched"
        );
        assert_eq!(c.changed, n);
    }

    #[test]
    fn empty_or_missing_corrections_leave_the_page() {
        let w = page(&["a", "b"]);
        assert_eq!(align(w.clone(), "  \n ").0, w);
        assert_eq!(align(Vec::new(), "x y").0, Vec::new());
        set("a b\x0cc d\x0c");
        assert_eq!(
            page_count(),
            2,
            "a form feed after the last page is not a page"
        );
        assert_eq!(apply(5, w.clone()), w, "a page past the file is untouched");
        clear();
        // text named by origin: the two halves of a cut sheet each keep their own
        set_keyed(vec![
            (3, Some(0), "L1 L2".into()),
            (3, Some(1), "R1 R2".into()),
            (4, None, "w z".into()),
        ]);
        assert!(enabled());
        let a = page(&["a", "b"]);
        assert_eq!(texts(&apply_page(3, Some(0), a.clone())), ["L1", "L2"]);
        assert_eq!(texts(&apply_page(3, Some(1), a.clone())), ["R1", "R2"]);
        assert_eq!(texts(&apply_page(4, None, a.clone())), ["w", "z"]);
        assert_eq!(
            apply_page(5, None, a.clone()),
            a,
            "a page not listed is as recognised"
        );
        assert_eq!(
            apply_page(3, None, a.clone()),
            a,
            "a whole sheet is not its halves"
        );
        assert_eq!(totals().changed, 6);
        clear();
        assert!(!enabled());
        // without keyed text it is the plain list, by sheet
        set("p q\x0cr s");
        assert_eq!(texts(&apply_page(1, Some(1), a.clone())), ["r", "s"]);
        clear();
    }
}
