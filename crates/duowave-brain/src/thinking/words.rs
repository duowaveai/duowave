//! Thinking's words by language (docs/plans/thinking.md, principle 10: no words in the frame): what says «you got me
//! wrong» (`not_that`, the turn's line's `next`), the yes and no to our question, and what the hands say. An old pack's
//! `groups` (the stems that picked a group of tools, gone with «Чутьё»'s kind `groups`) is read and ignored. One pack
//! per language, the kind `thinking` of the language packs
//! (docs/plans/multilingual-speech.md): `gateway/locales/thinking/<code>.json` built in for `ru` and `en`, every other
//! language from our server (`locale::packs`); a language without one takes the English pack, the fallback of every
//! language. The home's own groups of tools, with their stems, are the setting's (`groups`).

use std::sync::{LazyLock, Once};

use serde::Deserialize;

use crate::locale::packs::{self, Kind, Parsed, Spec};

const BUILT_IN: &[(&str, &str)] = &[
    ("ru", include_str!("../../../../gateway/locales/thinking/ru.json")),
    ("en", include_str!("../../../../gateway/locales/thinking/en.json")),
];

/// The highest pack format this build reads.
pub const FORMAT: u32 = 1;

fn parse(text: &str) -> Result<Parsed, String> {
    serde_json::from_str::<Words>(text).map(packs::leak).map_err(|error| error.to_string())
}

/// The kind's reader and its built-in packs, in the process's packs; any reader calls it first.
pub fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        packs::register(Spec { kind: Kind::Thinking, format: FORMAT, parse, check: None, built_in: BUILT_IN })
    });
}

/// One language's words.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Words {
    #[serde(default)]
    pub not_that: Vec<String>,
    /// A yes and a no to our question (a risky hand's «Позвонить маме?»).
    #[serde(default)]
    pub yes: Vec<String>,
    #[serde(default)]
    pub no: Vec<String>,
    /// What the hands say (hands.rs).
    #[serde(default)]
    pub hands: HandsWords,
    /// The acts' own lines of the face's tools, said as they come (fix 4 of docs/plans/continuous-talk-b9-fixes.md).
    /// A line the pack lacks is none: the model tells what the result says.
    #[serde(default)]
    pub told: ToldWords,
    /// The face's tools by a short name for people, the one «Смотрю: …» says while a tool works (the hand check of
    /// 11.12, finding 20): by the id of the tool's built-in group (groups.json), or by its own name for a tool on
    /// every card (`recall`). A tool with no name here has none: the screen says a plain «Смотрю…».
    #[serde(default)]
    pub tools: std::collections::BTreeMap<String, String>,
}

/// What the hands say: to the model (`ask_first`, English or not, it is the model's note) and to people.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct HandsWords {
    #[serde(default)]
    pub ask_first: String,
    #[serde(default)]
    pub done: String,
    #[serde(default)]
    pub refused: String,
    #[serde(default)]
    pub no_answer: String,
    #[serde(default)]
    pub no_device: String,
    /// The lines of an act done on a device that did not hear the phrase (docs/plans/control-from-anywhere.md), each
    /// with its `{place}`: one of the three `on_…`. A pack without them says `done`.
    #[serde(default)]
    pub stopped: String,
    #[serde(default)]
    pub paused: String,
    #[serde(default)]
    pub resumed: String,
    #[serde(default)]
    pub next: String,
    #[serde(default)]
    pub previous: String,
    /// `{level}`, 0–10.
    #[serde(default)]
    pub volume: String,
    #[serde(default)]
    pub muted: String,
    #[serde(default)]
    pub unmuted: String,
    #[serde(default)]
    pub done_there: String,
    /// The place by its name: `{name}`, as the person called it.
    #[serde(default)]
    pub on_named: String,
    /// A speaker with no name.
    #[serde(default)]
    pub on_speaker: String,
    /// The hub's computer.
    #[serde(default)]
    pub on_computer: String,
}

/// The acts' own lines (`ToolOutcome::told`), impersonal: the character may be of any gender. `{when}`: a moment as
/// the home's clock says it («в 18:52», «завтра в 09:00»).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ToldWords {
    /// A fact kept in the memory (`remember`).
    #[serde(default)]
    pub remembered: String,
    /// A fact closed (`forget`).
    #[serde(default)]
    pub forgotten: String,
    /// Thinking comes back to the talk later (`follow_up`): `{when}`.
    #[serde(default)]
    pub come_back: String,
    /// A page watched (`watch`): `{when}`, the first look.
    #[serde(default)]
    pub watching: String,
    /// A task done regularly (`every`): `{when}`, the first time.
    #[serde(default)]
    pub every: String,
    /// A timer changed (`change_timer`): `{when}`, the next time.
    #[serde(default)]
    pub changed: String,
    /// A timer of Thinking's taken away (`cancel_timer`).
    #[serde(default)]
    pub cancelled: String,
}

/// A reply to a yes-or-no question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    Yes,
    No,
    /// Neither: something else.
    Other,
}

static NONE: LazyLock<Words> = LazyLock::new(Words::default);

/// The words of a language, the pack in use; the English pack when there is none for it.
pub fn of(code: &str) -> &'static Words {
    register();
    packs::current_static::<Words>(Kind::Thinking, code)
        .or_else(|| packs::current_static::<Words>(Kind::Thinking, crate::locale::FALLBACK))
        .unwrap_or(&NONE)
}

/// The words of a phrase's language (`locale::of_phrase`): the language heard with it, else its letters in a Russian
/// or English home, else the household's.
pub fn of_phrase(lang: Option<&str>, text: &str) -> &'static Words {
    of(&crate::locale::of_phrase(None, lang, text))
}

/// A phrase as the words are matched against it: lower case, the letter «ё» as «е», no marks.
pub fn plain(text: &str) -> String {
    let lower = text.to_lowercase().replace('ё', "е");
    lower
        .chars()
        .map(|c| if crate::locale::word_char(c) || c == '\'' { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

impl Words {
    /// A built-in tool's short name for people (`set_timer` → «таймеры»): its group's, or its own for a tool in no
    /// group (`recall`); none for a tool the pack does not name (an app's, a server's: they have names of their own).
    pub fn tool(&self, name: &str) -> Option<&str> {
        let named = |key: &str| self.tools.get(key).map(|words| words.trim()).filter(|words| !words.is_empty());
        match super::catalog::builtin_group_of(name) {
            Some(group) => named(group),
            None => named(name),
        }
    }

    /// The phrase says we got it wrong: «не то», «я не об этом».
    pub fn not_that(&self, text: &str) -> bool {
        let phrase = plain(text);
        self.not_that.iter().any(|words| {
            let words = plain(words);
            phrase == words || phrase.starts_with(&format!("{words} "))
        })
    }

    /// The phrase corrects what was just done (stage 7 of docs/plans/agent-first-decisions.md): «не то», or a no
    /// with more after it («нет, это к списку»). A bare «нет» is only a no.
    pub fn corrects(&self, text: &str) -> bool {
        if self.not_that(text) {
            return true;
        }
        let phrase = plain(text);
        self.no.iter().map(|no| plain(no)).any(|no| !no.is_empty() && phrase.starts_with(&format!("{no} ")))
    }

    /// A reply that is only a yes or only a no (stage 5 of docs/plans/agent-first-decisions.md): each of its words is
    /// one of the pack's yes words («угу», «да-да», «ага, давай») or of its no words («нет», «не надо»). None: it says
    /// more than that, and is read as what it says.
    pub fn bare(&self, text: &str) -> Option<Reply> {
        const WORDS: usize = 4;
        let phrase = plain(text);
        if phrase.is_empty() || phrase.split(' ').count() > WORDS {
            return None;
        }
        let only = |list: &[String]| {
            let words: std::collections::HashSet<String> =
                list.iter().flat_map(|entry| plain(entry).split(' ').map(str::to_string).collect::<Vec<_>>()).collect();
            phrase.split(' ').all(|word| words.contains(word))
        };
        if only(&self.yes) {
            Some(Reply::Yes)
        } else if only(&self.no) {
            Some(Reply::No)
        } else {
            None
        }
    }

    /// A reply's yes or no: a no anywhere in it («да нет, не надо» is a no), else a yes it begins with.
    pub fn reply(&self, text: &str) -> Reply {
        let phrase = format!(" {} ", plain(text));
        let has = |word: &String| phrase.contains(&format!(" {} ", plain(word)));
        let begins = |word: &String| phrase.starts_with(&format!(" {} ", plain(word)));
        if self.no.iter().any(has) {
            Reply::No
        } else if self.yes.iter().any(begins) {
            Reply::Yes
        } else {
            Reply::Other
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_files_read_and_a_language_without_one_takes_the_english_one() {
        assert!(!of("ru").not_that.is_empty() && !of("en").not_that.is_empty());
        assert_eq!(of("tr").not_that, of("en").not_that);
        assert!(of("ru").not_that("Не то, я про завтра"));
        assert!(of("ru").not_that("я не об этом"));
        assert!(!of("ru").not_that("Нет, не надо"), "a no is not a «not that»");
        assert!(of("ru").corrects("Нет, это к списку покупок") && of("ru").corrects("не то, я про завтра"));
        assert!(!of("ru").corrects("нет") && !of("ru").corrects("добавь молоко"), "a bare no corrects nothing");
        assert!(of("en").not_that("Not that."));
    }

    /// Every tool of the face has a short name for people in every pack (the hand check of 11.12, finding 20): each
    /// built-in group and each tool on every card, never the tool's id.
    #[test]
    fn every_built_in_tool_has_a_name_for_people_in_every_pack() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gateway/locales/thinking");
        let mut packs = 0;
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            let words: Words = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let named =
                |key: &str| words.tools.get(key).is_some_and(|name| !name.trim().is_empty() && !name.contains('_'));
            for key in
                super::super::catalog::builtin_ids().chain(super::super::catalog::always().iter().map(String::as_str))
            {
                assert!(named(key), "{}: «{key}» has no name for people", path.display());
            }
            packs += 1;
        }
        assert!(packs >= 2, "the packs are read from {}", folder.display());
        let ru = of("ru");
        assert_eq!(ru.tool("set_timer"), Some("таймеры"), "a tool takes its group's name");
        assert_eq!(ru.tool("timers"), ru.tool("follow_up"), "the wake group's `timers` is not the timers group");
        assert_eq!(ru.tool("recall"), Some("память"), "a tool on every card has its own");
        assert_eq!(of("en").tool("get_weather"), Some("weather"));
        assert_eq!(ru.tool("weather_app_now"), None, "an app's tool has its app's name, not the pack's");
    }

    #[test]
    fn a_reply_is_a_yes_a_no_or_something_else() {
        let ru = of("ru");
        assert_eq!(ru.reply("Да"), Reply::Yes);
        assert_eq!(ru.reply("да, звони"), Reply::Yes);
        assert_eq!(ru.reply("Нет, не надо"), Reply::No);
        assert_eq!(ru.reply("не надо"), Reply::No);
        assert_eq!(ru.reply("а который час?"), Reply::Other);
        assert_eq!(of("en").reply("Yes please"), Reply::Yes);
        assert!(!ru.hands.done.is_empty() && !of("en").hands.no_answer.is_empty());
        for hands in [&ru.hands, &of("en").hands] {
            let lines = [
                &hands.stopped,
                &hands.paused,
                &hands.resumed,
                &hands.next,
                &hands.previous,
                &hands.volume,
                &hands.muted,
                &hands.unmuted,
                &hands.done_there,
            ];
            assert!(lines.iter().all(|line| line.contains("{place}")), "an act done elsewhere names the place");
            assert!(hands.volume.contains("{level}") && hands.on_named.contains("{name}"));
        }
    }

    #[test]
    fn a_bare_reply_is_only_a_yes_or_only_a_no() {
        let ru = of("ru");
        for yes in ["Угу.", "Да-да", "ага, давай", "Да"] {
            assert_eq!(ru.bare(yes), Some(Reply::Yes), "{yes}");
        }
        assert_eq!(ru.bare("нет, не надо"), Some(Reply::No));
        for more in ["да, поручай агенту", "а который час", "", "угу угу угу угу угу"]
        {
            assert_eq!(ru.bare(more), None, "{more}");
        }
        assert_eq!(of("en").bare("Yeah."), Some(Reply::Yes));
    }

    #[test]
    fn an_old_pack_s_groups_are_read_and_ignored() {
        let old: Words = serde_json::from_str(r#"{"not_that": ["nicht das"], "groups": {"weather": ["wetter"]}}"#)
            .expect("it reads");
        assert!(old.not_that("Nicht das"));
    }
}
