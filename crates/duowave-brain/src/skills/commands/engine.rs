//! The engine: a phrase against the packs (docs/plans/multilingual-speech.md, «Command packs»). The phrase is
//! normalized once; then every pack is tried, the household's first, each in the table's order; a command takes it
//! when one of its patterns matches the whole phrase, its `need` and `not` agree, and its slots read.

use std::sync::{LazyLock, RwLock};

use regex::{Captures, Regex};
use serde_json::Value;

use super::pack::Pack;
use super::slots;
use super::table::{Command, Set};
use crate::skills::js;

/// A pattern that matched: the phrase, the pack, the parts.
pub struct Found<'a> {
    pub phrase: &'a str,
    pub pack: &'static Pack,
    captures: Captures<'a>,
}

impl<'a> Found<'a> {
    /// A part as captured; none when it took no part.
    pub fn raw(&self, name: &str) -> Option<&'a str> {
        self.captures.name(name).map(|part| part.as_str())
    }

    /// A part trimmed; none when it is empty.
    pub fn slot(&self, name: &str) -> Option<&'a str> {
        self.raw(name).map(js::trim).filter(|text| !text.is_empty())
    }

    /// A part as a string of the intent's parameters.
    pub fn text(&self, name: &str) -> Option<Value> {
        rest(self.raw(name))
    }
}

/// A captured part trimmed, or none when empty.
pub fn rest(value: Option<&str>) -> Option<Value> {
    value.map(js::trim).filter(|text| !text.is_empty()).map(|text| Value::String(text.to_string()))
}

/// A command found: what it gives, its id and its pack's language.
pub struct Hit<T> {
    pub value: T,
    pub id: &'static str,
    pub language: &'static str,
}

static THREE_LETTERS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\p{L}[\p{L}\p{M}]{2}").expect("a valid pattern"));

/// The wake word said before a command, taken off: the station's name (`asr.wake_words`).
static WAKE: LazyLock<RwLock<Regex>> = LazyLock::new(|| RwLock::new(wake_regex(&["алиса", "яндекс"])));

pub(super) fn wake_regex<S: AsRef<str>>(words: &[S]) -> Regex {
    let words: Vec<String> = words
        .iter()
        .map(|word| slots::plain(word.as_ref(), &[]))
        .filter(|word| !word.is_empty())
        .map(|word| regex::escape(&word))
        .collect();
    if words.is_empty() {
        return Regex::new("^$^").expect("a valid pattern");
    }
    Regex::new(&format!(r"^(?:{})\s+", words.join("|"))).expect("escaped words make a valid pattern")
}

/// The wake words the station answers to: taken off before a command.
pub fn set_wake_words<S: AsRef<str>>(words: &[S]) {
    *WAKE.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = wake_regex(words);
}

/// Lower case, the packs' folds, no punctuation but the colon of a clock time, single spaces, no wake word, no
/// polite words. A phrase of polite words alone stays whole: it is an answer, as the Indonesian «ya» and the Hindi
/// «जी» are, both «please» beside a command and «yes» alone.
pub(super) fn normalize_with(text: &str, packs: &[&Pack]) -> String {
    let folds: Vec<&[(String, String)]> = packs.iter().map(|pack| pack.words.fold.as_slice()).collect();
    let joined = slots::plain(text, &folds);
    // The polite words go as whole words: «пожалуйста-то» stays.
    let is_polite = |word: &str| packs.iter().any(|pack| pack.words.polite.iter().any(|polite| polite == word));
    let said: Vec<&str> = joined.split(' ').filter(|word| !word.is_empty()).collect();
    let mut words: Vec<&str> = said.iter().copied().filter(|word| !is_polite(word)).collect();
    if words.is_empty() {
        words = said;
    }
    let wake = WAKE.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    wake.replace(&words.join(" "), "").into_owned()
}

/// A command as recognition heard it, through `matcher` (rules that take a whole normalized command): as heard, then
/// without what is left of the wake word, then without a word before the command. The packs give the remnants and
/// the lead words, the household's first.
pub(super) fn heard<T>(text: &str, packs: &[&Pack], matcher: impl Fn(&str) -> Option<T>) -> Option<T> {
    let normalized = normalize_with(text, packs);
    if normalized.is_empty() {
        return None;
    }
    if let Some(found) = matcher(&normalized) {
        return Some(found);
    }
    for pack in packs {
        for remnant in &pack.words.remnants {
            // A remnant glued to the word leaves a word of its own: «состоп» → «стоп», not «с» + «ол».
            let Some(rest) = normalized.strip_prefix(remnant.as_str()) else { continue };
            if !THREE_LETTERS.is_match(rest) {
                continue;
            }
            if let Some(found) = matcher(rest) {
                return Some(found);
            }
        }
    }
    for pack in packs {
        for lead in &pack.words.lead {
            let Some(rest) = normalized.strip_prefix(lead.as_str()).and_then(|rest| rest.strip_prefix(' ')) else {
                continue;
            };
            if let Some(found) = matcher(rest) {
                return Some(found);
            }
        }
    }
    None
}

/// A memory command as heard: read first as the memory reads what is said (no punctuation at all, «Запомни: …»),
/// then as any main command.
pub(super) fn memory(text: &str, packs: &[&'static Pack]) -> Option<Hit<crate::memory::commands::Command>> {
    let said = crate::memory::text::normalize(text);
    heard(&said, packs, |phrase| first(super::table::MEMORY, Set::Memory, packs, phrase))
}

/// The first command of `set` in one pack that takes the normalized phrase.
pub(super) fn first_in<T>(table: &[Command<T>], set: Set, pack: &'static Pack, phrase: &str) -> Option<Hit<T>> {
    for command in table.iter().filter(|command| command.set == set) {
        let Some(compiled) = pack.commands.get(command.id) else { continue };
        if compiled.need.iter().any(|need| !need.is_match(phrase)) {
            continue;
        }
        for pattern in &compiled.patterns {
            let Some(captures) = pattern.captures(phrase) else { continue };
            let found = Found { phrase, pack, captures };
            let refused = compiled.not.iter().any(|(slot, not)| {
                let value = if slot == "phrase" { Some(phrase) } else { found.raw(slot) };
                value.is_some_and(|value| not.is_match(value))
            });
            if refused {
                continue;
            }
            if let Some(value) = (command.build)(&found) {
                return Some(Hit { value, id: command.id, language: pack.language });
            }
        }
    }
    None
}

/// The first command of `set` in the packs, in their order, that takes the normalized phrase.
pub(super) fn first<T>(table: &[Command<T>], set: Set, packs: &[&'static Pack], phrase: &str) -> Option<Hit<T>> {
    packs.iter().find_map(|pack| first_in(table, set, pack, phrase))
}

/// Which command of a pack takes an example of `id`, heard as the engine hears it: the pack's check.
pub(super) fn taken_by(pack: &'static Pack, id: &str, example: &str) -> Option<&'static str> {
    let known = super::table::spec(id)?;
    let packs: [&Pack; 1] = [pack];
    let one = [pack];
    match known.set {
        Set::Memory => memory(example, &one).map(|hit| hit.id),
        Set::Main => {
            heard(example, &packs, |phrase| first(super::table::INTENTS, Set::Main, &one, phrase)).map(|hit| hit.id)
        }
        set => first(super::table::INTENTS, set, &one, &normalize_with(example, &packs)).map(|hit| hit.id),
    }
}
