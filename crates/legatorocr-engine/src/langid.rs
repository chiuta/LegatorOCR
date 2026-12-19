//! Which of a few languages a text is in, from how many of its words are the small, very frequent
//! words of that language (articles, prepositions, conjunctions, auxiliaries).
//!
//! It is meant for telling Romanian, English and French pages apart after they were read, not for
//! identifying any language: a text of fewer than a few words gives no answer. It tolerates reading
//! errors because the words it counts are short and common, and it folds accents so a page read
//! without its diacritics still counts.

/// Function words of the languages it knows, folded (lower case, no accents), by OCR language code.
const WORDS: &[(&str, &[&str])] = &[
    (
        "ron",
        &[
            "si", "in", "ca", "sa", "nu", "un", "o", "este", "sunt", "pentru", "din", "care",
            "mai", "se", "cu", "pe", "la", "de", "al", "ale", "lui", "sau", "dar", "prin", "dupa",
            "daca", "fost", "fi", "are", "au", "cel", "cea", "acest", "aceasta", "acestei", "fata",
            "intre", "poate", "doar", "foarte", "cum", "unde", "cand", "ei", "ele", "noi", "poti",
            "trebuie", "fiind", "toate", "dintre", "catre", "spre", "peste", "fara",
        ],
    ),
    (
        "eng",
        &[
            "the", "of", "and", "to", "in", "is", "that", "for", "with", "as", "on", "by", "this",
            "are", "be", "or", "from", "at", "an", "it", "was", "were", "which", "have", "has",
            "not", "may", "can", "after", "such", "their", "been", "will", "into", "also", "its",
            "these", "those", "when", "where", "who", "than", "they", "he", "she", "we", "you",
            "all", "any", "other", "more", "most", "must", "should", "would", "could", "about",
        ],
    ),
    (
        "fra",
        &[
            "le", "la", "les", "de", "des", "du", "et", "en", "un", "une", "que", "qui", "pour",
            "dans", "est", "sont", "par", "sur", "au", "aux", "ce", "ces", "avec", "ne", "pas",
            "plus", "ou", "leur", "leurs", "etre", "cette", "comme", "mais", "sans", "peut",
            "apres", "entre", "fait", "tout", "ainsi", "il", "elle", "ils", "elles", "nous",
            "vous", "sa", "son", "ses", "dont", "ont", "ete", "afin", "selon", "lors", "chaque",
        ],
    ),
];

/// Lower case, accents removed, anything that is not a letter dropped from both ends.
fn fold(w: &str) -> String {
    let mut o = String::with_capacity(w.len());
    for c in w.chars().flat_map(char::to_lowercase) {
        o.push(match c {
            'ă' | 'â' | 'à' | 'á' | 'ä' | 'å' => 'a',
            'î' | 'ï' | 'í' | 'ì' => 'i',
            'ș' | 'ş' | 'š' | 'ś' => 's',
            'ț' | 'ţ' => 't',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'ç' => 'c',
            'ô' | 'ö' | 'ó' | 'ò' => 'o',
            'û' | 'ü' | 'ú' | 'ù' => 'u',
            'ÿ' => 'y',
            c => c,
        });
    }
    o.trim_matches(|c: char| !c.is_alphabetic()).to_string()
}

/// How many of `words` are function words of `lang` (an OCR code such as `ron`), out of how many
/// words with at least one letter. `None` for a language it does not know.
pub fn counts<'a>(words: impl IntoIterator<Item = &'a str>, lang: &str) -> Option<(usize, usize)> {
    let set = WORDS.iter().find(|(l, _)| *l == lang)?.1;
    let (mut hits, mut total) = (0, 0);
    for w in words {
        let f = fold(w);
        if f.is_empty() {
            continue;
        }
        total += 1;
        if set.contains(&f.as_str()) {
            hits += 1;
        }
    }
    Some((hits, total))
}

/// Share of the words that are function words of `lang`, 0 to 1 (0 for no words or an unknown
/// language). Real running text scores about 0.3–0.5 in its own language and under 0.15 in the
/// others.
pub fn fit<'a>(words: impl IntoIterator<Item = &'a str>, lang: &str) -> f32 {
    match counts(words, lang) {
        Some((h, t)) if t > 0 => h as f32 / t as f32,
        _ => 0.0,
    }
}

/// The language of `text` among those it knows: its OCR code and the share of function words, when
/// there are at least `MIN_HITS` of them and the best language has half as many again as the next.
pub fn detect(text: &str) -> Option<(&'static str, f32)> {
    const MIN_HITS: usize = 3;
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut scored: Vec<(&'static str, usize, usize)> = WORDS
        .iter()
        .filter_map(|(l, _)| counts(words.iter().copied(), l).map(|(h, t)| (*l, h, t)))
        .collect();
    scored.sort_by_key(|b| std::cmp::Reverse(b.1));
    let (best, second) = (scored.first()?, scored.get(1)?);
    if best.1 < MIN_HITS || best.1 * 2 < second.1 * 3 {
        return None;
    }
    Some((best.0, best.1 as f32 / best.2.max(1) as f32))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RO: &str = "Recunoașterea diplomelor obținute în străinătate este un proces administrativ prin care se stabilește echivalența dintre un titlu de studii străin și cel românesc.";
    const EN: &str = "The recognition of qualifications obtained abroad is an administrative procedure that establishes whether a foreign degree corresponds to a national one.";
    const FR: &str = "La reconnaissance des diplômes obtenus à l'étranger est une procédure administrative qui établit si un titre étranger correspond à un titre national.";

    #[test]
    fn the_three_languages_are_told_apart() {
        assert_eq!(detect(RO).map(|d| d.0), Some("ron"));
        assert_eq!(detect(EN).map(|d| d.0), Some("eng"));
        assert_eq!(detect(FR).map(|d| d.0), Some("fra"));
    }

    #[test]
    fn a_page_read_without_diacritics_or_with_old_cedillas_still_counts() {
        let plain = "Recunoasterea diplomelor obtinute in strainatate este un proces prin care se stabileste echivalenta dintre un titlu de studii si cel romanesc, dupa ce dosarul este complet";
        assert_eq!(detect(plain).map(|d| d.0), Some("ron"));
        let cedilla =
            "Dosarul ş i foaia matricolă şi diploma sunt depuse pentru că ţinta este recunoaşterea";
        assert_eq!(detect(cedilla).map(|d| d.0), Some("ron"));
    }

    #[test]
    fn reading_errors_do_not_hide_the_language() {
        let noisy = "Tbe recognition ot qualifications obtained abroad Is an administrative procedure tbat establishes wbether a foreign degree corresponds to a national one and the committee may issue a certificate";
        assert_eq!(detect(noisy).map(|d| d.0), Some("eng"));
    }

    #[test]
    fn too_little_or_too_mixed_gives_no_answer() {
        assert_eq!(detect(""), None);
        assert_eq!(detect("12 34 56 78"), None);
        assert_eq!(detect("Salut"), None);
        // the same number of function words of two languages: no winner
        assert_eq!(detect("the of and le la les"), None);
    }

    #[test]
    fn fit_is_the_share_of_function_words_in_that_language() {
        let w: Vec<&str> = EN.split_whitespace().collect();
        let en = fit(w.iter().copied(), "eng");
        let ro = fit(w.iter().copied(), "ron");
        let fr = fit(w.iter().copied(), "fra");
        assert!(en > 0.2 && en > ro * 2.0 && en > fr * 2.0, "{en} {ro} {fr}");
        assert_eq!(fit(std::iter::empty(), "eng"), 0.0);
        assert_eq!(fit(["the"], "xxx"), 0.0, "an unknown language fits nothing");
        assert_eq!(counts(["(The", "end."], "eng"), Some((1, 2)));
    }
}
