//! A phrase a plugin's intent takes, the way the built-in quick rules take theirs: the whole command, normalized
//! (lower case, ё as е, no punctuation), with slots — `включи радио {station}` — catching the words in between.
//!
//! A phrase starts with a word of its own: a slot first would take any command that ends in the right words. Two
//! slots never stand side by side: there would be no telling where one ends.
//!
//! A phrase is kept as its words and slots and compared by hand, with no regex: the built-in apps alone bring some two
//! thousand phrases in 14 languages, and a regex for each held 35 MB of a station's memory at the start and 55 MB
//! after a few commands (Lite 2, 238 MB in all; 23.12.2026).
use serde_json::{Map, Value};

use crate::skills::text::normalize;

/// How long a phrase may be, and how many slots it may have.
const MAX_LENGTH: usize = 160;
const MAX_SLOTS: usize = 4;
/// The input key under which an intent's function gets the request itself (its text, the device): no slot's name.
pub const REQUEST: &str = "request";

#[derive(Debug, Clone)]
pub struct Phrase {
    /// As the manifest wrote it: for people.
    pub template: String,
    /// The language it is in, when it came from `locales.<code>`; None — the manifest's own language.
    pub language: Option<String>,
    parts: Vec<Part>,
}

/// A piece of a phrase; a space parts it from the next.
#[derive(Debug, Clone)]
enum Part {
    /// Normalized words, taken as they are.
    Words(String),
    /// A slot: one character or more.
    Slot(String),
}

fn slot_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|first| first.is_ascii_alphabetic())
        && name.len() <= 32
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

impl Phrase {
    /// The phrase, or why it cannot be one (said in the manifest's check).
    pub fn parse(template: &str) -> Result<Phrase, String> {
        if template.chars().count() > MAX_LENGTH {
            return Err(crate::tr!(plugins::phrase_template_is, template = template, max = MAX_LENGTH));
        }
        let mut parts = Vec::new();
        let mut rest = template;
        while let Some(open) = rest.find('{') {
            let words = normalize(&rest[..open]);
            if !words.is_empty() {
                parts.push(Part::Words(words));
            }
            let after = &rest[open + 1..];
            let close = after.find('}').ok_or_else(|| crate::tr!(plugins::phrase_template_no, template = template))?;
            let name = after[..close].trim();
            if !slot_name(name) {
                return Err(crate::tr!(
                    plugins::phrase_template_slot,
                    template = template,
                    slot = format!("{{{name}}}")
                ));
            }
            if name == REQUEST {
                return Err(crate::tr!(plugins::phrase_template_name, template = template, name = REQUEST));
            }
            if matches!(parts.last(), Some(Part::Slot(_))) {
                return Err(crate::tr!(plugins::phrase_template_two, template = template));
            }
            parts.push(Part::Slot(name.to_string()));
            rest = &after[close + 1..];
        }
        if rest.contains('}') {
            return Err(crate::tr!(plugins::phrase_template_stray, template = template));
        }
        let words = normalize(rest);
        if !words.is_empty() {
            parts.push(Part::Words(words));
        }
        // A phrase needs words to be told apart: they lead in most languages («включи {station}»), while a language
        // that puts the verb last (tr, hi, bn, ur: «{game} oynayalım») leads with the slot and ends with words.
        if !parts.iter().any(|part| matches!(part, Part::Words(_))) {
            return Err(crate::tr!(plugins::phrase_template_must, template = template));
        }
        let slots: Vec<&str> = parts.iter().filter_map(Part::slot).collect();
        if slots.len() > MAX_SLOTS {
            return Err(crate::tr!(plugins::phrase_template_more, template = template, max = MAX_SLOTS));
        }
        if (1..slots.len()).any(|i| slots[..i].contains(&slots[i])) {
            return Err(crate::tr!(plugins::phrase_template_one, template = template));
        }
        Ok(Phrase { template: template.to_string(), language: None, parts })
    }

    /// Whether the phrase calls the app by one of its names («включи **из ютуба** {query}»): a word of its own, not of a
    /// slot, that begins with the name («ютуб» — «ютуба», «ютубе»). It may stand anywhere: a language that puts the
    /// verb last begins with it («YouTube'da {query} çal»). But the phrase says something besides the name, its command:
    /// so an app that calls itself «включи» does not get «включи {query}».
    pub fn names(&self, names: &[String]) -> bool {
        let own = self.parts.iter().filter_map(|part| match part {
            Part::Words(words) => Some(words.split(' ')),
            Part::Slot(_) => None,
        });
        let is_name = |word: &str| names.iter().any(|name| word.starts_with(name.as_str()));
        let (named, others): (Vec<&str>, Vec<&str>) = own.flatten().partition(|word| is_name(word));
        !named.is_empty() && !others.is_empty()
    }

    /// The slots' words when the phrase takes the whole of this normalized text.
    ///
    /// A slot stops at the first words that follow it, and the phrase's last words are the text's last. The first
    /// place is enough, no other need be tried: it leaves the most of the text, and what comes next in the phrase is a
    /// slot, which takes any words.
    pub fn matches(&self, normalized: &str) -> Option<Map<String, Value>> {
        let mut slots = Map::new();
        let mut parts = self.parts.as_slice();
        let mut rest = normalized;
        loop {
            let (name, value, left) = match parts {
                [] => return Some(slots),
                [Part::Words(words)] => return (rest == words).then_some(slots),
                [Part::Words(words), more @ ..] => {
                    rest = rest.strip_prefix(words.as_str())?.strip_prefix(' ')?;
                    parts = more;
                    continue;
                }
                [Part::Slot(name)] => (name, rest, ""),
                [Part::Slot(name), Part::Words(words)] => {
                    (name, rest.strip_suffix(words.as_str())?.strip_suffix(' ')?, "")
                }
                [Part::Slot(name), Part::Words(words), ..] => {
                    let (value, left) = split_at_words(rest, words)?;
                    (name, value, left)
                }
                // `parse` lets no two slots stand side by side.
                [Part::Slot(_), Part::Slot(_), ..] => return None,
            };
            let value = value.trim();
            if value.is_empty() {
                return None;
            }
            slots.insert(name.clone(), Value::String(value.to_string()));
            // The words after the slot went with it.
            parts = parts.get(2..).unwrap_or_default();
            rest = left;
        }
    }
}

impl Part {
    fn slot(&self) -> Option<&str> {
        match self {
            Part::Slot(name) => Some(name),
            Part::Words(_) => None,
        }
    }
}

/// What stands before the first ` words ` of the text (one character or more) and what is left after it.
fn split_at_words<'a>(text: &'a str, words: &str) -> Option<(&'a str, &'a str)> {
    let first = text.chars().next()?.len_utf8();
    text[first..].match_indices(' ').find_map(|(at, _)| {
        let left = text[first + at + 1..].strip_prefix(words)?.strip_prefix(' ')?;
        Some((&text[..first + at], left))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn heard(phrase: &Phrase, text: &str) -> Option<Value> {
        phrase.matches(&normalize(text)).map(Value::Object)
    }

    #[test]
    fn takes_the_whole_command_and_catches_the_slots_words() {
        let radio = Phrase::parse("Включи радио {station}").unwrap();
        assert_eq!(heard(&radio, "Алиса, включи радио Джаз ФМ!"), Some(json!({"station": "джаз фм"})));
        assert_eq!(heard(&radio, "включи радио"), None, "a slot needs words");
        assert_eq!(heard(&radio, "пожалуйста включи радио рок"), Some(json!({"station": "рок"})));
        assert_eq!(heard(&radio, "включи музыку"), None);
        assert_eq!(heard(&radio, "а включи радио рок"), None, "anchored at the start");

        let route = Phrase::parse("когда автобус {number} до {stop}").unwrap();
        assert_eq!(
            heard(&route, "Когда автобус 25 до Речного вокзала?"),
            Some(json!({"number": "25", "stop": "речного вокзала"}))
        );
        let last = Phrase::parse("{game} oynayalım").unwrap();
        assert_eq!(heard(&last, "Satranç oynayalım"), Some(json!({"game": "satranç"})));
        assert_eq!(heard(&last, "oynayalım"), None, "a slot needs words");
        let plain = Phrase::parse("какие радиостанции есть").unwrap();
        assert_eq!(heard(&plain, "Какие радиостанции есть?"), Some(json!({})));
    }

    #[test]
    fn a_phrase_names_the_app_by_a_word_of_its_own_beside_its_command() {
        let names = ["ютуб", "youtube", "यूट्यूब", "ইউটিউব", "یوٹیوب"].map(normalize);
        let named = |template: &str| Phrase::parse(template).unwrap().names(&names);
        for template in [
            "включи из ютуба {query}",
            "включи {query} на ютубе",
            "в ютубе включи {query}",
            "play {query} on YouTube",
            "YouTube'da {query} çal",
            "यूट्यूब पर {query} चलाओ",
            "ইউটিউবে {query} চালাও",
            "یوٹیوب پر {query} چلاؤ",
        ] {
            assert!(named(template), "{template}");
        }
        for template in ["добавь в очередь {query}", "включи {youtube}", "ютуб {query}", "{query} включи"]
        {
            assert!(!named(template), "{template}");
        }
        let greedy = [normalize("включи")];
        assert!(!Phrase::parse("включи {query}").unwrap().names(&greedy), "a command is no name");
    }

    /// The regex a phrase was kept as before (23.12.2026): a lazy slot in the middle, a greedy one at the end.
    fn as_regex(phrase: &Phrase) -> regex::Regex {
        let last = phrase.parts.len() - 1;
        let parts: Vec<String> = phrase
            .parts
            .iter()
            .enumerate()
            .map(|(index, part)| match part {
                Part::Words(words) => regex::escape(words),
                Part::Slot(name) if index == last => format!("(?P<{name}>.+)"),
                Part::Slot(name) => format!("(?P<{name}>.+?)"),
            })
            .collect();
        regex::Regex::new(&format!("^{}$", parts.join(" "))).unwrap()
    }

    fn by_regex(phrase: &Phrase, regex: &regex::Regex, text: &str) -> Option<Map<String, Value>> {
        let found = regex.captures(text)?;
        let names = phrase.parts.iter().filter_map(Part::slot);
        Some(names.map(|name| (name.to_string(), Value::String(found[name].to_string()))).collect())
    }

    #[test]
    fn takes_what_its_regex_took() {
        // Every text of one to six words of three, one of them the start of another.
        let mut texts = vec![String::new()];
        let mut longest = texts.clone();
        for _ in 0..6 {
            longest = longest
                .iter()
                .flat_map(|text| ["до", "дома", "я"].map(|word| format!("{text} {word}").trim().to_string()))
                .collect();
            texts.extend(longest.iter().cloned());
        }
        for template in [
            "до",
            "до дома",
            "до {a}",
            "{a} до",
            "{a} до дома",
            "до {a} до",
            "до {a} до {b}",
            "до {a} дома {b} до",
            "{a} до {b}",
            "{a} до {b} до {c}",
            "{a} до дома {b} до {c} я",
            "{a} я {b} я {c} я {d}",
        ] {
            let phrase = Phrase::parse(template).unwrap();
            let regex = as_regex(&phrase);
            for text in &texts {
                assert_eq!(phrase.matches(text), by_regex(&phrase, &regex, text), "«{template}» on «{text}»");
            }
        }
    }

    #[test]
    fn refuses_a_phrase_that_would_take_too_much() {
        for (template, problem) in [
            ("{station}", "начинаться со слова"),
            ("{a} {b}", "два места подряд"),
            ("включи {request}", "занято"),
            ("включи {a} {b}", "два места подряд"),
            ("включи {a", "закрывающей"),
            ("включи a}", "лишняя"),
            ("включи {станция}", "латинских"),
            ("включи {a} и {a}", "дважды"),
            ("", "начинаться со слова"),
        ] {
            let error = Phrase::parse(template).unwrap_err();
            assert!(error.contains(problem), "{template}: {error}");
        }
    }
}
