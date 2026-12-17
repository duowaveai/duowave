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
use crate::settings::definitions::LANGUAGE;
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

/// A language's name in English, for the rules DuoWave writes for agents in English («Answer in Russian»): the
/// languages of the packs and a few more; another code — the code itself.
pub fn english_name(code: &str) -> String {
    let Some(code) = normalize(code) else { return code.trim().to_string() };
    let name = match code.as_str() {
        "ar" => "Arabic",
        "bn" => "Bengali",
        "de" => "German",
        "en" => "English",
        "es" => "Spanish",
        "fr" => "French",
        "hi" => "Hindi",
        "id" => "Indonesian",
        "it" => "Italian",
        "ja" => "Japanese",
        "kk" => "Kazakh",
        "ko" => "Korean",
        "nl" => "Dutch",
        "pl" => "Polish",
        "pt" => "Portuguese",
        "ru" => "Russian",
        "th" => "Thai",
        "tl" => "Tagalog",
        "tr" => "Turkish",
        "uk" => "Ukrainian",
        "ur" => "Urdu",
        "uz" => "Uzbek",
        "vi" => "Vietnamese",
        "zh" => "Chinese",
        _ => return code,
    };
    name.to_string()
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

/// The language of the request being answered, if it said one.
pub fn of_request() -> Option<String> {
    REQUEST.try_with(Clone::clone).ok().flatten()
}

/// The household's language, if one is set.
pub fn household(settings: &SettingsService) -> Option<String> {
    settings.get(&LANGUAGE, None)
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

/// The language the household's apps speak now: the household's; none set — the source language, Russian. A home from
/// before the household's language existed spoke Russian, and its apps keep speaking it after an update until the
/// panel sets the language (it does at the first sign-in of whoever may edit the settings, from the panel's own).
pub fn current(settings: &SettingsService) -> String {
    household(settings).unwrap_or_else(|| SOURCE.to_string())
}

#[derive(Debug, Serialize)]
pub struct LanguageView {
    /// The household's language; none — never set (the panel takes the system's).
    language: Option<String>,
    /// The languages a home may speak, `ru` and `en` first.
    speech: Vec<packs::Spoken>,
    /// The panel's languages besides its own ru and en: with their words here, or on our server (`panel.rs`).
    panel: Vec<packs::Offered>,
}

fn language_view(language: Option<String>) -> LanguageView {
    LanguageView { language, speech: packs::global().spoken(), panel: panel::languages() }
}

pub fn routes<S: RouteState + Provides<Arc<SettingsService>>>() -> Router<S> {
    Router::new().route("/api/v1/language", get(view).put(set)).merge(panel::routes())
}

async fn view(Uses(settings): Uses<Arc<SettingsService>>) -> ApiResult<LanguageView> {
    Ok(ok(language_view(household(&settings))))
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
    if changed {
        settings.set(&LANGUAGE, &code, caller.actor())?;
    }
    text::remember_household(Some(code.clone()));
    if changed {
        packs::global().wake_refresh();
    }
    Ok(ok(language_view(Some(code))))
}

/// The language of a phrase said to the home (docs/plans/multilingual-speech.md, «The language of a phrase»), the
/// first that applies: the pack whose rule took the phrase; the language the recognizer reported for it; in a home
/// whose language is Russian or English, the letters — Cyrillic or Latin; the household's; none set — Russian, as for
/// every home from before the setting.
///
/// In a Russian home a phrase with a Cyrillic word is Russian: the Latin words beside it are names («Открой Clodie
/// code», «Открой Safari»: 17.12, the computer's ear counted the letters of a name and answered in English). An
/// English home keeps the count.
pub fn of_phrase(matched: Option<&str>, heard: Option<&str>, text: &str) -> String {
    if let Some(code) = matched.and_then(normalize).or_else(|| heard.and_then(normalize)) {
        return code;
    }
    let household = text::household_now().and_then(|code| normalize(&code)).unwrap_or_else(|| SOURCE.to_string());
    if household == "ru" && text.chars().any(cyrillic) {
        return household;
    }
    if matches!(household.as_str(), "ru" | "en") {
        if let Some(code) = letters(text) {
            return code.to_string();
        }
    }
    household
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

    /// The rules for agents name a language in English (stage 2 of docs/plans/agent-first-decisions.md).
    #[test]
    fn a_language_is_named_in_english() {
        assert_eq!(english_name("ru"), "Russian");
        assert_eq!(english_name("en-GB"), "English");
        assert_eq!(english_name("tl"), "Tagalog");
        assert_eq!(english_name("xx"), "xx", "an unknown code stays itself");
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
