//! Words of any language, the same way for a thing and for a question (docs/architecture/search.md, «Words of any
//! language»). charabia splits a text by its script and normalizes each word: case, diacritics, the forms of letters.
//! rust-stemmers (Snowball) gives the word its stem, so «Лазаде» meets «Лазада» and «boards» meets «board». No word
//! lists of ours, and no household language either: a word's stems follow its own letters, so a thing written before
//! the household switched its language is still found after.
//!
//! - Cyrillic: Russian stems, the only Cyrillic ones Snowball has.
//! - Latin: English stems always, and the stems of the Latin language charabia tells (German, French, Spanish…), so
//!   a short question that tells no language still meets a long text that does.
//! - Greek, Arabic, Tamil: their own stems.
//! - Any other script: the word, and its first five letters as a second term.
//!
//! Every word keeps its normalized form as a term too: a name in any language meets itself. One letter rule is ours:
//! Cyrillic «ё» is «е», as Russian writes it half the time.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::LazyLock;

use charabia::{Language, Script, Tokenizer, TokenizerBuilder};
use rust_stemmers::{Algorithm, Stemmer};
use unicode_normalization::UnicodeNormalization;

/// What `terms` gives, by version: when it changes, each source's rows are written anew (mod.rs, `Search::fill`).
pub const VERSION: i64 = 1;

/// The Latin-script languages Snowball stems: the ones charabia is asked to tell apart (it tells none without a list).
const LATIN: &[Language] = &[
    Language::Eng,
    Language::Deu,
    Language::Fra,
    Language::Spa,
    Language::Ita,
    Language::Por,
    Language::Nld,
    Language::Swe,
    Language::Nob,
    Language::Dan,
    Language::Fin,
    Language::Hun,
    Language::Ron,
    Language::Tur,
];

/// A word of a script without a stemmer keeps this many first letters as a second term.
const PREFIX: usize = 5;

static TOKENIZER: LazyLock<Tokenizer<'static>> = LazyLock::new(|| {
    let mut builder = TokenizerBuilder::default();
    builder.allow_list(LATIN);
    builder.into_tokenizer()
});

/// One word of a text: where it stands (bytes of the text), and its terms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub at: Range<usize>,
    pub terms: Vec<String>,
}

/// The words of a text with their terms, in order.
pub fn words(text: &str) -> Vec<Word> {
    TOKENIZER
        .tokenize(text)
        .filter(|token| token.is_word() && !token.lemma().trim().is_empty())
        .map(|token| Word {
            at: token.byte_start..token.byte_end,
            terms: terms_of(token.lemma(), token.script, token.language),
        })
        .collect()
}

/// The terms of a text, each once, in the order they first come.
pub fn terms(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    words(text).into_iter().flat_map(|word| word.terms).filter(|term| seen.insert(term.clone())).collect()
}

/// A word's terms: its normalized form, then its stems or its first letters.
fn terms_of(lemma: &str, script: Script, language: Option<Language>) -> Vec<String> {
    // charabia leaves a letter and its mark apart where it keeps the mark («и» and the breve of «й»): put together
    // again, so the stemmer reads the word as it is written.
    let lemma: String = lemma.trim().nfc().collect();
    // «ё» is written as «е» as often as not: Russian writing does not tell them apart.
    let lemma = match script {
        Script::Cyrillic if lemma.contains('ё') => lemma.replace('ё', "е"),
        _ => lemma,
    };
    let lemma = lemma.as_str();
    let mut out = vec![lemma.to_string()];
    let mut add = |term: String| {
        if !term.is_empty() && !out.contains(&term) {
            out.push(term);
        }
    };
    let algorithms: Vec<Algorithm> = match script {
        Script::Cyrillic => vec![Algorithm::Russian],
        Script::Latin => {
            let mut algorithms = vec![Algorithm::English];
            if let Some(other) = language.and_then(latin_stemmer).filter(|other| *other != Algorithm::English) {
                algorithms.push(other);
            }
            algorithms
        }
        Script::Greek => vec![Algorithm::Greek],
        Script::Arabic if matches!(language, None | Some(Language::Ara)) => vec![Algorithm::Arabic],
        Script::Tamil => vec![Algorithm::Tamil],
        _ => Vec::new(),
    };
    if algorithms.is_empty() {
        if lemma.chars().count() > PREFIX && lemma.chars().any(char::is_alphabetic) {
            add(lemma.chars().take(PREFIX).collect());
        }
    } else {
        for algorithm in algorithms {
            add(Stemmer::create(algorithm).stem(lemma).into_owned());
        }
    }
    out
}

/// The Snowball stemmer of a Latin-script language charabia told.
fn latin_stemmer(language: Language) -> Option<Algorithm> {
    Some(match language {
        Language::Eng => Algorithm::English,
        Language::Deu => Algorithm::German,
        Language::Fra => Algorithm::French,
        Language::Spa => Algorithm::Spanish,
        Language::Ita => Algorithm::Italian,
        Language::Por => Algorithm::Portuguese,
        Language::Nld => Algorithm::Dutch,
        Language::Swe => Algorithm::Swedish,
        Language::Nob => Algorithm::Norwegian,
        Language::Dan => Algorithm::Danish,
        Language::Fin => Algorithm::Finnish,
        Language::Hun => Algorithm::Hungarian,
        Language::Ron => Algorithm::Romanian,
        Language::Tur => Algorithm::Turkish,
        _ => return None,
    })
}

/// A piece of a text around its first word that has one of the `wanted` terms: about `width` characters, cut between
/// words, «…» where cut, on one line. The text's start when no word has one.
pub fn snippet(text: &str, wanted: &HashSet<String>, width: usize) -> String {
    let around = if wanted.is_empty() {
        None
    } else {
        words(text)
            .into_iter()
            .find(|word| word.terms.iter().any(|term| wanted.contains(term)))
            .map(|word| word.at.start)
    };
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let at = around.map_or(0, |byte| chars.iter().position(|(start, _)| *start >= byte).unwrap_or(0));
    let mut start = at.saturating_sub(width / 3);
    let mut end = (start + width).min(chars.len());
    if end == chars.len() {
        start = end.saturating_sub(width);
    }
    // Between words: forward to a space at the start, back to one at the end.
    if start > 0 {
        if let Some(space) = (start..at.max(start)).find(|&i| chars[i].1.is_whitespace()) {
            start = space + 1;
        }
    }
    if end < chars.len() {
        if let Some(space) = (at.max(start)..end).rev().find(|&i| chars[i].1.is_whitespace()) {
            end = space;
        }
    }
    let piece: String = chars[start..end].iter().map(|(_, c)| *c).collect();
    let piece = piece.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }
    out.push_str(&piece);
    if end < chars.len() {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meet(document: &str, query: &str) -> bool {
        let document: HashSet<String> = terms(document).into_iter().collect();
        terms(query).iter().any(|term| document.contains(term))
    }

    #[test]
    fn the_forms_of_a_word_meet_in_russian_and_in_english() {
        assert!(meet("Найди платы на Лазаде", "лазада"));
        assert!(meet("Найди платы на Лазаде", "плата"));
        assert!(meet("Find boards on Lazada", "board"));
        assert!(meet("The boards were cheaper", "boarding") || meet("The boards were cheaper", "boards"));
        assert!(!meet("Найди платы на Лазаде", "погода"));
    }

    #[test]
    fn case_diacritics_and_yo_are_normalized() {
        assert!(meet("ЁЛКА в зале", "елка"));
        assert!(meet("Le café est fermé", "cafe"));
        assert!(meet("RASPBERRY Pi 5", "raspberry"));
    }

    #[test]
    fn a_language_without_a_stemmer_keeps_the_word_and_its_first_letters() {
        let terms = terms("მთავრობამ");
        assert!(terms.contains(&"მთავრობამ".to_string()), "{terms:?}");
        assert!(terms.contains(&"მთავრ".to_string()), "{terms:?}");
    }

    #[test]
    fn numbers_and_names_are_terms_as_they_are() {
        let terms = terms("Order 2040 from Lazada");
        assert!(terms.contains(&"2040".to_string()), "{terms:?}");
        assert!(terms.contains(&"lazada".to_string()), "{terms:?}");
    }

    #[test]
    fn a_snippet_stands_around_the_first_word_found_and_is_cut_between_words() {
        let text = "Сначала агент открыл сайт и долго выбирал. Потом он нашёл три платы на Лазаде: Raspberry Pi 5, \
                    Orange Pi 5 и Rock 5B. Дальше он сравнил их цены и написал отчёт.";
        let wanted: HashSet<String> = terms("лазада").into_iter().collect();
        let piece = snippet(text, &wanted, 60);
        assert!(piece.contains("Лазаде"), "{piece}");
        assert!(piece.starts_with('…') && piece.ends_with('…'), "{piece}");
        assert!(piece.chars().count() <= 62, "{piece}");
        assert_eq!(snippet("коротко", &wanted, 60), "коротко");
        assert!(snippet(text, &HashSet::new(), 30).starts_with("Сначала"));
    }
}
