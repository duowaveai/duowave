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
//! (docs/plans/continuous-talk.md, А3): `stop` and `status` whole phrases, `next` the words a new command begins with,
//! `filler` the words a person puts around them and that change nothing («ээ», «ну», «пожалуйста»; stage Б of
//! docs/plans/continuous-talk-b.md, Б4): «ээ стоп» stops as «стоп» does; `cancel`, `resume` and `quiet` (Б9,
//! docs/plans/continuous-talk-b9.md): the words that end a work and do not only hold it («отмени»), that let a held
//! one go on («продолжай»), and that stop our voice and not the work («замолчи»); `call` — the end of a call, whatever
//! work goes on in it: `end` asks for it («сбрось звонок», «положи трубку»), `bye` are goodbyes («пока»).
//! Every entry is compared word by word after the same normalization as the heard text: lower case, the folds, no
//! punctuation, a long sound as its short one («эээээ» as «ээ»). A pack without `steer` (one made before it) reads:
//! every phrase said during a work goes into it.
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
    #[serde(default)]
    call: CallFile,
}

#[derive(Debug, Default, Deserialize)]
struct CallFile {
    #[serde(default)]
    end: Vec<String>,
    #[serde(default)]
    bye: Vec<String>,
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
    #[serde(default)]
    filler: Vec<String>,
    #[serde(default)]
    nod: Vec<String>,
    #[serde(default)]
    cancel: Vec<String>,
    #[serde(default)]
    resume: Vec<String>,
    #[serde(default)]
    quiet: Vec<String>,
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
    filler: Vec<Vec<String>>,
    /// A listener's sounds: the nods and the fillers together (`listens`).
    nod: Vec<Vec<String>>,
    /// The nods alone (`nods`): a phrase of fillers only says nothing.
    nods: Vec<Vec<String>>,
    cancel: Vec<Vec<String>>,
    resume: Vec<Vec<String>>,
    quiet: Vec<Vec<String>>,
    call_end: Vec<Vec<String>>,
    bye: Vec<Vec<String>>,
}

impl Words {
    /// A language's file read: an entry that normalizes to nothing is left out.
    pub(super) fn read(json: &str) -> Result<Words, serde_json::Error> {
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
        words.filler = entries(&words, file.steer.filler);
        words.nods = entries(&words, file.steer.nod);
        let mut nod = words.nods.clone();
        nod.extend(words.filler.iter().cloned());
        words.nod = nod;
        words.cancel = entries(&words, file.steer.cancel);
        words.resume = entries(&words, file.steer.resume);
        words.quiet = entries(&words, file.steer.quiet);
        words.call_end = entries(&words, file.call.end);
        words.bye = entries(&words, file.call.bye);
        Ok(words)
    }

    /// One heard word as the lists compare it: lower case, folded, letters and digits only (it may fall into two:
    /// «that's» → «that», «s»), a letter said long as twice («эээээ» → «ээ», «stooop» → «stoop»; digits as they are).
    fn normal(&self, token: &str) -> Vec<String> {
        let mut text = token.to_lowercase();
        for (from, to) in &self.fold {
            text = text.replace(from.as_str(), to);
        }
        let mut kept = String::with_capacity(text.len());
        let (mut last, mut run) = (None, 0);
        for c in text.chars() {
            let c = if duowave_base::locale::word_char(c) { c } else { ' ' };
            run = if Some(c) == last { run + 1 } else { 1 };
            last = Some(c);
            if run <= 2 || !c.is_alphabetic() {
                kept.push(c);
            }
        }
        kept.split_whitespace().map(str::to_string).collect()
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

    /// Where the words may begin and end once the fillers around them are let go: the starts (the words before each
    /// are fillers, one entry after another; 0 always) and the ends (the words after each are; the length always).
    fn cuts(&self, words: &[String]) -> (Vec<usize>, Vec<usize>) {
        let n = words.len();
        let mut starts = vec![false; n + 1];
        starts[0] = true;
        for from in 0..n {
            if starts[from] {
                for entry in self.filler.iter().filter(|entry| words[from..].starts_with(entry)) {
                    starts[from + entry.len()] = true;
                }
            }
        }
        let mut ends = vec![false; n + 1];
        ends[n] = true;
        for to in (1..=n).rev() {
            if ends[to] {
                for entry in self.filler.iter().filter(|entry| words[..to].ends_with(entry)) {
                    ends[to - entry.len()] = true;
                }
            }
        }
        let on = |marks: Vec<bool>| marks.iter().enumerate().filter(|(_, on)| **on).map(|(at, _)| at).collect();
        (on(starts), on(ends))
    }

    /// Whether the words pass `test` as they are, or with fillers at their start or end let go («ээ стоп», «стоп,
    /// пожалуйста»). Something must stay: a phrase of fillers only is taken as it is. The words as they are come first,
    /// so an entry that holds a filler itself («tama na») is not cut.
    fn bare(&self, words: &[String], test: impl Fn(&[String]) -> bool) -> bool {
        if test(words) {
            return true;
        }
        if self.filler.is_empty() || words.is_empty() {
            return false;
        }
        let (starts, ends) = self.cuts(words);
        starts
            .iter()
            .any(|&from| ends.iter().any(|&to| from < to && (from, to) != (0, words.len()) && test(&words[from..to])))
    }

    /// The part of the words that passes `test` once what is let go around it is gone, the longest one: fillers, the
    /// window's closing words («спасибо», «нет, спасибо») and the assistant's names, in any order («ДиВи, хватит»,
    /// «хватит, спасибо»). None: no such part.
    fn beside<'a>(
        &self,
        words: &'a [String],
        names: &[Vec<String>],
        test: impl Fn(&[String]) -> bool,
    ) -> Option<&'a [String]> {
        let n = words.len();
        let entries = || self.filler.iter().chain(&self.close);
        let mut starts = vec![0];
        let mut at = 0;
        while at < starts.len() {
            let left = &words[starts[at]..];
            let mut next: Vec<usize> =
                entries().filter(|entry| left.starts_with(entry)).map(|entry| starts[at] + entry.len()).collect();
            next.extend(
                (1..=left.len().min(NAME_WORDS)).filter(|&len| named(names, &left[..len])).map(|len| starts[at] + len),
            );
            next.retain(|from| !starts.contains(from));
            next.dedup();
            starts.extend(next);
            at += 1;
        }
        let mut ends = vec![n];
        let mut at = 0;
        while at < ends.len() {
            let left = &words[..ends[at]];
            let mut next: Vec<usize> =
                entries().filter(|entry| left.ends_with(entry)).map(|entry| left.len() - entry.len()).collect();
            next.extend(
                (1..=left.len().min(NAME_WORDS))
                    .filter(|&len| named(names, &left[left.len() - len..]))
                    .map(|len| left.len() - len),
            );
            next.retain(|to| !ends.contains(to));
            next.dedup();
            ends.extend(next);
            at += 1;
        }
        starts
            .iter()
            .flat_map(|&from| ends.iter().filter(move |&&to| from < to).map(move |&to| &words[from..to]))
            .filter(|part| test(part))
            .max_by_key(|part| part.len())
    }

    /// What a phrase said over our voice asks of it (docs/architecture/talk-by-voice.md): a stop, with nothing beside it
    /// but the assistant's name, a thanks or fillers, or «подожди». None: it says something more, or something else.
    pub fn hush(&self, text: &str, names: &[String]) -> Option<Hush> {
        let words = self.split(text);
        let names = self.names(names);
        let stops = |part: &[String]| {
            Words::chain(&self.stop, part)
                || Words::chain_with(&self.stop, &self.cancel, part)
                || Words::chain_with(&self.stop, &self.quiet, part)
        };
        if let Some(stop) = self.beside(&words, &names, stops) {
            return Some(Hush::Stop(stop.join(" ")));
        }
        self.beside(&words, &names, |part| Words::chain_with(&self.stop, &self.wait, part)).map(|_| Hush::Wait)
    }

    /// How a phrase ends the call it is said in, the whole of it: it asks to («ладно, положи трубку, спасибо»), or it is
    /// a goodbye and nothing after it («ну всё, спасибо, пока»). A goodbye that also begins a thought is none right
    /// after a filler: «а пока…» goes on.
    pub fn ends_call(&self, text: &str, names: &[String]) -> Option<EndsCall> {
        let (words, names) = (self.split(text), self.names(names));
        let said = unnamed(&names, &words);
        let polite = [self.nods.as_slice(), &self.close, &self.bye].concat();
        let around = [polite.as_slice(), &self.filler].concat();
        if Words::chain_with(&around, &self.call_end, said) {
            return Some(EndsCall::Asked);
        }
        let (before, bye) = said.split_at(said.len() - Words::tail(&self.bye, said));
        let goes_on = Words::whole(&self.hanging, bye) && Words::tail(&polite, before) == 0;
        let bids = !bye.is_empty() && (before.is_empty() || Words::chain(&around, before) && !goes_on);
        bids.then_some(EndsCall::Bye)
    }

    /// The assistant's names as the lists compare words.
    fn names(&self, names: &[String]) -> Vec<Vec<String>> {
        names.iter().map(|name| self.split(name)).filter(|name| !name.is_empty()).collect()
    }

    /// Whether the whole phrase, fillers around it let go, is one of `entries` — words of another pack (the talk's
    /// `talk.begin`, docs/plans/continuous-talk-b.md, Б2), normalized as these lists are.
    pub fn says_one_of(&self, entries: &[&str], text: &str) -> bool {
        let entries: Vec<Vec<String>> =
            entries.iter().map(|entry| self.split(entry)).filter(|entry| !entry.is_empty()).collect();
        self.bare(&self.split(text), |words| Words::whole(&entries, words))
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

    /// As `chain`, over the entries of `others` and `key` together, with a `key` entry among them: «стоп, отмени» ends a
    /// work, «да, продолжай» lets it go on.
    fn chain_with(others: &[Vec<String>], key: &[Vec<String>], words: &[String]) -> bool {
        if words.is_empty() || key.is_empty() {
            return false;
        }
        // `reached[n]`: the first n words are entries one after another, without (0) or with (1) a key entry.
        let mut reached = vec![[false; 2]; words.len() + 1];
        reached[0][0] = true;
        for from in 0..words.len() {
            for had in 0..2 {
                if !reached[from][had] {
                    continue;
                }
                for (list, is_key) in [(others, false), (key, true)] {
                    for entry in list.iter().filter(|entry| !entry.is_empty() && words[from..].starts_with(entry)) {
                        reached[from + entry.len()][usize::from(had == 1 || is_key)] = true;
                    }
                }
            }
        }
        reached[words.len()][1]
    }

    /// Nothing is said: no word at all, or only words a thought may hang on, one after another («э-э», «ну вот», «и»).
    pub fn says_nothing(&self, text: &str) -> bool {
        let words = self.split(text);
        words.is_empty() || Words::chain(&self.hanging, &words)
    }

    /// Nothing is said but a hesitation (docs/plans/continuous-talk-b.md, Б4, `aim`'s `empty`): no word at all, or only
    /// words that are both a filler and a word a thought may hang on — «э-э», «ну вот», «мм» —, never a word that says
    /// something alone, as «пока», «как» or «где» (a thought hangs on them, and they are a goodbye or a question).
    pub fn hesitates(&self, text: &str) -> bool {
        self.split(text).iter().all(|word| {
            let one = std::slice::from_ref(word);
            self.filler.iter().any(|entry| entry.as_slice() == one)
                && self.hanging.iter().any(|entry| entry.as_slice() == one)
        })
    }

    /// Fillers only: nothing is said — «ну вот», «блин», «uh, well» (Б9: a sound or a hesitation, never a nod).
    pub fn fills(&self, text: &str) -> bool {
        Words::chain(&self.filler, &self.split(text))
    }

    /// A listener's nod: a few words, a nod among its fillers — «угу», «ну да», «ага, понятно», «ладно» (Б9). Fillers
    /// alone are not one (`fills`).
    pub fn nods(&self, text: &str) -> bool {
        let words = self.split(text);
        words.len() <= LISTENS_MAX && Words::chain_with(&self.filler, &self.nods, &words)
    }

    /// A listener's sounds only, said over an answer: nods and fillers, a few words — «угу», «да-да, понятно», «ага,
    /// ну» —, which tell «I am listening» and ask nothing (the owner's check 69 of 19.12: «Да.» said over the answer
    /// cut it). The words are the language's key ones; any word beyond them says something, and the phrase is not one.
    pub fn listens(&self, text: &str) -> bool {
        let words = self.split(text);
        words.len() <= LISTENS_MAX && Words::chain(&self.nod, &words)
    }

    /// The whole phrase closes the window after our question: «хватит», «спасибо», «нет, спасибо, всё».
    pub fn closes(&self, text: &str) -> bool {
        Words::chain(&self.close, &self.split(text))
    }

    /// The whole phrase stops the work that acts: «стоп», «хватит, стоп», «ээ, стоп», «остановись, пожалуйста». Not the
    /// window's «спасибо».
    pub fn stops(&self, text: &str) -> bool {
        self.bare(&self.split(text), |words| Words::chain(&self.stop, words))
    }

    /// Several sentences, the last of them wholly a stop: «Нормально. Стоп.», «That's fine. Stop, please.» — a person
    /// answered our question and wants no more (28.12: such a phrase went to the model, and it talked on). In one
    /// sentence a stop is a word like any other: «поставь будильник на стоп».
    pub fn ends_with_stop(&self, text: &str) -> bool {
        let sentences: Vec<&str> = text
            .split(['.', '!', '?', '…', '。', '！', '？', '।', '؟', '۔', '\n'])
            .filter(|sentence| sentence.chars().any(char::is_alphanumeric))
            .collect();
        matches!(sentences.as_slice(), [_, .., last] if self.stops(last))
    }

    /// The whole phrase ends the work, not only holds it (Б9): «отмени», «стоп, отмени задачу», «cancel it» — stop and
    /// cancel words one after another, a cancel among them.
    pub fn cancels(&self, text: &str) -> bool {
        self.bare(&self.split(text), |words| Words::chain_with(&self.stop, &self.cancel, words))
    }

    /// The whole phrase lets a held work go on (Б9): «продолжай», «да, давай дальше», «go on» — a listener's words and
    /// a resume one after another, a resume among them.
    pub fn resumes(&self, text: &str) -> bool {
        self.bare(&self.split(text), |words| Words::chain_with(&self.nod, &self.resume, words))
    }

    /// The whole phrase stops our voice and not a work (Б9): «замолчи», «стоп, помолчи», «be quiet».
    pub fn quiets(&self, text: &str) -> bool {
        self.bare(&self.split(text), |words| Words::chain_with(&self.stop, &self.quiet, words))
    }

    /// The whole phrase asks what the work that acts does: «что делаешь», «долго ещё», «ну, как там?».
    pub fn asks_status(&self, text: &str) -> bool {
        self.bare(&self.split(text), |words| Words::whole(&self.status, words))
    }

    /// What follows the words a new command begins with while a work acts («потом открой почту» → «открой почту»),
    /// from the token after them, without the comma or dash; None — the phrase does not begin with them, or nothing
    /// follows.
    pub fn after_next(&self, text: &str) -> Option<String> {
        let traced = self.split_traced(text);
        let all: Vec<String> = traced.iter().map(|(word, _)| word.clone()).collect();
        // Fillers before them are let go («ну, потом открой почту»): the first start they are found at.
        let (starts, _) = self.cuts(&all);
        let (lead, head) = starts
            .iter()
            .filter(|&&lead| lead < all.len())
            .map(|&lead| (lead, Words::head(&self.next, &all[lead..])))
            .find(|(_, head)| *head > 0)?;
        let head = lead + head;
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
            && self.filler.is_empty()
            && self.cancel.is_empty()
            && self.resume.is_empty()
            && self.quiet.is_empty()
            && self.call_end.is_empty()
            && self.bye.is_empty()
    }
}

/// What a phrase said over our voice asks of it (`Words::hush`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hush {
    /// A stop: its own words, without the name and the thanks beside them.
    Stop(String),
    /// «Подожди», «дай подумать»: our voice stops, and nothing else is asked.
    Wait,
}

/// How a phrase ends the call it is said in (`Words::ends_call`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndsCall {
    /// It asks to: «сбрось звонок», «положи трубку».
    Asked,
    /// A goodbye. To a question asked before it, it may be an answer.
    Bye,
}

/// A name takes this many heard words at most: «Ди Ви», «Эй Ди Ви».
const NAME_WORDS: usize = 3;
/// A name at least this long is known with one letter heard wrong («Дэви»).
const NAME_ROUGH: usize = 4;

/// Whether the words heard are one of the names: «Слух» writes a name as it likes, in two words or with a letter wrong.
fn named(names: &[Vec<String>], heard: &[String]) -> bool {
    let heard: Vec<char> = heard.concat().chars().collect();
    names.iter().any(|name| {
        let name: Vec<char> = name.concat().chars().collect();
        name == heard || name.len() >= NAME_ROUGH && one_letter_off(&name, &heard)
    })
}

/// The words without the names before and after them: «ДиВи, пока», «пока, ДиВи».
fn unnamed<'a>(names: &[Vec<String>], mut words: &'a [String]) -> &'a [String] {
    while let Some(len) = (1..=NAME_WORDS).find(|&len| len < words.len() && named(names, &words[..len])) {
        words = &words[len..];
    }
    while let Some(len) = (1..=NAME_WORDS).find(|&len| len < words.len() && named(names, &words[words.len() - len..])) {
        words = &words[..words.len() - len];
    }
    words
}

/// Whether one letter changed, left out or put in makes the one word the other.
fn one_letter_off(one: &[char], other: &[char]) -> bool {
    let same = one.iter().zip(other).take_while(|(a, b)| a == b).count();
    let (one, other) = (&one[same..], &other[same..]);
    match one.len().abs_diff(other.len()) {
        0 => one.get(1..) == other.get(1..),
        1 if one.len() > other.len() => one[1..] == *other,
        1 => other[1..] == *one,
        _ => false,
    }
}

/// The most words a listener's nod has: a longer phrase says something.
const LISTENS_MAX: usize = 6;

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
                ("steer.filler", &words.filler),
                ("steer.nod", &words.nod),
                ("steer.cancel", &words.cancel),
                ("steer.resume", &words.resume),
                ("steer.quiet", &words.quiet),
                ("call.end", &words.call_end),
                ("call.bye", &words.bye),
            ] {
                assert!(!list.is_empty(), "{code}: {name} is empty");
            }
        }
    }

    #[test]
    fn a_stop_said_after_an_answer_of_another_sentence_is_a_stop() {
        let ru = of("ru");
        for said in ["Нормально. Стоп.", "Да, спасибо! Хватит.", "Понятно… ну всё, стоп"]
        {
            assert_eq!(ru.ends_with_stop(said), said != "Понятно… ну всё, стоп" || ru.stops("ну всё, стоп"), "{said}");
        }
        for said in ["Стоп.", "Поставь на стоп", "Стоп. А что с погодой?", "Расскажи про кнопку. Где на ней стоп", ""]
        {
            assert!(!ru.ends_with_stop(said), "{said}");
        }
        assert!(of("en").ends_with_stop("That's fine. Stop, please."));
        let hi = Words::read(r#"{"steer": {"stop": ["रुको"]}}"#).unwrap();
        assert!(hi.ends_with_stop("ठीक है। रुको।"), "a drafted pack, with its own full stop");
    }

    /// A listener's nod over an answer lets it go on: the key words in any order with fillers, a few of them. A word
    /// beyond them, a stop or a question is something said.
    #[test]
    fn a_listener_s_nod_is_its_key_words_with_fillers_and_nothing_more() {
        let ru = of("ru");
        for nod in ["Да.", "угу", "Ага, понятно.", "да-да, ну да", "Ну ясно", "э-э, ага"]
        {
            assert!(ru.listens(nod), "{nod}");
        }
        for said in ["Да, расскажи про вино", "стоп", "нет", "а почему?", "", "да да да да да да да"]
        {
            assert!(!ru.listens(said), "{said}");
        }
        let en = of("en");
        assert!(en.listens("Uh huh, right.") && en.listens("Yeah, okay") && !en.listens("yeah, but why?"));
        let de = Words::read(r#"{"steer": {"filler": ["äh"], "nod": ["ja", "ach so"]}}"#).unwrap();
        assert!(de.listens("Äh, ach so, ja") && !de.listens("ja, und dann?"), "a drafted pack's nod");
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

    /// A stop over our voice (docs/architecture/talk-by-voice.md, «Speaking over the answer»): with the assistant's name,
    /// as «Слух» writes it, or a thanks beside it, its own words come back; «подожди» is a wish of its own; «всё» and
    /// a thanks alone are none.
    #[test]
    fn a_stop_over_the_answer_may_have_a_name_and_a_thanks_beside_it() {
        let ru = of("ru");
        let names: Vec<String> = ["ДиВи", "Эй ДиВи", "Рик"].map(str::to_string).to_vec();
        let hush = |text: &str| ru.hush(text, &names);
        let stop = |words: &str| Some(Hush::Stop(words.to_string()));
        assert_eq!(hush("Хватит!"), stop("хватит"));
        for said in [
            "ДиВи, хватит",
            "Ди Ви, хватит.",
            "Дэви хватит",
            "эй, ДиВи, хватит",
            "хватит, спасибо",
            "ДиВи, хватит, спасибо!",
        ] {
            assert_eq!(hush(said), stop("хватит"), "{said}");
        }
        assert_eq!(hush("Рик, ну хватит уже, спасибо"), stop("хватит"));
        assert_eq!(hush("Рика хватит"), None, "a short name is known as it is");
        for said in ["Подожди", "ну подожди", "ДиВи, подожди, пожалуйста", "дай подумать"]
        {
            assert_eq!(hush(said), Some(Hush::Wait), "{said}");
        }
        for said in
            ["всё", "ДиВи, всё", "спасибо", "нет", "ДиВи", "ДиВи, спасибо", "хватит ли молока", "подожди, а луна", ""]
        {
            assert_eq!(hush(said), None, "{said}");
        }
        assert_eq!(of("en").hush("Deevi, stop it, thanks", &["Deevi".to_string()]), stop("stop it"));
    }

    /// A person ends a call as they do any other, by the handset's words or a goodbye. «Отмени звонок» is of the
    /// calendar, «выключи звонок» of the door, and «пока» also means «not yet» and «meanwhile».
    #[test]
    fn a_call_is_ended_by_the_handsets_words_and_by_a_goodbye() {
        let ru = of("ru");
        let names = ["ДиВи".to_string()];
        let ends = |said: &str| ru.ends_call(said, &names);
        for said in [
            "Сбрось звонок.",
            "Ну всё, сбрось звонок",
            "ДиВи, положи трубку, пожалуйста",
            "Хорошо, спасибо, заканчивай разговор!",
            "давай закончим разговор",
            "отключайся",
            "Можешь больше не слушать.",
        ] {
            assert_eq!(ends(said), Some(EndsCall::Asked), "{said}");
        }
        for said in [
            "Пока!",
            "Спасибо, пока.",
            "Ну всё, пока-пока",
            "Ну всё, спасибо, пока.",
            "ладно, всё, пока",
            "ну ладно, вообще спасибо, до связи",
            "Понятно, спасибо, до свидания!",
            "ДиВи, пока",
            "Пока, ДиВи!",
            "до связи",
        ] {
            assert_eq!(ends(said), Some(EndsCall::Bye), "{said}");
        }
        for said in [
            "не сбрасывай звонок",
            "отмени звонок",
            "выключи звонок",
            "сбрось звонок маме",
            "положи трубку в корзину",
            "спасибо",
            "стоп",
            "а пока",
            "хорошо, а пока…",
            "пока нет",
            "пока не надо",
            "пока я еду, включи музыку",
            "ДиВи",
            "",
        ] {
            assert_eq!(ends(said), None, "{said}");
        }
        let en = |said: &str| of("en").ends_call(said, &["Deevi".to_string()]);
        assert_eq!((en("Okay, hang up, please."), en("End the call")), (Some(EndsCall::Asked), Some(EndsCall::Asked)));
        for said in ["Thanks, bye!", "Goodbye, Deevi.", "well, thank you, goodbye"] {
            assert_eq!(en(said), Some(EndsCall::Bye), "{said}");
        }
        assert_eq!((en("call mom"), en("say goodbye to mom")), (None, None));
        let before = Words::read(r#"{"steer": {"stop": ["stopp"]}}"#).unwrap();
        assert_eq!(before.ends_call("leg auf", &[]), None, "a pack of before has none of them");
    }

    /// The words of every language there is a pack of.
    fn packs() -> Vec<(String, Words)> {
        let dir = format!("{}/../../gateway/locales/sense", env!("CARGO_MANIFEST_DIR"));
        let read = |path: std::path::PathBuf| {
            let words = Words::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
            (path.file_stem().unwrap().to_string_lossy().into_owned(), words)
        };
        let packs: Vec<_> = std::fs::read_dir(dir).unwrap().map(|file| read(file.unwrap().path())).collect();
        assert_eq!(packs.len(), 14);
        packs
    }

    /// Every word of every language's pack ends a call, alone and with the name, a thanks or a filler beside it. One that
    /// asks to is no stop, which would only quiet our voice.
    #[test]
    fn every_end_of_a_call_of_every_pack_is_one() {
        let mut wrong = Vec::new();
        for (lang, words) in packs() {
            let names = ["Deevi".to_string()];
            assert!(!words.call_end.is_empty() && !words.bye.is_empty(), "{lang}");
            let asked = words.call_end.iter().map(|entry| (entry, EndsCall::Asked));
            for (entry, ends) in asked.chain(words.bye.iter().map(|entry| (entry, EndsCall::Bye))) {
                // «Ну, пока» is one, «а пока» is not.
                let goes_on = Words::whole(&words.hanging, entry);
                let entry = entry.join(" ");
                let mut said = vec![entry.clone(), format!("Deevi, {entry}"), format!("{entry}, Deevi")];
                let before = words.close.first().into_iter().chain(words.filler.iter().filter(|_| !goes_on));
                said.extend(before.map(|before| format!("{}, {entry}", before.join(" "))));
                let not = said.into_iter().filter(|said| words.ends_call(said, &names) != Some(ends));
                wrong.extend(not.map(|said| format!("{lang}: «{said}»")));
                if ends == EndsCall::Asked && words.hush(&entry, &names).is_some() {
                    wrong.push(format!("{lang}: «{entry}», a stop"));
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }

    /// Every word of every language's pack: a stop, a cancel and «quiet» stop our voice, alone and with the name and a
    /// thanks beside them, and every «wait» is one, or a stop.
    #[test]
    fn every_stop_and_wait_of_every_pack_is_one_over_our_voice() {
        let mut wrong = Vec::new();
        for (lang, words) in packs() {
            let names = ["Deevi".to_string()];
            assert!(!words.stop.is_empty() && !words.wait.is_empty(), "{lang}");
            for entry in words.stop.iter().chain(&words.cancel).chain(&words.quiet) {
                let entry = entry.join(" ");
                let mut said = vec![entry.clone(), format!("Deevi, {entry}"), format!("{entry}, Deevi")];
                said.extend(words.close.first().map(|thanks| format!("{entry}, {}", thanks.join(" "))));
                let not = said.into_iter().filter(|said| !matches!(words.hush(said, &names), Some(Hush::Stop(_))));
                wrong.extend(not.map(|said| format!("{lang}: «{said}»")));
            }
            for entry in &words.wait {
                let entry = entry.join(" ");
                if words.hush(&entry, &names).is_none() {
                    wrong.push(format!("{lang}: «{entry}», a wait"));
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }

    /// Fillers around a stop or a status are let go, as a long sound is read as its short one (docs/plans/
    /// continuous-talk-b.md, Б4: the owner's «ээ стоп» of 19.12). A phrase of fillers only is taken as it is, and an
    /// entry that holds a filler is found whole first.
    #[test]
    fn fillers_around_the_words_change_nothing() {
        let ru = of("ru");
        for stop in
            ["ээ стоп", "Ну, хватит.", "хватит уже", "остановись, пожалуйста", "Эээээ… стоп!", "так, стоп", "харэ"]
        {
            assert!(ru.stops(stop), "{stop}");
        }
        assert!(ru.stops("всё, хватит") && ru.stops("ладно, всё, стоп") && !ru.stops("всё"));
        for status in ["ну как там?", "а долго ещё?", "слушай, что делаешь?", "что там?", "ну что там"]
        {
            assert!(ru.asks_status(status), "{status}");
        }
        assert!(!ru.stops("ну") && !ru.stops("пожалуйста") && !ru.asks_status("ну"), "fillers only: nothing of them");
        assert!(
            !ru.stops("ээ стоп машина") && !ru.stops("хватит уже искать билеты"),
            "more words: a phrase of its own"
        );
        assert_eq!(ru.after_next("Ну, потом открой почту").as_deref(), Some("открой почту"));
        assert_eq!(
            ru.after_next("а потом открой почту").as_deref(),
            Some("открой почту"),
            "an entry with a filler, whole"
        );
        let en = of("en");
        assert!(
            en.stops("uh, stop")
                && en.stops("okay stop")
                && en.stops("just stop it, please")
                && en.stops("Cut it out!")
        );
        assert!(en.asks_status("so, how's it going?") && en.asks_status("are you done yet"));
        // A filler that is a part of an entry: the entry is found as it is, before any filler is let go.
        let words = Words::read(r#"{"steer": {"stop": ["tama na"], "filler": ["na", "po"]}}"#).unwrap();
        assert!(words.stops("tama na") && words.stops("tama na po") && !words.stops("tama"));
    }

    #[test]
    fn a_letter_said_long_reads_as_twice_and_digits_stay() {
        let ru = of("ru");
        assert_eq!(ru.split("Эээээ, стооооп"), ["ээ", "стооп"], "three or more of one letter are two");
        assert_eq!(ru.split("1000 и 1 000"), ["1000", "и", "1", "000"], "digits stay as they are");
    }

    #[test]
    fn another_pack_s_words_are_found_whole_with_fillers_around() {
        let ru = of("ru");
        let begin = ["давай поговорим", "послушай меня"];
        assert!(ru.says_one_of(&begin, "Давай поговорим!") && ru.says_one_of(&begin, "ну, послушай меня, пожалуйста"));
        assert!(!ru.says_one_of(&begin, "давай поговорим о погоде"));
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
