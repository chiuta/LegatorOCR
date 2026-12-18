//! Romanian printed in Cyrillic and in the "transition alphabet" (Cyrillic and Latin letters
//! mixed, roughly 1830-1860): a reading transliteration into today's Latin spelling, so that such
//! a text can be searched and read with Latin words (`Букурещи` is found as `București`).
//!
//! This is the text half only. Recognising the print is not part of LegatorOCR: its own engine
//! has no model for Romanian Cyrillic, and none was trained (no transcribed pages to train on).
//! Text that comes from elsewhere (a Tesseract Cyrillic model, a transcription) can be converted.
//!
//! The table follows the usual scholarly "interpretative" reading of the Romanian Cyrillic
//! alphabet; it is contextual where the old spelling is (`к` is `c`, but `ch` before `e`/`i`;
//! `ч` is `c` before `e`/`i` and `ci` elsewhere; `ѫ` is `î` at the start of a word and `â` inside).
//! Limits: it is a reading aid, not an edition. `ъ`/`ь` at the end of a word are dropped as mute,
//! which is wrong where they stood for a short `u`/`i` that today's spelling keeps; `ѣ` is always
//! `ea` (sometimes it is `e`); stress marks, breathings and the titlo are removed, so abbreviated
//! sacred names stay abbreviated; letters already Latin pass through unchanged.

fn front(c: Option<char>) -> bool {
    matches!(
        c.map(lower),
        Some('е' | 'и' | 'і' | 'ї' | 'ѣ' | 'ѥ' | 'ѵ' | 'e' | 'i')
    )
}

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn is_letter(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_alphabetic())
}

/// Latin for one lower-case Cyrillic letter in its context; `None` for anything else.
fn one(c: char, prev: Option<char>, next: Option<char>) -> Option<&'static str> {
    let start = !is_letter(prev);
    let end = !is_letter(next);
    Some(match c {
        'а' => "a",
        'б' => "b",
        'в' => "v",
        'г' => {
            if front(next) {
                "gh"
            } else {
                "g"
            }
        }
        'д' => "d",
        'е' | 'є' => "e",
        'ж' => "j",
        'ѕ' => "dz",
        'з' | 'ꙁ' => "z",
        'и' | 'і' | 'ї' | 'ѵ' => "i",
        'й' => "i",
        'к' => {
            if front(next) {
                "ch"
            } else {
                "c"
            }
        }
        'л' => "l",
        'м' => "m",
        'н' => "n",
        'о' | 'ѡ' | 'ѻ' => "o",
        'п' => "p",
        'р' => "r",
        'с' => "s",
        'т' => "t",
        'у' | 'ꙋ' | 'ȣ' | 'ѹ' => "u",
        'ф' | 'ѳ' => "f",
        'х' => "h",
        'ц' => "ț",
        'ч' => {
            if front(next) {
                "c"
            } else {
                "ci"
            }
        }
        'џ' => {
            if front(next) {
                "g"
            } else {
                "gi"
            }
        }
        'ш' => "ș",
        'щ' => "șt",
        'ъ' | 'ь' => {
            if end {
                ""
            } else {
                "ă"
            }
        }
        'ы' => "â",
        'ѫ' => {
            if start {
                "î"
            } else {
                "â"
            }
        }
        'ꙟ' | 'ↀ' => {
            if matches!(next.map(lower), Some('б' | 'п' | 'b' | 'p')) {
                "îm"
            } else {
                "în"
            }
        }
        'ѣ' => "ea",
        'ю' => "iu",
        'я' | 'ꙗ' | 'ѧ' => "ia",
        'ѥ' => "ie",
        'ѯ' => "x",
        'ѱ' => "ps",
        _ => return None,
    })
}

/// The text with every Cyrillic letter replaced; everything else (Latin letters, digits,
/// punctuation, line breaks) is kept. Combining marks that follow a Cyrillic letter are dropped.
pub fn transliterate(s: &str) -> String {
    let ch: Vec<char> = s.chars().filter(|c| !matches!(*c as u32, 0x0300..=0x036F | 0x0483..=0x0489 | 0x2DE0..=0x2DFF | 0xA66F..=0xA67D)).collect();
    let mut out = String::with_capacity(s.len());
    for (i, &c) in ch.iter().enumerate() {
        let (prev, next) = (i.checked_sub(1).map(|j| ch[j]), ch.get(i + 1).copied());
        match one(lower(c), prev, next) {
            Some(l) if c.is_uppercase() => {
                // "Щ" -> "Șt" in a word, "ȘT" when the word is in capitals
                let caps = next.is_some_and(|n| n.is_uppercase())
                    || (!is_letter(next) && prev.is_some_and(|p| p.is_uppercase()));
                if caps {
                    out.push_str(&l.to_uppercase());
                } else {
                    let mut it = l.chars();
                    if let Some(f) = it.next() {
                        out.extend(f.to_uppercase());
                        out.push_str(it.as_str());
                    }
                }
            }
            Some(l) => out.push_str(l),
            None => out.push(c),
        }
    }
    out
}

/// Share of the letters that are Cyrillic (0 when there are no letters).
pub fn cyrillic_share(s: &str) -> f32 {
    let (mut cyr, mut all) = (0u32, 0u32);
    for c in s.chars().filter(|c| c.is_alphabetic()) {
        all += 1;
        if matches!(c as u32, 0x0400..=0x052F | 0xA640..=0xA69F | 0x1C80..=0x1C8F) {
            cyr += 1;
        }
    }
    if all == 0 {
        0.0
    } else {
        cyr as f32 / all as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_come_out_in_todays_spelling() {
        for (c, l) in [
            ("Букурещи", "București"),
            ("карте", "carte"),
            ("кипъ", "chip"),
            ("геацъ", "gheaț"),
            ("чер", "cer"),
            ("чоаръ", "cioar"),
            ("џудецъ", "giudeț"),
            ("шкоалъ", "școal"),
            ("ѫмпърат", "împărat"),
            ("мѫнъ", "mân"),
            ("ꙟтру", "întru"),
            ("ꙟпърат", "împărat"),
            ("цѣра", "țeara"),
            ("ЦАРА РОМЫНѢСКЪ", "ȚARA ROMÂNEASC"),
            ("Щефан", "Ștefan"),
            ("ѯенофонт ши ѱалтире", "xenofont și psaltire"),
        ] {
            assert_eq!(transliterate(c), l, "{c}");
        }
    }

    #[test]
    fn the_rest_is_kept() {
        assert_eq!(
            transliterate("Tom. II, 1847 — паџина 12.\n"),
            "Tom. II, 1847 — pagina 12.\n"
        );
        // transition alphabet: Latin and Cyrillic letters in one word
        assert_eq!(transliterate("romѫnesk"), "românesk");
        assert_eq!(transliterate("а\u{0301}"), "a");
        assert_eq!(transliterate(""), "");
        assert!(
            cyrillic_share("карте") > 0.99
                && cyrillic_share("carte 12") == 0.0
                && cyrillic_share("12") == 0.0
        );
    }
}
