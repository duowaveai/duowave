//! The words a pack's slots are read with (docs/plans/multilingual-speech.md, «Command packs»): numbers, durations,
//! clock times, days and the «when» of a reminder or a later command. One reader for every language, each pack its
//! words: «двадцать пять» and «twenty five» are read by the same code.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;

use crate::skills::js;

/// `words` in a pack file.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct WordsFile {
    /// Letters taken as others before comparing («ё» → «е»).
    fold: HashMap<String, String>,
    /// Number words and their values; tens and units add up («двадцать пять»), a hyphen joins them too.
    numbers: HashMap<String, f64>,
    units: UnitsFile,
    /// Whole phrases of a length: «полчаса», «half an hour».
    halves: HashMap<String, f64>,
    /// A word that is one and a half of the unit after it: «полторы минуты».
    half_units: Vec<String>,
    /// Words between the parts of a duration: «и», «and», «a».
    and: Vec<String>,
    clock: ClockFile,
    /// The word before a duration in a «when»: «через», «in».
    after: Vec<String>,
    /// The word after a duration in a «when», where the language says it last: «sonra» («10 dakika sonra»), «बाद»
    /// («10 मिनट बाद»), «lagi» («10 menit lagi»).
    after_last: Vec<String>,
    /// The word before a clock time in a «when»: «в», «at».
    at: Vec<String>,
    days: DaysFile,
    /// Said around the time and changing nothing: «где-то», «around».
    fillers: Vec<String>,
    /// The word between the time and what to remind of: «что», «to».
    about: Vec<String>,
    /// Taken out of every phrase: «пожалуйста», «please».
    polite: Vec<String>,
    /// What recognition leaves of the wake word before a command, as said: «за », «со», tried only when the phrase
    /// as heard is no command.
    remnants: Vec<String>,
    /// Words before a command that are not part of it: «ну», «so».
    lead: Vec<String>,
    /// Words said with a timer that are not what it is for: «ещё», «again».
    not_names: Vec<String>,
    /// The words between a timer's length and its name: «на», «для», «for».
    timer_for: Vec<String>,
    /// What a later command may not start with: a reminder has its own time.
    not_later: Vec<String>,
    /// A kind of smart home device and the stems that point at it when its name does not say it.
    kinds: HashMap<String, Vec<String>>,
    /// The starts of a person's wish given to «remember»: «я хочу», «i want».
    wish: Vec<String>,
    /// The stems that ask for the week's weather: «недел», «week».
    week: Vec<String>,
    /// The words before a place said last: «в», «во», «in».
    place: Vec<String>,
    /// Whole answers that say yes to a question: «да», «верно», «yes».
    yes: Vec<String>,
    /// Whole answers that say no to a question: «нет», «не надо», «no».
    no: Vec<String>,
    /// The words that tell a work folder's lesson's kind (memory/lessons.rs).
    lesson_kinds: LessonKindsFile,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct LessonKindsFile {
    /// The first word of a correction: «нет, …», «no, …».
    correction: Vec<String>,
    /// Any word of a trap: «осторожно», «никогда», «never».
    gotcha: Vec<String>,
    /// Any word of a rule of names and style: «всегда», «пиши», «always».
    convention: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct UnitsFile {
    hour: Vec<String>,
    minute: Vec<String>,
    second: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ClockFile {
    /// Twelve becomes midnight: «12 ночи», «12 am».
    am: Vec<String>,
    /// Hours before noon move after it: «9 вечера», «9 pm».
    pm: Vec<String>,
    /// Said with a time and changing nothing: «9 утра», «nine o'clock».
    plain: Vec<String>,
    noon: Vec<String>,
    midnight: Vec<String>,
    /// A time said with one of these is not a main form («half past seven»): it is the model's.
    not: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct DaysFile {
    today: Vec<String>,
    tomorrow: Vec<String>,
    after_tomorrow: Vec<String>,
}

/// A number read from words: its value and the index of the word after it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumberRead {
    pub value: f64,
    pub next: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockTime {
    pub hours: u32,
    pub minutes: u32,
}

/// When a reminder or a later command is due, as said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// In so many seconds: «через 5 минут», «in five minutes».
    After(u64),
    /// At a clock time, `day` days on: 0 is today (tomorrow, when the time has passed).
    At { day: i64, clock: ClockTime },
}

/// A reminder's request read: when, what, and the request said with its time first, as the skill reads it back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub when: When,
    pub text: String,
    pub time_first: String,
}

/// One language's words, each phrase as its words.
#[derive(Debug, Default)]
pub struct Words {
    pub(super) fold: Vec<(String, String)>,
    numbers: HashMap<String, f64>,
    hour: Vec<String>,
    minute: Vec<String>,
    second: Vec<String>,
    /// Longest first.
    halves: Vec<(Vec<String>, f64)>,
    half_units: Vec<String>,
    and: Vec<String>,
    am: Vec<Vec<String>>,
    pm: Vec<Vec<String>>,
    plain: Vec<Vec<String>>,
    noon: Vec<Vec<String>>,
    midnight: Vec<Vec<String>>,
    clock_not: Vec<Vec<String>>,
    after: Vec<String>,
    after_last: Vec<String>,
    at: Vec<String>,
    /// The shift in days and the phrase, longest first.
    days: Vec<(i64, Vec<String>)>,
    fillers: Vec<String>,
    about: Vec<String>,
    pub(super) polite: Vec<String>,
    pub(super) remnants: Vec<String>,
    pub(super) lead: Vec<String>,
    not_names: Vec<String>,
    timer_for: Vec<String>,
    not_later: Vec<String>,
    pub(super) kinds: Vec<(String, Vec<String>)>,
    pub(super) wish: Vec<String>,
    week: Vec<String>,
    /// «в москве», «in new york» at the end of a phrase: the place, one or two words.
    place: Option<Regex>,
    yes: Vec<String>,
    no: Vec<String>,
    /// The words that tell a lesson's kind.
    pub lesson_kinds: LessonKindWords,
}

/// The words that tell a work folder's lesson's kind, lower case, «ё» as «е»: a correction by its first word, a trap
/// and a rule of style by any word.
#[derive(Debug, Default)]
pub struct LessonKindWords {
    pub correction: Vec<String>,
    pub gotcha: Vec<String>,
    pub convention: Vec<String>,
}

// `\d` is ASCII in the TS patterns (no `u` flag): [0-9] here, as Rust's `\d` is any Unicode digit.
static CLOCK_DOT: LazyLock<Regex> = LazyLock::new(|| regex(r"([0-9])[.:]([0-9])"));
/// Not a word's: letters with their marks (Devanagari's and Bengali's vowel signs are marks, not letters), digits.
static NOT_WORD: LazyLock<Regex> = LazyLock::new(|| regex(r"[^\p{L}\p{M}\p{N}:+\s'-]"));
static LOOSE_HYPHEN: LazyLock<Regex> = LazyLock::new(|| regex(r"\s+-\s+|\s+-|-\s+"));
static LOOSE_APOSTROPHE: LazyLock<Regex> = LazyLock::new(|| regex(r"(?:^|\s)'+|'+(?:\s|$)"));
static CLOCK_COLON: LazyLock<Regex> = LazyLock::new(|| regex(r"([0-9]{1,2}):([0-9]{2})"));
static CLOCK_TOKEN: LazyLock<Regex> = LazyLock::new(|| regex(r"^[0-9]{1,2}:[0-9]{2}$"));

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a valid pattern")
}

/// Lower case, the folds, no punctuation but a clock time's colon and the hyphens and apostrophes inside words,
/// single spaces. The engine's normalization adds the polite words and the wake word (`engine.rs`).
pub(super) fn plain(text: &str, folds: &[&[(String, String)]]) -> String {
    let mut lower = text.to_lowercase().replace('’', "'");
    for fold in folds {
        for (from, to) in fold.iter() {
            if lower.contains(from.as_str()) {
                lower = lower.replace(from.as_str(), to);
            }
        }
    }
    let clock = CLOCK_DOT.replace_all(&lower, "${1}:${2}");
    let cleaned = NOT_WORD.replace_all(&clock, " ");
    let joined = LOOSE_HYPHEN.replace_all(&cleaned, " ");
    let joined = LOOSE_APOSTROPHE.replace_all(&joined, " ");
    joined.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A place said last after one of the words: one or two words of letters and hyphens.
fn place_pattern(words: &[String]) -> Option<Regex> {
    if words.is_empty() {
        return None;
    }
    let words: Vec<String> = words.iter().map(|word| regex::escape(word)).collect();
    Regex::new(&format!(r"(?:^|\s)(?:{})\s+([\p{{L}}\p{{M}}-]+(?:\s[\p{{L}}\p{{M}}-]+)?)$", words.join("|"))).ok()
}

/// Tens and units that add up: «twenty» and «five».
fn composes(tens: f64, unit: f64) -> bool {
    tens >= 20.0 && tens % 10.0 == 0.0 && tens < 100.0 && unit > 0.0 && unit < 10.0
}

/// Whether `phrase` is said at `start` of `words`.
fn said_at(words: &[&str], start: usize, phrase: &[String]) -> bool {
    !phrase.is_empty()
        && words.len() >= start + phrase.len()
        && phrase.iter().zip(&words[start..]).all(|(want, word)| want == word)
}

/// Whether `phrase` is said anywhere in `words`.
fn said_in(words: &[&str], phrase: &[String]) -> bool {
    (0..words.len()).any(|start| said_at(words, start, phrase))
}

fn listed(list: &[String], word: &str) -> bool {
    list.iter().any(|entry| entry == word)
}

impl Words {
    /// A pack's `words` read: every entry normalized as phrases are.
    pub(super) fn read(file: WordsFile) -> Words {
        let fold: Vec<(String, String)> =
            file.fold.into_iter().map(|(from, to)| (from.to_lowercase(), to.to_lowercase())).collect();
        let norm = |text: &str| plain(text, &[&fold]);
        let one = |list: Vec<String>| -> Vec<String> {
            list.iter().map(|entry| norm(entry)).filter(|entry| !entry.is_empty()).collect()
        };
        let phrases = |list: Vec<String>| -> Vec<Vec<String>> {
            list.iter()
                .map(|entry| norm(entry).split(' ').map(str::to_string).collect::<Vec<_>>())
                .filter(|words| words.iter().all(|word| !word.is_empty()))
                .collect()
        };
        let mut halves: Vec<(Vec<String>, f64)> = file
            .halves
            .iter()
            .map(|(phrase, seconds)| (norm(phrase).split(' ').map(str::to_string).collect::<Vec<_>>(), *seconds))
            .filter(|(words, _)| words.iter().all(|word| !word.is_empty()))
            .collect();
        halves.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
        let mut days: Vec<(i64, Vec<String>)> = Vec::new();
        for (shift, list) in [(0, file.days.today), (1, file.days.tomorrow), (2, file.days.after_tomorrow)] {
            days.extend(phrases(list).into_iter().map(|phrase| (shift, phrase)));
        }
        days.sort_by_key(|day| std::cmp::Reverse(day.1.len()));
        let mut kinds: Vec<(String, Vec<String>)> =
            file.kinds.into_iter().map(|(kind, stems)| (kind, one(stems))).collect();
        kinds.sort();
        Words {
            numbers: file.numbers.into_iter().map(|(word, value)| (norm(&word), value)).collect(),
            hour: one(file.units.hour),
            minute: one(file.units.minute),
            second: one(file.units.second),
            halves,
            half_units: one(file.half_units),
            and: one(file.and),
            am: phrases(file.clock.am),
            pm: phrases(file.clock.pm),
            plain: phrases(file.clock.plain),
            noon: phrases(file.clock.noon),
            midnight: phrases(file.clock.midnight),
            clock_not: phrases(file.clock.not),
            after: one(file.after),
            after_last: one(file.after_last),
            at: one(file.at),
            days,
            fillers: one(file.fillers),
            about: one(file.about),
            polite: one(file.polite),
            // Kept as written: a remnant may end in a space, «за » before a word, «за» glued to it.
            remnants: file
                .remnants
                .iter()
                .map(|entry| entry.to_lowercase())
                .filter(|entry| !entry.is_empty())
                .collect(),
            lead: one(file.lead),
            not_names: one(file.not_names),
            timer_for: one(file.timer_for),
            not_later: one(file.not_later),
            kinds,
            wish: one(file.wish),
            week: one(file.week),
            place: place_pattern(&one(file.place)),
            yes: one(file.yes),
            no: one(file.no),
            lesson_kinds: LessonKindWords {
                correction: one(file.lesson_kinds.correction),
                gotcha: one(file.lesson_kinds.gotcha),
                convention: one(file.lesson_kinds.convention),
            },
            fold,
        }
    }

    /// The text as these words are compared with.
    pub fn plain(&self, text: &str) -> String {
        plain(text, &[&self.fold])
    }

    fn number_word(&self, word: &str) -> Option<f64> {
        if let Some(value) = self.numbers.get(word) {
            return Some(*value);
        }
        // «twenty-five»: tens and units joined.
        let (tens, unit) = word.split_once('-')?;
        let (tens, unit) = (*self.numbers.get(tens)?, *self.numbers.get(unit)?);
        composes(tens, unit).then_some(tens + unit)
    }

    /// A number in digits or words at `start` of `words`: «25», «двадцать пять», «twenty five».
    pub fn read_number(&self, words: &[&str], start: usize) -> Option<NumberRead> {
        let word = *words.get(start)?;
        if !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit()) {
            return Some(NumberRead { value: word.parse().ok()?, next: start + 1 });
        }
        let value = self.number_word(word)?;
        if let Some(unit) = words.get(start + 1).and_then(|next| self.numbers.get(*next)) {
            if composes(value, *unit) {
                return Some(NumberRead { value: value + unit, next: start + 2 });
            }
        }
        Some(NumberRead { value, next: start + 1 })
    }

    /// The first number anywhere in the text.
    pub fn find_number(&self, text: &str) -> Option<f64> {
        let words: Vec<&str> = text.split(' ').collect();
        (0..words.len()).find_map(|i| self.read_number(&words, i)).map(|found| found.value)
    }

    fn unit_seconds(&self, word: Option<&str>) -> Option<f64> {
        let word = word?;
        if listed(&self.hour, word) {
            Some(3600.0)
        } else if listed(&self.minute, word) {
            Some(60.0)
        } else if listed(&self.second, word) {
            Some(1.0)
        } else {
            None
        }
    }

    fn half_at(&self, words: &[&str], start: usize) -> Option<(usize, f64)> {
        self.halves
            .iter()
            .find(|(phrase, _)| said_at(words, start, phrase))
            .map(|(phrase, seconds)| (phrase.len(), *seconds))
    }

    /// A duration in seconds: «5 минут», «пять минут», «минуту», «полчаса», «полторы минуты», «1 час 30 минут», «час
    /// двадцать», «an hour and a half». None when there is none.
    pub fn parse_duration(&self, text: &str) -> Option<u64> {
        let normalized = self.plain(text);
        let words: Vec<&str> = normalized.split(' ').collect();
        let mut total = 0.0;
        let mut found = false;
        let mut i = 0;
        while i < words.len() {
            if let Some((length, seconds)) = self.half_at(&words, i) {
                total += seconds;
                found = true;
                i += length;
                continue;
            }
            let word = words[i];
            if listed(&self.half_units, word) {
                if let Some(unit) = self.unit_seconds(words.get(i + 1).copied()) {
                    total += unit * 1.5;
                    found = true;
                    i += 1;
                }
                i += 1;
                continue;
            }
            if let Some(number) = self.read_number(&words, i) {
                if let Some(unit) = self.unit_seconds(words.get(number.next).copied()) {
                    total += number.value * unit;
                    found = true;
                    i = number.next + 1;
                    continue;
                }
                // «час двадцать»: minutes after an hour without a unit of their own.
                if found && total % 3600.0 == 0.0 && number.value < 60.0 && number.next == words.len() {
                    total += number.value * 60.0;
                    i = number.next;
                }
                i += 1;
                continue;
            }
            // A unit alone: «минуту», «hour».
            if let Some(unit) = self.unit_seconds(Some(word)) {
                if !(i > 0 && self.read_number(&words, i - 1).is_some()) {
                    total += unit;
                    found = true;
                }
            }
            i += 1;
        }
        found.then(|| js::round(total).max(0.0) as u64)
    }

    /// A clock time: «7:30», «в 7 30», «семь тридцать», «в 9 вечера», «noon»; «в половине восьмого» and «half past
    /// seven» are the model's. Evening and afternoon words move hours after noon, as whole words.
    pub fn parse_clock(&self, text: &str) -> Option<ClockTime> {
        let normalized = self.plain(text);
        let words: Vec<&str> = normalized.split(' ').filter(|word| !word.is_empty()).collect();
        if self.clock_not.iter().any(|phrase| said_in(&words, phrase)) {
            return None;
        }
        let mut hours: Option<f64> = None;
        let mut minutes = 0.0;
        if let Some(colon) = CLOCK_COLON.captures(&normalized) {
            hours = colon[1].parse().ok();
            minutes = colon[2].parse().unwrap_or(0.0);
        } else {
            for i in 0..words.len() {
                let Some(first) = self.read_number(&words, i) else { continue };
                if first.value > 23.0 {
                    continue;
                }
                let after = words.get(first.next).copied().unwrap_or("");
                // «через 5 минут» is a duration, not a time.
                if listed(&self.minute, after) || listed(&self.second, after) {
                    continue;
                }
                hours = Some(first.value);
                let mut next = first.next;
                if listed(&self.hour, after) {
                    next += 1;
                }
                if let Some(second) = self.read_number(&words, next) {
                    if second.value < 60.0 {
                        minutes = second.value;
                    }
                }
                break;
            }
        }
        if hours.is_none() {
            if self.noon.iter().any(|phrase| said_in(&words, phrase)) {
                return Some(ClockTime { hours: 12, minutes: 0 });
            }
            if self.midnight.iter().any(|phrase| said_in(&words, phrase)) {
                return Some(ClockTime { hours: 0, minutes: 0 });
            }
        }
        let mut hours = hours?;
        if hours > 23.0 || minutes > 59.0 {
            return None;
        }
        if self.pm.iter().any(|phrase| said_in(&words, phrase)) && hours < 12.0 {
            hours += 12.0;
        }
        if self.am.iter().any(|phrase| said_in(&words, phrase)) && hours == 12.0 {
            hours = 0.0;
        }
        Some(ClockTime { hours: hours as u32, minutes: minutes as u32 })
    }

    fn is_number(&self, words: &[&str], index: usize) -> bool {
        self.read_number(words, index).is_some()
    }

    /// A word a duration in a «when» is said with: a number, a unit, a half, «и».
    pub fn duration_word(&self, words: &[&str], index: usize) -> bool {
        let word = words[index];
        self.is_number(words, index)
            || self.unit_seconds(Some(word)).is_some()
            || listed(&self.half_units, word)
            || listed(&self.and, word)
            || self.halves.iter().any(|(phrase, _)| phrase.iter().any(|part| part == word))
    }

    /// A word a clock time in a «when» is said with: a number, «7:30», an hour or minute word, «утра», «pm».
    pub fn clock_word(&self, words: &[&str], index: usize) -> bool {
        let word = words[index];
        let in_any = |lists: &[&Vec<Vec<String>>]| {
            lists.iter().any(|list| list.iter().any(|phrase| phrase.iter().any(|part| part == word)))
        };
        self.is_number(words, index)
            || CLOCK_TOKEN.is_match(word)
            || listed(&self.hour, word)
            || listed(&self.minute, word)
            || in_any(&[&self.am, &self.pm, &self.plain, &self.noon, &self.midnight])
    }

    fn past_fillers(&self, words: &[&str], mut index: usize) -> usize {
        while words.get(index).is_some_and(|word| listed(&self.fillers, word)) {
            index += 1;
        }
        index
    }

    fn day_at(&self, words: &[&str], index: usize) -> Option<(usize, i64)> {
        self.days.iter().find(|(_, phrase)| said_at(words, index, phrase)).map(|(shift, phrase)| (phrase.len(), *shift))
    }

    /// A «when» said first: «через 5 минут», «завтра где-то в 12:00», «in ten minutes», «tomorrow around noon»,
    /// «10 dakika sonra»; the when and the index of the word after it.
    pub fn when_first(&self, words: &[&str]) -> Option<(When, usize)> {
        let first = self.past_fillers(words, 0);
        if words.get(first).is_some_and(|word| listed(&self.after, word)) {
            let mut end = first + 1;
            while end < words.len() && self.duration_word(words, end) {
                end += 1;
            }
            let seconds = self.parse_duration(&words[first + 1..end].join(" ")).filter(|seconds| *seconds > 0)?;
            return Some((When::After(seconds), end));
        }
        if let Some(found) = self.duration_then_after(words, first) {
            return Some(found);
        }
        let (start, day) = match self.day_at(words, first) {
            Some((length, shift)) => (self.past_fillers(words, first + length), shift),
            None => (first, 0),
        };
        let at = words.get(start).is_some_and(|word| listed(&self.at, word));
        let from = if at { self.past_fillers(words, start + 1) } else { start };
        let mut end = from;
        while end < words.len() && self.clock_word(words, end) {
            end += 1;
        }
        let said = &words[from..end];
        // Without «в»/«at» only noon or midnight: «tomorrow around noon».
        if !at
            && !self
                .noon
                .iter()
                .chain(&self.midnight)
                .any(|phrase| phrase.len() == said.len() && said_at(said, 0, phrase))
        {
            return None;
        }
        let clock = self.parse_clock(&said.join(" "))?;
        Some((When::At { day, clock }, end))
    }

    /// A duration with its word after it, at `start`: «10 dakika sonra», «10 मिनट बाद»; the when and the index of the
    /// word after the word. None in a language that says the word first.
    fn duration_then_after(&self, words: &[&str], start: usize) -> Option<(When, usize)> {
        let mut end = start;
        while end < words.len() && self.duration_word(words, end) {
            end += 1;
        }
        if end == start || !words.get(end).is_some_and(|word| listed(&self.after_last, word)) {
            return None;
        }
        let seconds = self.parse_duration(&words[start..end].join(" ")).filter(|seconds| *seconds > 0)?;
        Some((When::After(seconds), end + 1))
    }

    /// A «when» said last, after what: «turn off the kettle in ten minutes»; where it starts, and the when.
    fn when_last(&self, words: &[&str]) -> Option<(usize, When)> {
        (1..words.len()).find_map(|split| {
            let (when, end) = self.when_first(&words[split..])?;
            (split + end == words.len()).then_some((split, when))
        })
    }

    /// A «when» said first or last in a phrase (normalized): «через минуту найди три рецепта», «find recipes in ten
    /// minutes», «в 18:30» alone (a task given to an agent with a time, docs/plans/agent-first-decisions.md, stage 2);
    /// none without one.
    pub fn when_in(&self, text: &str) -> Option<When> {
        let words: Vec<&str> = text.split(' ').filter(|word| !word.is_empty()).collect();
        if let Some((when, _)) = self.when_first(&words) {
            return Some(when);
        }
        self.when_last(&words).map(|(_, when)| when)
    }

    /// The text without the word between the time and what to remind of: «что пора идти» → «пора идти».
    pub fn without_about<'a>(&self, words: &'a [&'a str]) -> &'a [&'a str] {
        match words.split_first() {
            Some((first, rest)) if !rest.is_empty() && listed(&self.about, first) => rest,
            _ => words,
        }
    }

    /// A reminder's request (normalized): its time said first, or last; none without a time or without what.
    pub fn read_request(&self, request: &str) -> Option<Request> {
        let words: Vec<&str> = request.split(' ').filter(|word| !word.is_empty()).collect();
        if let Some((when, end)) = self.when_first(&words) {
            let text = self.without_about(&words[end..]).join(" ");
            return (!text.is_empty()).then(|| Request { when, text, time_first: words.join(" ") });
        }
        let (split, when) = self.when_last(&words)?;
        let text = self.without_about(&words[..split]).join(" ");
        if text.is_empty() {
            return None;
        }
        let time_first = format!("{} {}", words[split..].join(" "), words[..split].join(" "));
        Some(Request { when, text, time_first })
    }

    /// Whether a later command may be what follows its time: not a reminder, which has its own.
    pub fn later_command(&self, command: &str) -> bool {
        !command.is_empty() && !self.not_later.iter().any(|start| command.starts_with(start.as_str()))
    }

    /// What a timer is for, when the part says it: not a number said without its unit («таймер на пять», «на 5»), not
    /// a word of the request itself.
    pub fn timer_name(&self, part: &str) -> Option<String> {
        let part = js::trim(part);
        let words: Vec<&str> = part.split(' ').collect();
        let first = words.first().copied().unwrap_or("");
        let number = first.starts_with(|c: char| c.is_ascii_digit()) || self.read_number(&words, 0).is_some();
        let request = listed(&self.not_names, first);
        (!first.is_empty() && !number && !request).then(|| part.to_string())
    }

    /// A timer's length and its name from what follows «таймер на» / «timer for»: «чай на пять минут», «пять минут на
    /// чай», «пять минут для стирки», «чай» (the length asked next), «пять минут». The duration reader skips words it
    /// does not know, so a part is the length only when its other part says none. A number without its unit is no
    /// length and no name: «на пять» asks how long, «чай на пять» asks it for «чай».
    pub fn timer_parts(&self, text: &str) -> (Option<u64>, Option<String>) {
        let text = js::trim(text);
        let seconds = |part: &str| self.parse_duration(part).filter(|seconds| *seconds > 0);
        let separators: Vec<String> = self.timer_for.iter().map(|word| format!(" {word} ")).collect();
        for separator in &separators {
            if let Some((left, right)) = text.split_once(separator.as_str()) {
                match (seconds(left), seconds(right)) {
                    (None, Some(length)) => return (Some(length), self.timer_name(left)),
                    (Some(length), None) => return (Some(length), self.timer_name(right)),
                    _ => {}
                }
            }
        }
        if let Some(length) = seconds(text) {
            return (Some(length), None);
        }
        for separator in &separators {
            if let Some((left, right)) = text.split_once(separator.as_str()) {
                match (self.timer_name(left), self.timer_name(right)) {
                    (Some(name), None) | (None, Some(name)) => return (None, Some(name)),
                    _ => {}
                }
            }
        }
        (None, self.timer_name(text))
    }

    /// Whether the text (normalized) starts with a wish: «я хочу, чтобы…», «I want…».
    pub fn is_wish(&self, normalized: &str) -> bool {
        self.wish.iter().any(|head| normalized.strip_prefix(head.as_str()).is_some_and(|rest| rest.starts_with(' ')))
    }

    /// Whether the whole text (normalized) says yes: «да», «все верно», «yes».
    pub fn says_yes(&self, text: &str) -> bool {
        let text = text.trim();
        self.yes.iter().any(|yes| yes == text)
    }

    /// Whether the whole text (normalized) says no: «нет», «не надо», «no».
    pub fn says_no(&self, text: &str) -> bool {
        let text = text.trim();
        self.no.iter().any(|no| no == text)
    }

    /// Whether the text (normalized) asks for the week: one of the stems in it.
    pub fn says_week(&self, text: &str) -> bool {
        self.week.iter().any(|stem| text.contains(stem.as_str()))
    }

    /// The shift of the first day said among the words: 0 today, 1 tomorrow, 2 the day after.
    pub fn day_in(&self, words: &[&str]) -> Option<i64> {
        (0..words.len()).find_map(|index| self.day_at(words, index).map(|(_, shift)| shift))
    }

    /// A place said last, after the word for «in» (the text normalized): «завтра в москве» → «москве».
    pub fn place_in(&self, text: &str) -> Option<String> {
        self.place.as_ref()?.captures(text)?.get(1).map(|place| place.as_str().to_string())
    }

    /// The device kinds the words point at by these stems.
    pub fn kinds_in(&self, words: &str) -> Vec<&str> {
        self.kinds
            .iter()
            .filter(|(_, stems)| stems.iter().any(|stem| words.contains(stem.as_str())))
            .map(|(kind, _)| kind.as_str())
            .collect()
    }
}
