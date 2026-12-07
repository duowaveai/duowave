//! The command packs (docs/plans/multilingual-speech.md, «Command packs»): the station's commands in every language,
//! read by one engine. A pack (`gateway/locales/commands/<code>.json`) holds, per command id, the patterns that say
//! it, the words its slots are read with, the words that decide a command on the model's path, and the replies by
//! id. The ids, their intents and their slot readers are in code (`table.rs`), so a pack cannot add an action.
//!
//! `ru` and `en` are built in; every other language comes from our server through the packs' foundation
//! (`duowave_base::locale::packs`), and a taken pack is used at once. Every pack the home holds is tried, the
//! household's first: the language of the pack that took a phrase is the phrase's (`locale::of_phrase`).

mod engine;
mod pack;
mod slots;
mod table;
#[cfg(test)]
mod tests;

use std::sync::Once;

use crate::locale::packs::{self, Kind, Parsed, Spec};
use crate::skills::capabilities::Intent;

pub use engine::{set_wake_words, Found};
pub use pack::{category, Model, Pack, Say, FORMAT};
pub use slots::{ClockTime, LessonKindWords, NumberRead, Request, When, Words};
pub use table::Set;

/// The packs built in, by language code.
const BUILT_IN: &[(&str, &str)] = &[
    ("ru", include_str!("../../../../../gateway/locales/commands/ru.json")),
    ("en", include_str!("../../../../../gateway/locales/commands/en.json")),
];

fn parse(text: &str) -> Result<Parsed, String> {
    Pack::read(text).map(packs::leak)
}

fn check(parsed: &Parsed) -> Result<(), String> {
    let pack = parsed.downcast_ref::<&'static Pack>().ok_or("not a command pack")?;
    pack.check()
}

/// The kind's reader and its built-in packs, in the process's packs; any reader calls it first.
pub fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        packs::register(Spec { kind: Kind::Commands, format: FORMAT, parse, check: Some(check), built_in: BUILT_IN })
    });
}

/// The pack in use of a language; none — no command pack of it here.
pub fn pack(code: &str) -> Option<&'static Pack> {
    register();
    packs::current_static::<Pack>(Kind::Commands, code)
}

/// The pack of a language, else the English one: what is said in a language without a pack (the fallback of
/// `docs/plans/i18n.md`).
pub fn pack_or_english(code: &str) -> &'static Pack {
    pack(code).or_else(|| pack(crate::locale::FALLBACK)).expect("the English command pack is built in")
}

/// The packs the home holds, in the order a phrase is tried: the household's first, then `ru`, `en` and the
/// languages heard here.
pub fn held() -> Vec<&'static Pack> {
    register();
    let mut codes = packs::global().held();
    if let Some(household) = crate::locale::text::household_now().and_then(|code| crate::locale::normalize(&code)) {
        if let Some(at) = codes.iter().position(|code| *code == household) {
            let code = codes.remove(at);
            codes.insert(0, code);
        }
    }
    codes.iter().filter_map(|code| packs::current_static::<Pack>(Kind::Commands, code)).collect()
}

/// Lower case, «ё» as «е» and the other folds of the packs, no punctuation but the colon of a clock time, single
/// spaces, no wake word or «please».
pub fn normalize(text: &str) -> String {
    engine::normalize_with(text, &held())
}

/// A command of the main rules as recognition heard it, through `matcher`: as heard, then without what is left of
/// the wake word, then without a word before it (the packs' `remnants` and `lead`).
pub fn heard<T>(text: &str, matcher: impl Fn(&str) -> Option<T>) -> Option<T> {
    engine::heard(text, &held(), matcher)
}

/// A command found: its intent, its id and the language of the pack that took it.
pub struct Matched {
    pub intent: Intent,
    pub id: &'static str,
    pub language: &'static str,
}

/// The first command of `set` that takes the phrase: the main ones as heard (`heard`), the others as said.
pub fn find(set: Set, text: &str) -> Option<Matched> {
    let packs = held();
    let found = match set {
        Set::Main => engine::heard(text, &packs, |phrase| engine::first(table::INTENTS, set, &packs, phrase)),
        _ => engine::first(table::INTENTS, set, &packs, &engine::normalize_with(text, &packs)),
    }?;
    Some(Matched { intent: found.value, id: found.id, language: found.language })
}

/// A memory command, and the language of the pack that took it.
pub fn memory(text: &str) -> Option<(crate::memory::commands::Command, &'static str)> {
    let packs = held();
    engine::memory(text, &packs).map(|hit| (hit.value, hit.language))
}

/// The pack a text is read with by code that does not know its language: the language `locale::of_phrase` gives it
/// (its letters in a Russian or English home, else the household's), else the one its letters say, else English. One
/// pack, not the first that reads something: «через 5 минут» is no clock time in Russian, but «5» is one in English.
pub fn pack_for_text(text: &str) -> &'static Pack {
    let language = crate::locale::of_phrase(None, None, text);
    pack(&language)
        .or_else(|| crate::locale::letters(text).and_then(pack))
        .unwrap_or_else(|| pack_or_english(&language))
}

/// A text read by the words of its pack (`pack_for_text`).
pub fn read_as<T>(text: &str, read: impl FnOnce(&Words) -> Option<T>) -> Option<T> {
    read(&pack_for_text(text).words)
}

/// A reply by id in a language, its `{slots}` filled: the pack's line, else the English pack's (the model retells
/// it in the language asked, docs/plans/multilingual-speech.md, «Replies»).
pub fn say(language: &str, id: &str, slots: &[(&str, &str)]) -> String {
    let line = pack(language)
        .and_then(|pack| pack.say.line(id))
        .or_else(|| pack(crate::locale::FALLBACK).and_then(|pack| pack.say.line(id)));
    let Some(line) = line else {
        tracing::warn!(target: "packs", "no reply «{id}» in the command packs of {language} and en");
        return id.to_string();
    };
    fill(line, slots)
}

/// A line's `{slots}` filled.
pub fn fill(line: &str, slots: &[(&str, &str)]) -> String {
    slots.iter().fold(line.to_string(), |line, (name, value)| line.replace(&format!("{{{name}}}"), value))
}

/// A list by id in a language (weekdays, months), else the English one.
pub fn list(language: &str, id: &str) -> Vec<String> {
    pack(language)
        .and_then(|pack| pack.say.list(id))
        .or_else(|| pack(crate::locale::FALLBACK).and_then(|pack| pack.say.list(id)))
        .map(<[String]>::to_vec)
        .unwrap_or_default()
}

/// `n` with its word in a language: «5 минут», «1 minute», the pack's plural forms by id; the language's own forms,
/// else the English ones.
pub fn count(language: &str, id: &str, n: u64) -> String {
    if let Some(said) = pack(language).and_then(|pack| pack.say.plural(id, language, n)) {
        return said;
    }
    pack(crate::locale::FALLBACK)
        .and_then(|pack| pack.say.plural(id, crate::locale::FALLBACK, n))
        .unwrap_or_else(|| n.to_string())
}

/// A duration as said: «1 минута 5 секунд», «1 hour 30 minutes»; after «через» — «1 минуту 5 секунд» (`after`: the
/// pack's `units_after` forms where it has them).
pub fn say_duration(language: &str, seconds: i64, after: bool) -> String {
    let unit = |name: &str, n: i64| {
        let sign = if n < 0 { "-" } else { "" };
        let n = n.unsigned_abs();
        let after_form = after
            .then(|| pack(language).and_then(|pack| pack.say.plural(&format!("units_after.{name}"), language, n)))
            .flatten();
        format!("{sign}{}", after_form.unwrap_or_else(|| count(language, &format!("units.{name}"), n)))
    };
    let mut parts = Vec::new();
    let hours = seconds.div_euclid(3600);
    let minutes = (seconds % 3600).div_euclid(60);
    let rest = seconds % 60;
    if hours != 0 {
        parts.push(unit("hour", hours));
    }
    if minutes != 0 {
        parts.push(unit("minute", minutes));
    }
    if rest != 0 || parts.is_empty() {
        parts.push(unit("second", rest));
    }
    parts.join(" ")
}
