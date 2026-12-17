//! «Чутьё»'s word lists by language (its words step, mod.rs; they were the talk layer's until 27.11.2026) (docs/plans/audio-interface-2.md, «Слова — в пакете языка»): the words that end
//! a thought at once («да», «стоп»), that leave it hanging («и», «чтобы»), that ask to wait («подожди»), and that close
//! the window after our question («хватит», «спасибо»). The frame knows none of them.
//!
//! One pack per language, the kind `sense` of the language packs (docs/plans/multilingual-speech.md):
//! `gateway/locales/sense/<code>.json` built in for `ru` and `en`, every other language from our server
//! (`locale::packs`): adding a language, or a word to a list, touches no code of the frame. The recognizer's language
//! picks the pack when it reports one, else the household's (the setting «Язык», `locale`); a language without a pack
//! has no words, and the frame still works: every phrase is a plain one. No language set — the gateway's own, Russian.
//!
//! A file: `fold` — letters taken as others before comparing («ё» → «е»); `thought.short` — whole phrases;
//! `thought.hanging` — what a thought may end with and not be over; `thought.wait` — «give me a moment», at the end or
//! the start of a piece; `window.close` — whole phrases; `steer` — a phrase said while a work acts
//! (docs/plans/continuous-talk.md, А3): `stop` and `status` whole phrases, `next` the words a new command begins with.
//! Every entry is compared word by word after the same normalization as the heard text: lower case, the folds, no
//! punctuation. A pack without `steer` (one made before it) reads: every phrase said during a work goes into it.
//!
//! An old pack may still carry `shape` (the words of the removed kind `shape`): it is read and ignored.

use std::collections::HashMap;
use std::sync::{LazyLock, Once};

use serde::Deserialize;

use crate::locale::packs::{self, Kind, Parsed, Spec};

/// The packs built in, by language code.
const BUILT_IN: &[(&str, &str)] = &[
    ("ru", include_str!("../../../../gateway/locales/sense/ru.json")),
    ("en", include_str!("../../../../gateway/locales/sense/en.json")),
];

/// The highest pack format this build reads.
pub const FORMAT: u32 = 1;

fn parse(text: &str) -> Result<Parsed, String> {
    Words::read(text).map(packs::leak).map_err(|error| error.to_string())
}

/// The kind's reader and its built-in packs, in the process's packs; any reader calls it first.
pub fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        packs::register(Spec { kind: Kind::Sense, format: FORMAT, parse, check: None, built_in: BUILT_IN })
    });
}

#[derive(Debug, Default, Deserialize)]
struct File {
    #[serde(default)]
    fold: HashMap<String, String>,
    #[serde(default)]
    thought: ThoughtFile,
    #[serde(default)]
    window: WindowFile,
    #[serde(default)]
    steer: SteerFile,
}

#[derive(Debug, Default, Deserialize)]
struct ThoughtFile {
    #[serde(default)]
    short: Vec<String>,
    #[serde(default)]
    hanging: Vec<String>,
    #[serde(default)]
    wait: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
struct WindowFile {
    #[serde(default)]
    close: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
struct SteerFile {
    #[serde(default)]
    stop: Vec<String>,
    #[serde(default)]
    status: Vec<String>,
    #[serde(default)]
    next: Vec<String>,
}

/// One language's lists, each entry as its words.
#[derive(Debug, Default)]
pub struct Words {
    fold: Vec<(String, String)>,
    short: Vec<Vec<String>>,
    hanging: Vec<Vec<String>>,
    wait: Vec<Vec<String>>,
    close: Vec<Vec<String>>,
    stop: Vec<Vec<String>>,
    status: Vec<Vec<String>>,
    next: Vec<Vec<String>>,
}

impl Words {
    /// A language's file read: an entry that normalizes to nothing is left out.
    fn read(json: &str) -> Result<Words, serde_json::Error> {
        let file: File = serde_json::from_str(json)?;
        let mut fold: Vec<(String, String)> = file.fold.into_iter().collect();
        // Longer folds first: «’s» before «’».
        fold.sort_by(|a, b| b.0.chars().count().cmp(&a.0.chars().count()).then(a.0.cmp(&b.0)));
        let mut words = Words { fold, ..Words::default() };
        let entries = |words: &Words, list: Vec<String>| -> Vec<Vec<String>> {
            list.iter().map(|entry| words.split(entry)).filter(|entry| !entry.is_empty()).collect()
        };
        words.short = entries(&words, file.thought.short);
        words.hanging = entries(&words, file.thought.hanging);
        words.wait = entries(&words, file.thought.wait);
        words.close = entries(&words, file.window.close);
        words.stop = entries(&words, file.steer.stop);
        words.status = entries(&words, file.steer.status);
        words.next = entries(&words, file.steer.next);
        Ok(words)
    }

    /// One heard word as the lists compare it: lower case, folded, letters and digits only (it may fall into two:
    /// «that's» → «that», «s»).
    fn normal(&self, token: &str) -> Vec<String> {
        let mut text = token.to_lowercase();
        for (from, to) in &self.fold {
            text = text.replace(from.as_str(), to);
        }
        text.chars()
            .map(|c| if duowave_base::locale::word_char(c) { c } else { ' ' })
            .collect::<String>()
            .split_whitespace()
            .map(str::to_string)
            .collect()
    }

    /// The words of a text as the lists compare them.
    pub fn split(&self, text: &str) -> Vec<String> {
        text.split_whitespace().flat_map(|token| self.normal(token)).collect()
    }

    /// The words of a text, each with the index of the text's whitespace token it came from.
    pub(super) fn split_traced(&self, text: &str) -> Vec<(String, usize)> {
        text.split_whitespace()
            .enumerate()
            .flat_map(|(at, token)| self.normal(token).into_iter().map(move |word| (word, at)))
            .collect()
    }

    /// The longest entry of a list the words end with: how many words it has; 0 — none.
    pub(super) fn tail(list: &[Vec<String>], words: &[String]) -> usize {
        list.iter().filter(|entry| words.ends_with(entry)).map(Vec::len).max().unwrap_or(0)
    }

    /// The longest entry of a list the words begin with: how many words it has; 0 — none.
    pub(super) fn head(list: &[Vec<String>], words: &[String]) -> usize {
        list.iter().filter(|entry| words.starts_with(entry)).map(Vec::len).max().unwrap_or(0)
    }

    /// Whether the words are one of the list's entries, whole.
    fn whole(list: &[Vec<String>], words: &[String]) -> bool {
        !words.is_empty() && list.iter().any(|entry| entry.as_slice() == words)
    }

    /// The whole phrase is a short one: it ends at once.
    pub fn is_short(&self, words: &[String]) -> bool {
        Words::whole(&self.short, words)
    }

    pub(super) fn hanging(&self) -> &[Vec<String>] {
        &self.hanging
    }

    pub(super) fn wait(&self) -> &[Vec<String>] {
        &self.wait
    }

    /// Whether the words are the list's entries one after another, the whole of them: «хватит, стоп», «нет, спасибо,
    /// не надо». A person stops in more than one word (17.12, the owner's check: «Хватит, стоп.» began a work, and
    /// «Ничего не надо, стоп.» went into one).
    fn chain(list: &[Vec<String>], words: &[String]) -> bool {
        if words.is_empty() {
            return false;
        }
        // `reached[n]`: the first n words are entries one after another.
        let mut reached = vec![false; words.len() + 1];
        reached[0] = true;
        for from in 0..words.len() {
            if !reached[from] {
                continue;
            }
            for entry in list.iter().filter(|entry| !entry.is_empty()) {
                if words[from..].starts_with(entry) {
                    reached[from + entry.len()] = true;
                }
            }
        }
        reached[words.len()]
    }

    /// Nothing is said: no word at all, or only words a thought may hang on, one after another («э-э», «ну вот», «и»).
    pub fn says_nothing(&self, text: &str) -> bool {
        let words = self.split(text);
        words.is_empty() || Words::chain(&self.hanging, &words)
    }

    /// The whole phrase closes the window after our question: «хватит», «спасибо», «нет, спасибо, всё».
    pub fn closes(&self, text: &str) -> bool {
        Words::chain(&self.close, &self.split(text))
    }

    /// The whole phrase stops the work that acts: «стоп», «хватит, стоп». Not the window's «спасибо».
    pub fn stops(&self, text: &str) -> bool {
        Words::chain(&self.stop, &self.split(text))
    }

    /// The whole phrase asks what the work that acts does: «что делаешь», «долго ещё».
    pub fn asks_status(&self, text: &str) -> bool {
        Words::whole(&self.status, &self.split(text))
    }

    /// What follows the words a new command begins with while a work acts («потом открой почту» → «открой почту»),
    /// from the token after them, without the comma or dash; None — the phrase does not begin with them, or nothing
    /// follows.
    pub fn after_next(&self, text: &str) -> Option<String> {
        let traced = self.split_traced(text);
        let all: Vec<String> = traced.iter().map(|(word, _)| word.clone()).collect();
        let head = Words::head(&self.next, &all);
        if head == 0 {
            return None;
        }
        // The token after the last word of them; a token that holds more words than they are is dropped whole.
        let from = traced.get(head).map(|(_, token)| *token).unwrap_or_else(|| text.split_whitespace().count());
        let from = if traced.get(head - 1).map(|(_, token)| *token) == Some(from) { from + 1 } else { from };
        let rest = text.split_whitespace().skip(from).collect::<Vec<_>>().join(" ");
        let rest =
            rest.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ':' | ';' | '—' | '–' | '-'));
        (!self.split(rest).is_empty()).then(|| rest.trim_end().to_string())
    }

    /// Whether the language has any words at all.
    pub fn is_empty(&self) -> bool {
        self.short.is_empty()
            && self.hanging.is_empty()
            && self.wait.is_empty()
            && self.close.is_empty()
            && self.stop.is_empty()
            && self.status.is_empty()
            && self.next.is_empty()
    }
}

static NONE: LazyLock<Words> = LazyLock::new(Words::default);

/// The words of a language code (`ru`, `en-GB`), the pack in use; a language without a pack — none.
pub fn of(code: &str) -> &'static Words {
    register();
    packs::current_static::<Words>(Kind::Sense, code).unwrap_or(&NONE)
}

/// The words of the household's language (the setting «Язык»); none set — the gateway's own language.
pub fn household() -> &'static Words {
    of(&crate::locale::text::household_now().unwrap_or_else(|| crate::locale::SOURCE.to_string()))
}

/// The languages that have words.
pub fn languages() -> Vec<&'static str> {
    register();
    packs::languages(Kind::Sense).iter().map(|code| packs::intern(code)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_language_reads_and_has_every_list() {
        assert_eq!(languages(), ["en", "ru"], "a file that does not read is left out — and this fails");
        for code in languages() {
            let words = of(code);
            for (name, list) in [
                ("thought.short", &words.short),
                ("thought.hanging", &words.hanging),
                ("thought.wait", &words.wait),
                ("window.close", &words.close),
                ("steer.stop", &words.stop),
                ("steer.status", &words.status),
                ("steer.next", &words.next),
            ] {
                assert!(!list.is_empty(), "{code}: {name} is empty");
            }
        }
    }

    #[test]
    fn a_language_is_picked_by_its_code_and_one_without_a_file_has_no_words() {
        assert!(of("ru").is_short(&of("ru").split("Да!")));
        assert!(of("en-GB").is_short(&of("en").split("Yes.")));
        assert!(of("de").is_empty(), "no file — no words");
        assert!(!of("de").is_short(&["ja".to_string()]));
        assert!(of("ru").closes("Всё."), "«ё» is folded to «е» on both sides");
        assert!(of("en").closes("That’s all"), "the typographic apostrophe is folded");
        assert!(!of("ru").closes("всё понятно, давай дальше"));
    }

    #[test]
    fn a_new_language_is_a_file_with_its_lists() {
        let words =
            Words::read(r#"{"thought": {"short": ["ja"], "hanging": ["und", "damit"]}, "window": {}}"#).unwrap();
        assert!(words.is_short(&words.split("Ja")));
        assert_eq!(Words::tail(words.hanging(), &words.split("mach ein Widget, damit")), 1);
        assert!(!words.closes("tschüss"), "a list left out is empty");
        let old = Words::read(r#"{"window": {"close": ["genug"]}, "shape": {"make": ["mach"]}}"#).unwrap();
        assert!(old.closes("Genug"), "an old pack's `shape` is read and ignored");
        assert!(!old.stops("genug") && old.after_next("dann öffne Notizen").is_none(), "no `steer`: no words of it");
    }

    #[test]
    fn steer_s_words_stop_ask_and_cut_a_new_command_s_start() {
        let ru = of("ru");
        assert!(ru.stops("Хватит!") && ru.stops("отмена") && !ru.stops("спасибо") && !ru.stops("нет"));
        assert!(ru.asks_status("Что делаешь?") && ru.asks_status("ты где") && !ru.asks_status("что делаешь с почтой"));
        assert_eq!(ru.after_next("Потом, открой почту").as_deref(), Some("открой почту"));
        assert_eq!(ru.after_next("после этого напиши Анне").as_deref(), Some("напиши Анне"), "the longest entry");
        assert_eq!(ru.after_next("потом"), None, "nothing follows");
        assert_eq!(ru.after_next("открой потом почту"), None, "only at the start");
        let en = of("en");
        assert!(en.stops("Stop.") && en.asks_status("how long will it take"));
        assert_eq!(en.after_next("After that, open Notes").as_deref(), Some("open Notes"));
    }

    /// A draft language whose letters carry combining marks (Hindi's vowel signs) reads its own words: the marks are
    /// letters of the words, not punctuation.
    #[test]
    fn a_language_with_combining_marks_reads_its_steer_words() {
        let words = Words::read(
            r#"{"steer": {"stop": ["रुको", "बस करो"], "status": ["क्या कर रहे हो"], "next": ["फिर", "उसके बाद"]}}"#,
        )
        .unwrap();
        assert!(words.stops("बस करो!") && words.stops("रुको"));
        assert!(words.asks_status("क्या कर रहे हो?"));
        assert_eq!(words.after_next("उसके बाद मेल खोलो").as_deref(), Some("मेल खोलो"));
        let built: Words = Words::read(include_str!("../../../../gateway/locales/sense/hi.json")).unwrap();
        assert!(!built.stop.is_empty() && !built.next.is_empty(), "the Hindi draft has its `steer`");
    }
}
