//! The languages by name, and what a voice needs to know of a text: in which letters it is read, how a number's word
//! ends. Tables and letters only. Which language a home speaks, and which one a phrase is in, the program says
//! ([`crate::program::Program`]).

pub use duowave_hearing::language::normalize;

/// The languages we name: the packs' and a few more, by code, with the name in English and the detector's code
/// (ISO 639-3), where it has one. Russian and English first: of the languages of a script, the first is taken when the
/// text says no more (DuoWave's `locale::phrase`).
pub const LANGUAGES: [(&str, &str, Option<&str>); 24] = [
    ("ru", "Russian", Some("rus")),
    ("en", "English", Some("eng")),
    ("ar", "Arabic", Some("ara")),
    ("bn", "Bengali", Some("ben")),
    ("de", "German", Some("deu")),
    ("es", "Spanish", Some("spa")),
    ("fr", "French", Some("fra")),
    ("hi", "Hindi", Some("hin")),
    ("id", "Indonesian", Some("ind")),
    ("it", "Italian", Some("ita")),
    ("ja", "Japanese", Some("jpn")),
    ("kk", "Kazakh", None),
    ("ko", "Korean", Some("kor")),
    ("nl", "Dutch", Some("nld")),
    ("pl", "Polish", Some("pol")),
    ("pt", "Portuguese", Some("por")),
    ("th", "Thai", Some("tha")),
    ("tl", "Tagalog", Some("tgl")),
    ("tr", "Turkish", Some("tur")),
    ("uk", "Ukrainian", Some("ukr")),
    ("ur", "Urdu", Some("urd")),
    ("uz", "Uzbek", Some("uzb")),
    ("vi", "Vietnamese", Some("vie")),
    ("zh", "Chinese", Some("cmn")),
];

/// A language's name in English, for the rules DuoWave writes for models in English («Answer in Russian»): the
/// languages of `LANGUAGES`; another code — the code itself.
pub fn english_name(code: &str) -> String {
    let Some(code) = normalize(code) else { return code.trim().to_string() };
    match LANGUAGES.iter().find(|(known, ..)| *known == code) {
        Some((_, name, _)) => name.to_string(),
        None => code,
    }
}

/// A letter of the Cyrillic block.
fn cyrillic(c: char) -> bool {
    ('\u{0400}'..='\u{04FF}').contains(&c)
}

/// Russian or English by the letters: more Cyrillic than Latin — `ru`, more Latin — `en`; neither — none.
pub fn letters(text: &str) -> Option<&'static str> {
    let (mut cyrillic, mut latin) = (0usize, 0usize);
    for c in text.chars() {
        if self::cyrillic(c) {
            cyrillic += 1;
        } else if c.is_ascii_alphabetic() {
            latin += 1;
        }
    }
    match (cyrillic, latin) {
        (0, 0) => None,
        (cyrillic, latin) if cyrillic >= latin => Some("ru"),
        _ => Some("en"),
    }
}

/// In which letters a voice reads a phrase, `ru` or `en`: the words tell, not the count of letters. A Cyrillic word
/// written small, or a Cyrillic first word, is a phrase in Cyrillic whatever Latin names stand in it — «Играет Daft Punk»;
/// an English voice reads none of it, a Russian one says the names. Cyrillic names alone leave a Latin phrase Latin —
/// "Playing Кино". Neither — none.
pub fn letters_to_read(text: &str) -> Option<&'static str> {
    let mut words = text
        .split(|c: char| !c.is_alphabetic())
        .filter(|word| word.chars().any(|c| cyrillic(c) || c.is_ascii_alphabetic()));
    let in_cyrillic = |word: &str| word.chars().any(cyrillic);
    let first = words.next()?;
    if in_cyrillic(first) {
        return Some("ru");
    }
    let small = |word: &str| word.chars().all(char::is_lowercase);
    Some(if words.any(|word| in_cyrillic(word) && small(word)) { "ru" } else { "en" })
}

/// The Russian plural of `n`: one, few (2–4) or many.
pub fn plural<'a>(n: i64, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    let tens = n % 100;
    let units = n % 10;
    if (11..=14).contains(&tens) {
        return many;
    }
    if units == 1 {
        return one;
    }
    if (2..=4).contains(&units) {
        return few;
    }
    many
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phrase_is_read_in_the_letters_of_its_words_and_not_of_the_names_in_it() {
        for phrase in [
            "Играет Daft Punk.",
            "Daft Punk играет на кухне",
            "Включаю плейлист lofi beats",
            "Открываю youtube.com",
            "Привет",
        ] {
            assert_eq!(letters_to_read(phrase), Some("ru"), "{phrase}");
        }
        for phrase in ["Playing Daft Punk, 2 songs.", "Playing Кино.", "iPhone found", "Que hora es"] {
            assert_eq!(letters_to_read(phrase), Some("en"), "{phrase}");
        }
        assert_eq!(letters_to_read("12:30"), None);
        assert_eq!(letters_to_read("नमस्ते"), None);
    }

    #[test]
    fn a_language_is_named_in_english() {
        assert_eq!(english_name("ru"), "Russian");
        assert_eq!(english_name("en-GB"), "English");
        assert_eq!(english_name("xx"), "xx", "an unknown code stays itself");
    }
}
