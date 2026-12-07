//! What is said back to a memory command: the command packs' `memory` replies, in the language of the phrase. Short on
//! purpose: the details are in the panel.

use chrono::{NaiveTime, Timelike};

use super::commands::PauseSpan;
use crate::skills::commands::say;

pub fn remembered(language: &str) -> String {
    say(language, "memory.remembered", &[])
}

/// «Запомни, что я хочу …»: kept as a wish.
pub fn wish_remembered(language: &str) -> String {
    say(language, "memory.wish_remembered", &[])
}

/// «Запомни …» while the memory is paused.
pub fn paused_now(language: &str, until: Option<NaiveTime>) -> String {
    match until {
        Some(until) => say(language, "memory.paused_now_until", &[("time", &clock(until))]),
        None => say(language, "memory.paused_now", &[]),
    }
}

/// Any memory command while the memory is off.
pub fn memory_off(language: &str) -> String {
    say(language, "memory.off", &[])
}

/// «Запомни» with nothing to remember.
pub fn empty(language: &str) -> String {
    say(language, "memory.empty", &[])
}

/// A fact longer than one short sentence.
pub fn too_long(language: &str) -> String {
    say(language, "memory.too_long", &[])
}

/// The memory holds as many facts as it may.
pub fn full(language: &str) -> String {
    say(language, "memory.full", &[])
}

pub fn forgot(language: &str, fact: &str) -> String {
    say(language, "memory.forgot", &[("fact", fact.trim().trim_end_matches('.'))])
}

pub fn nothing_to_forget(language: &str) -> String {
    say(language, "memory.nothing_to_forget", &[])
}

/// «Что ты помнишь про …?»: the facts as they are written, or that there are none.
pub fn recall(language: &str, facts: &[String]) -> String {
    if facts.is_empty() {
        return say(language, "memory.recall_none", &[]);
    }
    let facts: Vec<String> = facts
        .iter()
        .map(|fact| say(language, "memory.fact", &[("fact", &capitalize(fact.trim().trim_end_matches('.')))]))
        .collect();
    say(language, "memory.recall", &[("facts", &facts.join(" "))])
}

/// «Что ты обо мне знаешь?» when the speaker is not known: a voice at a station is anyone in the room.
pub fn who_are_you(language: &str) -> String {
    say(language, "memory.who_are_you", &[])
}

pub fn paused(language: &str, span: PauseSpan, until: Option<NaiveTime>) -> String {
    match (span, until) {
        (PauseSpan::Hour, _) => say(language, "memory.paused_hour", &[]),
        (PauseSpan::Morning, Some(until)) => say(language, "memory.paused_until", &[("time", &clock(until))]),
        _ => say(language, "memory.paused_manual", &[]),
    }
}

pub fn resumed(language: &str) -> String {
    say(language, "memory.resumed", &[])
}

/// Wiping, switching the memory off or reflection on: never by voice.
pub fn panel_only(language: &str) -> String {
    say(language, "memory.panel_only", &[])
}

/// «Запомни для папки лендинг: …»: kept as the folder's lesson (docs/plans/course-and-lessons.md, section 4).
pub fn lesson_kept(language: &str, folder: &str) -> String {
    say(language, "memory.lesson_kept", &[("folder", folder)])
}

/// A folder named, but nothing to keep for it.
pub fn lesson_empty(language: &str, folder: &str) -> String {
    say(language, "memory.lesson_empty", &[("folder", folder)])
}

/// No work folder has that name.
pub fn no_such_folder(language: &str) -> String {
    say(language, "memory.no_folder", &[])
}

/// A lesson longer than one or two short sentences.
pub fn lesson_too_long(language: &str) -> String {
    say(language, "memory.lesson_too_long", &[])
}

/// «Запомни для этой папки»: which folder is meant is not known by voice.
pub fn which_folder(language: &str) -> String {
    say(language, "memory.which_folder", &[])
}

/// «7:00», «18:30».
fn clock(t: NaiveTime) -> String {
    format!("{}:{:02}", t.hour(), t.minute())
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_russian_without_the_characters_gender() {
        assert_eq!(remembered("ru"), "Хорошо, запомню.");
        assert_eq!(wish_remembered("ru"), "Хорошо, запомню. Буду так делать.");
        // The fact keeps its words as written: it often starts with a name.
        assert_eq!(forgot("ru", "У Маши аллергия на орехи."), "Хорошо, забыто: У Маши аллергия на орехи.");
        assert_eq!(forgot("ru", "Петя ходит на шахматы"), "Хорошо, забыто: Петя ходит на шахматы.");
        assert_eq!(too_long("ru"), "Слишком длинно. Скажите одним коротким предложением.");
    }

    #[test]
    fn says_english_to_english() {
        assert_eq!(remembered("en"), "Got it, I'll remember.");
        assert_eq!(wish_remembered("en"), "Got it, I'll keep to that.");
        assert_eq!(forgot("en", "Masha is allergic to nuts."), "Okay, I've forgotten: Masha is allergic to nuts.");
        assert_eq!(nothing_to_forget("en"), "I don't remember anything like that.");
        assert_eq!(memory_off("en"), "My memory is off. You can turn it on in the panel.");
        assert_eq!(panel_only("en"), "That can only be done in the panel: Memory, then Settings.");
        assert_eq!(remembered("de"), "Got it, I'll remember.", "a language without a pack: English");
    }

    #[test]
    fn tells_the_pause() {
        let seven = NaiveTime::from_hms_opt(7, 0, 0).unwrap();
        assert_eq!(paused("ru", PauseSpan::Morning, Some(seven)), "Хорошо. До 7:00 ничего не запоминаю.");
        assert_eq!(paused("ru", PauseSpan::UntilResumed, None), "Хорошо. Ничего не запоминаю, пока не скажете.");
        assert_eq!(paused("en", PauseSpan::Hour, None), "Okay. I won't remember anything for an hour.");
        assert_eq!(paused("en", PauseSpan::Morning, Some(seven)), "Okay. I won't remember anything until 7:00.");
        assert_eq!(paused_now("ru", Some(seven)), "Сейчас я ничего не запоминаю: память на паузе до 7:00.");
        assert_eq!(paused_now("en", None), "I'm not remembering anything right now: memory is paused.");
    }

    #[test]
    fn every_reply_is_in_both_packs() {
        let ids = [
            "remembered",
            "wish_remembered",
            "forgot",
            "nothing_to_forget",
            "recall",
            "recall_none",
            "fact",
            "who_are_you",
            "paused_hour",
            "paused_until",
            "paused_manual",
            "paused_now",
            "paused_now_until",
            "resumed",
            "off",
            "panel_only",
            "empty",
            "too_long",
            "full",
        ];
        for id in ids {
            for language in ["ru", "en"] {
                let pack = crate::skills::commands::pack(language).unwrap();
                assert!(pack.say.line(&format!("memory.{id}")).is_some(), "{language}: memory.{id}");
            }
        }
    }

    #[test]
    fn recalls_as_written() {
        let facts = vec!["У Маши аллергия на орехи".to_string(), "Маша работает в библиотеке.".to_string()];
        assert_eq!(recall("ru", &facts), "Вот что я помню. У Маши аллергия на орехи. Маша работает в библиотеке.");
        assert_eq!(recall("ru", &[]), "Об этом я пока ничего не помню.");
        assert_eq!(
            recall("en", &["masha is allergic to nuts".to_string()]),
            "Here's what I remember. Masha is allergic to nuts."
        );
        assert_eq!(recall("en", &[]), "I don't remember anything about that yet.");
    }
}
