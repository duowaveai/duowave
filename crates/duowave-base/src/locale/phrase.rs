//! The language of a phrase said or typed to the home (layer 6 of docs/plans/continuous-talk-b9-fixes.md): decided
//! once where the phrase comes in, by `decide`, and carried by the phrase, its origin and its work; nothing works it
//! out again. Where it came from (`Source`) goes with it, so a check reads why a phrase was taken as English.
//!
//! The order, the first that applies:
//! 1. the pack whose rule took the phrase (`matched`);
//! 2. the language the recognizer detected in the sound, never one it was told (`detected`);
//! 3. the one language of a recognition model that knows one: what it writes in (`model`);
//! 4. the text (`of_text`): its script, then a detector sure of it, the household's language when it writes that
//!    script, the first of the home's languages that does;
//! 5. the household's language; none set, Russian, as for every home from before the setting.
//!
//! A detector reads short phrases unsure («Стоп», «Громче», «Stop.», «Thank you.»), and its unsure guesses are often
//! wrong (a fairy tale asked in English read as French): only a sure reading counts.

use serde::{Deserialize, Serialize};
use whatlang::{Detector, Lang};

use super::{normalize, LANGUAGES, SOURCE};

/// Where a phrase's language came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// The pack whose rule took the phrase.
    Matched,
    /// The recognizer heard it in the sound.
    Detected,
    /// The recognition model knows this language only.
    Model,
    /// The script of the text: the household's language writes it, or it is the first of the home's that does.
    Letters,
    /// A detector was sure of it from the text, among the home's languages of its script.
    Detector,
    /// Nothing else told: the household's language.
    Household,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Matched => "matched",
            Source::Detected => "detected",
            Source::Model => "model",
            Source::Letters => "letters",
            Source::Detector => "detector",
            Source::Household => "household",
        }
    }

    pub fn parse(name: &str) -> Option<Source> {
        [Source::Matched, Source::Detected, Source::Model, Source::Letters, Source::Detector, Source::Household]
            .into_iter()
            .find(|source| source.as_str() == name)
    }
}

/// A phrase's language: its code and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    pub code: String,
    pub source: Source,
}

/// The language of a phrase, in the module's order. `matched`, `detected`, `model`: codes, where known.
pub fn decide(matched: Option<&str>, detected: Option<&str>, model: Option<&str>, text: &str) -> Language {
    let told = [(matched, Source::Matched), (detected, Source::Detected), (model, Source::Model)];
    if let Some((code, source)) = told.into_iter().find_map(|(code, source)| Some((code.and_then(normalize)?, source)))
    {
        return Language { code, source };
    }
    let household =
        super::text::household_now().and_then(|code| normalize(&code)).unwrap_or_else(|| SOURCE.to_string());
    let home = home_languages(&household);
    of_text(text, &household, &home).unwrap_or(Language { code: household, source: Source::Household })
}

/// The languages a home may speak: the ones it has packs for or may get (`packs::spoken`), the household's, Russian
/// and English.
pub fn home_languages(household: &str) -> Vec<String> {
    let mut home: Vec<String> = super::packs::global().spoken().into_iter().map(|spoken| spoken.code).collect();
    for code in [household, SOURCE, super::FALLBACK] {
        if !home.iter().any(|known| known == code) {
            home.push(code.to_string());
        }
    }
    home
}

/// What the text tells of its language among the `home` languages. Latin words beside words of another script are
/// names («Открой Clodie code», «Відкрий Safari»): the other script decides. In that script: a detector sure of it;
/// else the household's language when it writes that script; else the first of the home's languages that write it, in
/// the order of `LANGUAGES` (Russian for Cyrillic, English for Latin). A script no language of the home writes: the
/// same among all the languages we name. No letters: none.
pub fn of_text(text: &str, household: &str, home: &[String]) -> Option<Language> {
    let reading = reading_of(text);
    let script = whatlang::detect_script(&reading)?;
    let named = named_in(script);
    let mut candidates: Vec<&str> =
        named.iter().copied().filter(|code| home.iter().any(|known| known == code)).collect();
    if candidates.is_empty() {
        candidates = named;
    }
    if let Some(code) = sure_among(&reading, &candidates) {
        return Some(Language { code: code.to_string(), source: Source::Detector });
    }
    if writes(script, household) {
        return Some(Language { code: household.to_string(), source: Source::Letters });
    }
    candidates.first().map(|code| Language { code: code.to_string(), source: Source::Letters })
}

/// The language a line from outside a work is in, when it is surely not `expected` (layer 6's gate for outside text:
/// an agent's step, its end, its question against the work's language): written in a script `expected` does not
/// write, or read surely as another language of its script by a detector that knows every language we name. None:
/// it is in `expected`, or that cannot be told (no letters, an unsure reading, a language the detector does not know).
pub fn other_than(text: &str, expected: &str) -> Option<String> {
    let expected = normalize(expected)?;
    lang_of(&expected)?;
    let reading = reading_of(text);
    let script = whatlang::detect_script(&reading)?;
    let named = named_in(script);
    let sure = sure_among(&reading, &named);
    if !writes(script, &expected) {
        let first = named.first().map(|code| code.to_string());
        return Some(sure.map(str::to_string).or(first).unwrap_or_else(|| script.name().to_lowercase()));
    }
    sure.filter(|code| *code != expected).map(str::to_string)
}

/// What of a text tells its language: its words of a script other than Latin, when it has any (the Latin words beside
/// them are names: «Открой Clodie code», «Відкрий Safari»), else all of it.
fn reading_of(text: &str) -> String {
    let others: Vec<&str> =
        text.split_whitespace().filter(|word| word.chars().any(|c| c.is_alphabetic() && !latin(c))).collect();
    if others.is_empty() {
        text.to_string()
    } else {
        others.join(" ")
    }
}

/// Whether a language we name writes a script.
fn writes(script: whatlang::Script, code: &str) -> bool {
    lang_of(code).is_some_and(|lang| script.langs().contains(&lang))
}

/// The languages we name that write a script, in the order of `LANGUAGES`.
fn named_in(script: whatlang::Script) -> Vec<&'static str> {
    LANGUAGES.iter().map(|(code, ..)| *code).filter(|code| writes(script, code)).collect()
}

/// The language a detector reads surely in the text, among `candidates`. Unsure, or no candidate it knows: none.
fn sure_among(reading: &str, candidates: &[&str]) -> Option<&'static str> {
    let allowed: Vec<Lang> = candidates.iter().filter_map(|code| lang_of(code)).collect();
    if allowed.is_empty() {
        return None;
    }
    Detector::with_allowlist(allowed)
        .detect(reading)
        .filter(|info| info.is_reliable())
        .and_then(|info| code_of(info.lang()))
}

/// A letter of the Latin script: plain, with accents, and Vietnamese's.
fn latin(c: char) -> bool {
    c.is_ascii_alphabetic() || ('\u{00C0}'..='\u{024F}').contains(&c) || ('\u{1E00}'..='\u{1EFF}').contains(&c)
}

/// The detector's name of a language we name.
fn lang_of(code: &str) -> Option<Lang> {
    let (_, _, iso) = LANGUAGES.iter().find(|(known, ..)| *known == code)?;
    Lang::from_code(iso.as_ref()?.to_string())
}

/// Our code of a language the detector names.
fn code_of(lang: Lang) -> Option<&'static str> {
    LANGUAGES.iter().find(|(_, _, iso)| *iso == Some(lang.code())).map(|(code, ..)| *code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(codes: &[&str]) -> Vec<String> {
        codes.iter().map(|code| code.to_string()).collect()
    }

    fn read(text: &str, household: &str) -> (String, Source) {
        let fourteen = ["ru", "en", "bn", "de", "es", "fr", "hi", "id", "pt", "tl", "tr", "uk", "ur", "vi"];
        let language = of_text(text, household, &home(&fourteen)).expect("letters");
        (language.code, language.source)
    }

    /// The owner's checks 83 and 84 of 20.12: a short phrase is the household's when it writes its script, a sure
    /// reading is the detector's, and Latin names beside another script are names.
    #[test]
    fn a_phrase_s_text_is_read_by_its_script_a_sure_detector_and_the_household() {
        assert_eq!(read("Стоп", "ru"), ("ru".into(), Source::Letters));
        assert_eq!(
            read("продолжай", "en"),
            ("ru".into(), Source::Letters),
            "a typed Russian phrase in an English home"
        );
        assert_eq!(read("Открой Clodie code", "en"), ("ru".into(), Source::Letters), "the Latin words are names");
        assert_eq!(read("Відкрий Safari", "ru"), ("uk".into(), Source::Detector));
        assert_eq!(read("Stop.", "ru"), ("en".into(), Source::Letters));
        assert_eq!(read("Thank you.", "ru"), ("en".into(), Source::Letters));
        assert_eq!(read("Stop.", "de"), ("de".into(), Source::Letters), "the household writes Latin");
        assert_eq!(read("On screen reply to the last mail in mail.", "ru"), ("en".into(), Source::Detector));
        assert_eq!(read("Wie wird das Wetter morgen?", "en"), ("de".into(), Source::Detector));
        assert_eq!(
            read("Ich prüfe nun das API-Format und erstelle den Entwurf.", "ru"),
            ("de".into(), Source::Detector)
        );
        assert_eq!(read("read me a fairy tale about a dragon", "ru").0, "en", "an unsure reading is not taken");
        assert_eq!(read("Cảm ơn", "en"), ("vi".into(), Source::Detector));
        assert_eq!(of_text("123 !", "ru", &home(&["ru", "en"])), None, "no letters");
        assert_eq!(read("こんにちは", "en").0, "ja", "a script no language of the home writes");
    }

    /// Layer 6's gate (check 73 of 20.12: work 596, a Russian work, said «Ich prüfe nun das API-Format und erstelle
    /// den Entwurf.»): a line is another language's when its script is not the work's language's, or a detector that
    /// knows every language we name is sure of another; unsure, it is the work's.
    #[test]
    fn a_line_from_outside_is_another_language_s_only_when_that_is_sure() {
        assert_eq!(other_than("Ich prüfe nun das API-Format und erstelle den Entwurf.", "ru").as_deref(), Some("de"));
        assert_eq!(
            other_than("NASA-Server antwortet nicht über curl, ich versuche es erneut.", "ru").as_deref(),
            Some("de")
        );
        assert_eq!(other_than("Ich prüfe nun das API-Format und erstelle den Entwurf.", "en").as_deref(), Some("de"));
        assert_eq!(other_than("Found 18 hotels.", "ru").as_deref(), Some("en"), "another script: never the work's");
        assert_eq!(other_than("Нашёл 18 отелей в Лиссабоне, собираю карточку.", "en").as_deref(), Some("ru"));
        assert_eq!(other_than("Нашёл 18 отелей в Лиссабоне, собираю карточку.", "ru"), None);
        assert_eq!(other_than("Открыл Safari и ищу расписание.", "ru"), None, "Latin names in a Russian line");
        assert_eq!(other_than("Found the fares, comparing them now.", "en"), None);
        assert_eq!(other_than("Done.", "en"), None, "short and unsure: the work's");
        assert_eq!(other_than("123 !", "ru"), None, "no letters");
        assert_eq!(other_than("Знайшов вісімнадцять готелів у Лісабоні, збираю картку.", "ru").as_deref(), Some("uk"));
        assert_eq!(other_than("Найдено.", "kk"), None, "a language the detector does not know");
    }

    #[test]
    fn what_was_told_comes_before_the_text_and_says_so() {
        assert_eq!(
            decide(Some("de"), Some("en"), None, "lauter"),
            Language { code: "de".into(), source: Source::Matched }
        );
        assert_eq!(decide(None, Some("de-DE"), Some("ru"), "lauter").source, Source::Detected);
        assert_eq!(decide(None, None, Some("ru"), "lauter"), Language { code: "ru".into(), source: Source::Model });
        assert_eq!(decide(None, Some(""), None, "Громче").code, "ru", "a blank language is none");
        for source in [Source::Matched, Source::Detected, Source::Model, Source::Letters, Source::Detector] {
            assert_eq!(Source::parse(source.as_str()), Some(source));
        }
        assert_eq!(serde_json::to_string(&Source::Detector).unwrap(), "\"detector\"");
    }
}
