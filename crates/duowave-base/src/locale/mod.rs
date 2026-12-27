//! The languages of the household and of a request (docs/plans/i18n.md).
//!
//! - The household's language — the setting `language`: what runs with nobody at a screen speaks it (the apps' code
//!   reads it as `host.i18n.locale`, schedules, notices). Set at the first setup and in «Настройки» → «Язык».
//! - A request's language — the panel's `Accept-Language`: the views of the apps (their titles, descriptions, the
//!   titles of their settings) answer in it. It lives for the request's task (`request_language`, a middleware), so
//!   any view built while answering reads it without a parameter through every call.
//! - `GET /api/v1/language` → `{language, speech}` — open: the sign-in screen shows the household's language before
//!   anyone signs in. `speech`: the languages a home may speak, `[{code, status}]`, `ru` and `en` first — the ones with
//!   the commands' pack in use and the ones our server has packs of («Настройки» → «Язык речи дома»).
//!   `PUT … {language}` — whoever may edit the settings; a new language wakes the packs' refresh, so its packs come now.
//!   `panel`: the panel's languages besides ru and en, `[{code, status, here}]` (`panel.rs`: their modules and the hold).
//!
//! The order to look for a text in: the request's language (else the household's), English, the household's, then the
//! package's own. No language or no translation — English.

pub mod country;
pub mod packs;
pub mod panel;
pub mod phrase;
pub mod text;

/// The keys of the gateway's words, a module per area, and the built-in catalogs (written by build.rs from
/// gateway/locales).
pub mod keys {
    include!(concat!(env!("OUT_DIR"), "/locale_keys.rs"));
}

use std::sync::Arc;

use axum::extract::Request;
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use serde::Serialize;
use serde_json::Value;

use crate::core::identity::permissions::SETTINGS_EDIT;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Provides, RouteState, Uses};
use crate::settings::definitions::{FIRST_LANGUAGE, LANGUAGE, LANGUAGE_GUESSED};
use crate::settings::SettingsService;

/// The language every package falls back to after the request's and the household's.
pub const FALLBACK: &str = "en";

/// The language of texts that say nothing of theirs: the gateway's own and a package without `languages`.
pub const SOURCE: &str = "ru";

tokio::task_local! {
    static REQUEST: Option<String>;
}

/// A language code as we keep it: the primary subtag of a BCP 47 tag, lower case — `en-GB` → `en`; not a language
/// (`*`, a number, a word) — none.
pub fn normalize(tag: &str) -> Option<String> {
    let base = tag.trim().split(['-', '_']).next()?.to_ascii_lowercase();
    ((2..=3).contains(&base.len()) && base.chars().all(|c| c.is_ascii_lowercase())).then_some(base)
}

/// The languages we name: the packs' and a few more, by code, with the name in English and the detector's code
/// (ISO 639-3, `locale/phrase.rs`), where it has one. Russian and English first: of the languages of a script, the
/// first is taken when the text says no more (`phrase::of_text`).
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

/// A character of a word: a letter, a digit, or a mark on a letter. `char::is_alphanumeric` leaves out the marks that
/// are not letters themselves (Devanagari's and Bengali's virama and nukta, a combining accent), and a Hindi word falls
/// apart without them: «अलार्म» → «अल», «र», «म».
pub fn word_char(c: char) -> bool {
    static MARK: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"^\p{M}$").expect("a valid pattern"));
    c.is_alphanumeric() || MARK.is_match(c.encode_utf8(&mut [0; 4]))
}

/// The first language of an `Accept-Language` header by its weight: `en-US,en;q=0.9,ru;q=0.8` → `en`.
pub fn from_accept(header: &str) -> Option<String> {
    let mut best: Option<(f32, String)> = None;
    for part in header.split(',') {
        let mut pieces = part.split(';');
        let Some(code) = pieces.next().and_then(normalize) else { continue };
        let weight = pieces
            .find_map(|piece| piece.trim().strip_prefix("q=").and_then(|q| q.trim().parse::<f32>().ok()))
            .unwrap_or(1.0);
        if weight > 0.0 && best.as_ref().is_none_or(|(top, _)| weight > *top) {
            best = Some((weight, code));
        }
    }
    best.map(|(_, code)| code)
}

/// The middleware: the request's language for its task.
pub async fn request_language(request: Request, next: Next) -> Response {
    let language = request
        .headers()
        .get(axum::http::header::ACCEPT_LANGUAGE)
        .and_then(|value| value.to_str().ok())
        .and_then(from_accept);
    REQUEST.scope(language, next.run(request)).await
}

/// Work started by a request and run on its own task (a move to the station): the request's language goes with it.
pub async fn with_language<F: std::future::Future>(language: Option<String>, work: F) -> F::Output {
    REQUEST.scope(language, work).await
}

/// Words made in a language of their own, whatever the request's is: a phrase is answered in the language it was said
/// in.
pub fn in_language<T>(language: &str, words: impl FnOnce() -> T) -> T {
    REQUEST.sync_scope(Some(language.to_string()), words)
}

/// The languages DuoWave speaks: Russian and English in the build, the other twelve as packs from our server.
pub const PRODUCT: [&str; 14] = ["ru", "en", "bn", "de", "es", "fr", "hi", "id", "pt", "tl", "tr", "uk", "ur", "vi"];

/// The system's language as the desktop app found it ("de-DE", "pt_BR.UTF-8"), for a new home's first language.
pub const SYSTEM_LANGUAGE_ENV: &str = "DUOWAVE_SYSTEM_LANGUAGE";

/// The first language of a new home (`fresh`: nobody signed up yet, no language set): the system's (`named`), when the
/// desktop app named one this gateway speaks, else English. A home that has people or a language keeps what it has. A
/// speaker or a server, where no system names a language, speaks English until the panel's first setup, which sets
/// the browser's: its LANGUAGE stays unset. Returns what was set.
pub fn seed_first(settings: &SettingsService, fresh: bool, named: Option<&str>) -> Option<String> {
    if !fresh || spoken(settings).is_some() {
        return None;
    }
    let (definition, code) = match named.filter(|value| !value.trim().is_empty()) {
        Some(named) => (&LANGUAGE, first_language(named)),
        None => (&FIRST_LANGUAGE, FALLBACK.to_string()),
    };
    if named.is_some_and(|value| !value.trim().is_empty()) {
        settings.set(&LANGUAGE_GUESSED, &code, None).ok()?;
    }
    settings.set(definition, &code, None).ok()?;
    Some(code)
}

/// Whether the household's language is still the system's guess ([`seed_first`]), settled by nobody.
pub fn guessed(settings: &SettingsService) -> bool {
    settings.get(&LANGUAGE_GUESSED, None).is_some_and(|guess| Some(guess) == household(settings))
}

/// The household's language once somebody settled it: what is fetched for a language (the hearing's model) waits for
/// it. 28.12: a Russian home on an English Mac had the English hearing, 740 MB, before its person saw the first step.
pub fn settled(settings: &SettingsService) -> Option<String> {
    household(settings).filter(|_| !guessed(settings))
}

/// A guessed language is the home's from now on: whoever waits for a settled one hears of it (`LANGUAGE` changed).
pub fn settle(settings: &SettingsService) {
    if let (true, Some(code)) = (guessed(settings), household(settings)) {
        let kept = settings.forget(&LANGUAGE_GUESSED).and_then(|()| settings.set(&LANGUAGE, &code, None));
        if let Err(error) = kept {
            tracing::warn!("the home's language is not settled: {}", error.message);
        }
    }
}

/// A system's language as a new home's first: one of DuoWave's (`PRODUCT`), else English. The product's list, not the
/// packs here: on a first start the packs of the twelve are still on our server.
pub fn first_language(named: &str) -> String {
    of_locale(named).filter(|code| PRODUCT.contains(&code.as_str())).unwrap_or_else(|| FALLBACK.to_string())
}

/// The language of a terminal command's words, as the system names it: the first of LC_ALL, LC_MESSAGES, LANG that is
/// set (`ru_RU.UTF-8` → `ru`). «C», «POSIX» and none set are English, the language of last resort.
pub fn of_terminal() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.trim().is_empty()))
        .and_then(|locale| of_locale(&locale))
        .unwrap_or_else(|| FALLBACK.to_string())
}

/// A locale as the system names it (`ru_RU.UTF-8`, `en`, `C`) → the language of the words; «C» and «POSIX» are English.
pub fn of_locale(locale: &str) -> Option<String> {
    let base = locale.split(['.', '@']).next().unwrap_or("");
    if base == "C" || base == "POSIX" {
        return Some(FALLBACK.to_string());
    }
    normalize(base)
}

/// The language of the request being answered, if it said one.
pub fn of_request() -> Option<String> {
    REQUEST.try_with(Clone::clone).ok().flatten()
}

/// The household's language, if one is set.
pub fn household(settings: &SettingsService) -> Option<String> {
    settings.get(&LANGUAGE, None)
}

/// The language the home speaks: the household's, else a new home's first one; none — a home from before the
/// languages, which nobody has opened the panel of since.
pub fn spoken(settings: &SettingsService) -> Option<String> {
    household(settings).or_else(|| settings.get(&FIRST_LANGUAGE, None))
}

/// The languages to look for a text in, best first: the request's, English — the language of last resort when the
/// asked one is missing —, the household's. No duplicates.
pub fn preferences(settings: &SettingsService) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let asked = of_request().or_else(|| household(settings));
    for code in [asked, Some(FALLBACK.to_string()), household(settings)].into_iter().flatten() {
        if !out.contains(&code) {
            out.push(code);
        }
    }
    out
}

/// The language the household's apps speak now: the household's, a new home's first one until then; none of them — the
/// source language, Russian. A home from before the household's language existed spoke Russian, and its apps keep
/// speaking it after an update until the panel sets the language (it does at the first sign-in of whoever may edit
/// the settings, from the panel's own).
pub fn current(settings: &SettingsService) -> String {
    spoken(settings).unwrap_or_else(|| SOURCE.to_string())
}

#[derive(Debug, Serialize)]
pub struct LanguageView {
    /// The household's language; none — never set (the panel takes the system's).
    language: Option<String>,
    /// It is the computer's own, and nobody settled it yet: the first setup sets it, the same one too.
    guessed: bool,
    /// The languages a home may speak, `ru` and `en` first.
    speech: Vec<packs::Spoken>,
    /// The panel's languages besides its own ru and en: with their words here, or on our server (`panel.rs`).
    panel: Vec<packs::Offered>,
}

fn language_view(language: Option<String>, guessed: bool) -> LanguageView {
    LanguageView { language, guessed, speech: packs::global().spoken(), panel: panel::languages() }
}

pub fn routes<S: RouteState + Provides<Arc<SettingsService>>>() -> Router<S> {
    Router::new().route("/api/v1/language", get(view).put(set)).merge(panel::routes())
}

async fn view(Uses(settings): Uses<Arc<SettingsService>>) -> ApiResult<LanguageView> {
    Ok(ok(language_view(household(&settings), guessed(&settings))))
}

async fn set(
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<LanguageView> {
    caller.permitted(SETTINGS_EDIT)?;
    let Some(code) = body.get("language").and_then(Value::as_str).and_then(normalize) else {
        return Err(ApiError::bad_request(crate::tr!(services::language_language_code)));
    };
    let changed = household(&settings).as_deref() != Some(code.as_str());
    if changed || guessed(&settings) {
        settings.forget(&LANGUAGE_GUESSED)?;
        settings.set(&LANGUAGE, &code, caller.actor())?;
    }
    text::remember_household(Some(code.clone()));
    if changed {
        packs::global().wake_refresh();
    }
    Ok(ok(language_view(Some(code), false)))
}

/// The language of a phrase said to the home (docs/plans/multilingual-speech.md, «The language of a phrase»): the
/// pack whose rule took it, the language the recognizer heard, then its text and the household's, as
/// `phrase::decide` says. Where the phrase comes in, `phrase::decide` is asked once and its answer travels with it.
pub fn of_phrase(matched: Option<&str>, heard: Option<&str>, text: &str) -> String {
    phrase::decide(matched, heard, None, text).code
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
    fn a_word_keeps_the_marks_on_its_letters() {
        assert!("अलार्म".chars().all(word_char));
        assert!("অ্যালার্ম".chars().all(word_char));
        assert!(!word_char(' ') && !word_char('!') && !word_char('।'));
    }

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

    /// The rules for agents name a language in English (stage 2 of docs/plans/agent-first-decisions.md).
    #[test]
    fn a_language_is_named_in_english() {
        assert_eq!(english_name("ru"), "Russian");
        assert_eq!(english_name("en-GB"), "English");
        assert_eq!(english_name("tl"), "Tagalog");
        // A new home's first language (owner 22.12): the system's when DuoWave speaks it, else English.
        assert_eq!(first_language("de-DE"), "de");
        assert_eq!(first_language("pt_BR.UTF-8"), "pt");
        assert_eq!(first_language("ru-RU"), "ru");
        assert_eq!(first_language("ja-JP"), "en", "a language DuoWave does not speak");
        assert_eq!(first_language("C"), "en");
        assert_eq!(first_language(""), "en");
        assert_eq!(english_name("xx"), "xx", "an unknown code stays itself");
    }

    /// Owner, 23.12: a speaker names no system language, and a new home there spoke Russian until the panel's setup.
    #[test]
    fn a_new_home_speaks_english_until_its_language_is_chosen() {
        use crate::core::events::EventBus;
        use crate::storage::Db;
        let home = || SettingsService::new(std::sync::Arc::new(Db::memory()), EventBus::new());

        let speaker = home();
        assert_eq!(seed_first(&speaker, true, None).as_deref(), Some("en"));
        assert_eq!((current(&speaker).as_str(), household(&speaker)), ("en", None), "the panel still sets its own");
        // The next start, nobody has signed in yet or somebody has: the same.
        assert_eq!(seed_first(&speaker, true, None), None);
        assert_eq!(seed_first(&speaker, false, None), None);
        assert_eq!(current(&speaker), "en");
        speaker.set(&LANGUAGE, &"de".to_string(), None).unwrap();
        assert_eq!(current(&speaker), "de");

        let computer = home();
        assert_eq!(seed_first(&computer, true, Some("pt_BR.UTF-8")).as_deref(), Some("pt"));
        assert_eq!(household(&computer).as_deref(), Some("pt"));
        assert_eq!((guessed(&computer), settled(&computer)), (true, None), "nobody settled it");
        settle(&computer);
        assert_eq!((guessed(&computer), settled(&computer).as_deref()), (false, Some("pt")));

        // Another language, whoever set it, is no guess.
        let computer = home();
        seed_first(&computer, true, Some("en-GB"));
        computer.set(&LANGUAGE, &"ru".to_string(), None).unwrap();
        assert_eq!(settled(&computer).as_deref(), Some("ru"));

        // A home with people from before the languages: Russian, as it always was.
        let old = home();
        assert_eq!(seed_first(&old, false, None), None);
        assert_eq!((current(&old).as_str(), spoken(&old)), ("ru", None));
    }

    #[test]
    fn a_code_is_the_primary_subtag_in_lower_case() {
        assert_eq!(normalize("en-GB").as_deref(), Some("en"));
        assert_eq!(normalize(" RU ").as_deref(), Some("ru"));
        assert_eq!(normalize("zh_Hant").as_deref(), Some("zh"));
        assert_eq!(normalize("fil").as_deref(), Some("fil"));
        assert_eq!(normalize("*"), None);
        assert_eq!(normalize("english"), None);
        assert_eq!(normalize("e1"), None);
    }

    #[test]
    fn accept_language_gives_the_heaviest_language() {
        assert_eq!(from_accept("en-US,en;q=0.9,ru;q=0.8").as_deref(), Some("en"));
        assert_eq!(from_accept("ru;q=0.5, de;q=0.7").as_deref(), Some("de"));
        assert_eq!(from_accept("*;q=1, fr;q=0.2").as_deref(), Some("fr"));
        assert_eq!(from_accept("de;q=0").as_deref(), None);
        assert_eq!(from_accept("").as_deref(), None);
    }

    #[tokio::test]
    async fn the_request_language_lives_for_its_task() {
        assert_eq!(of_request(), None);
        let inside = REQUEST.scope(Some("en".into()), async { of_request() }).await;
        assert_eq!(inside.as_deref(), Some("en"));
    }
}
