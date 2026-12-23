//! Instant commands (docs/plans/touch-ux.md, item 6): a few whole commands after the call words run at once, with no
//! model, no Dexter and nothing of the screen leaving the computer. «прокрути вниз», «ещё», «следующая вкладка», «назад»,
//! «открой Заметки», «нажми Enter». The words are the talk packs' (`screen.instant`), every language the home holds;
//! a command matches only whole, so «прокрути вниз и найди письмо Ани» goes to the planner as before. They run through
//! the same rights as a work's steps (the app in front; DuoWave and the password apps never), by key codes, whatever
//! the keyboard's layout. Nothing is said: the pill shows the command for a moment.

use std::time::{Duration, Instant as Moment};

/// How long «ещё» repeats the last scroll or tab.
pub const REPEAT_WITHIN: Duration = Duration::from_secs(15);
/// Wheel notches of a scroll, a little one, and a page.
pub const NOTCHES: i32 = 5;
pub const NOTCHES_LITTLE: i32 = 2;
pub const NOTCHES_PAGE: i32 = 12;
const COUNT_MAX: i32 = 10;

/// What an instant command does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// The wheel at the pointer: positive scrolls down.
    Scroll(i32),
    /// Keys: `cmd+t`, `ctrl+tab`, `return`.
    Keys(&'static str),
    /// Keys that mean this only in a browser (back, forward, reload, a new tab).
    BrowserKeys(&'static str),
    /// An app by the name the person said.
    Open(String),
    /// The last scroll or keys again; `half` — half of the last scroll («ещё немного»).
    Again { half: bool },
}

/// The fixed commands a pack names, by their slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    ScrollDown,
    ScrollDownLittle,
    PageDown,
    ScrollUp,
    ScrollUpLittle,
    PageUp,
    Again,
    LittleMore,
    NextTab,
    PreviousTab,
    Back,
    Forward,
    Reload,
    NewTab,
    Find,
    ZoomIn,
    ZoomOut,
    Undo,
}

/// The keys of a command on this system: what ⌘ does on a Mac, Ctrl does elsewhere, and a browser goes back and forward by
/// Alt with an arrow.
const fn keys(mac: &'static str, elsewhere: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        mac
    } else {
        elsewhere
    }
}

impl Slot {
    fn command(self) -> Command {
        match self {
            Slot::ScrollDown => Command::Scroll(NOTCHES),
            Slot::ScrollDownLittle => Command::Scroll(NOTCHES_LITTLE),
            Slot::PageDown => Command::Scroll(NOTCHES_PAGE),
            Slot::ScrollUp => Command::Scroll(-NOTCHES),
            Slot::ScrollUpLittle => Command::Scroll(-NOTCHES_LITTLE),
            Slot::PageUp => Command::Scroll(-NOTCHES_PAGE),
            Slot::Again => Command::Again { half: false },
            Slot::LittleMore => Command::Again { half: true },
            Slot::NextTab => Command::Keys("ctrl+tab"),
            Slot::PreviousTab => Command::Keys("ctrl+shift+tab"),
            Slot::Back => Command::BrowserKeys(keys("cmd+[", "alt+left")),
            Slot::Forward => Command::BrowserKeys(keys("cmd+]", "alt+right")),
            Slot::Reload => Command::BrowserKeys(keys("cmd+r", "ctrl+r")),
            Slot::NewTab => Command::BrowserKeys(keys("cmd+t", "ctrl+t")),
            Slot::Find => Command::Keys(keys("cmd+f", "ctrl+f")),
            Slot::ZoomIn => Command::Keys(keys("cmd+=", "ctrl+=")),
            Slot::ZoomOut => Command::Keys(keys("cmd+-", "ctrl+-")),
            Slot::Undo => Command::Keys(keys("cmd+z", "ctrl+z")),
        }
    }

    /// Whether a count after it multiplies it («прокрути вниз 3»).
    fn counts(self) -> bool {
        matches!(self, Slot::ScrollDown | Slot::ScrollUp | Slot::PageDown | Slot::PageUp)
    }
}

/// The keys «нажми …» may name, as the packs list their spoken names.
pub const KEYS: [&str; 9] = ["return", "escape", "tab", "space", "backspace", "up", "down", "left", "right"];

/// The grammar of every pack the home holds.
#[derive(Debug, Clone, Default)]
pub struct Grammar {
    fixed: Vec<(Vec<String>, Slot)>,
    opens: Vec<Vec<String>>,
    opens_last: Vec<Vec<String>>,
    presses: Vec<Vec<String>>,
    presses_last: Vec<Vec<String>>,
    keys: Vec<(Vec<String>, &'static str)>,
}

impl Grammar {
    /// A phrase for a fixed command.
    pub fn fixed(mut self, slot: Slot, phrases: &[&str]) -> Grammar {
        self.fixed.extend(phrases.iter().map(|phrase| (words(phrase), slot)).filter(|(words, _)| !words.is_empty()));
        self
    }

    /// The words that open an app by the name after them («открой», «open»).
    pub fn opens(mut self, phrases: &[&str]) -> Grammar {
        self.opens.extend(phrases.iter().map(|phrase| words(phrase)).filter(|words| !words.is_empty()));
        self
    }

    /// The words after an app's name that open it, in a language whose verb comes last («Notları aç»).
    pub fn opens_last(mut self, phrases: &[&str]) -> Grammar {
        self.opens_last.extend(phrases.iter().map(|phrase| words(phrase)).filter(|words| !words.is_empty()));
        self
    }

    /// The words after a key's name that press it («Enter'a bas»).
    pub fn presses_last(mut self, phrases: &[&str]) -> Grammar {
        self.presses_last.extend(phrases.iter().map(|phrase| words(phrase)).filter(|words| !words.is_empty()));
        self
    }

    /// The words that press a key by its name after them («нажми», «press»).
    pub fn presses(mut self, phrases: &[&str]) -> Grammar {
        self.presses.extend(phrases.iter().map(|phrase| words(phrase)).filter(|words| !words.is_empty()));
        self
    }

    /// A key's spoken names («энтер», «ввод», «enter» for `return`). A key not in `KEYS` is left out.
    pub fn key(mut self, key: &str, names: &[&str]) -> Grammar {
        if let Some(key) = KEYS.iter().find(|known| **known == key) {
            self.keys.extend(names.iter().map(|name| (words(name), *key)).filter(|(words, _)| !words.is_empty()));
        }
        self
    }

    /// The command, or None: then the planner has it.
    pub fn parse(&self, text: &str) -> Option<Command> {
        let said = words(text);
        if said.is_empty() {
            return None;
        }
        if let Some((_, slot)) = self.fixed.iter().find(|(phrase, _)| *phrase == said) {
            return Some(slot.command());
        }
        // A count: «прокрути вниз 3», «3 раза» is not taken, only the number.
        if let Some((last, rest)) = said.split_last() {
            if let Ok(count) = last.parse::<i32>() {
                let slot = self.fixed.iter().find(|(phrase, slot)| phrase.as_slice() == rest && slot.counts());
                if let (Some((_, slot)), 1..=COUNT_MAX) = (slot, count) {
                    if let Command::Scroll(notches) = slot.command() {
                        return Some(Command::Scroll(notches * count));
                    }
                }
            }
        }
        let key = |name: &[String]| self.keys.iter().find(|(known, _)| known.as_slice() == name).map(|(_, key)| *key);
        if let Some(key) =
            after(&said, &self.presses).and_then(key).or_else(|| before(&said, &self.presses_last).and_then(key))
        {
            return Some(Command::Keys(key));
        }
        // An app's name is short: a longer rest is a task («открой почту и ответь Ане»).
        let spans = spans(text);
        let name = |from: usize, to: usize| Command::Open(text[spans[from].0..spans[to - 1].1].to_string());
        if let Some(rest) = after(&said, &self.opens).filter(|rest| (1..=4).contains(&rest.len())) {
            // The name as said, from its first word to its last («Microsoft Word», «Visual Studio Code»).
            return Some(name(said.len() - rest.len(), said.len()));
        }
        if let Some(rest) = before(&said, &self.opens_last).filter(|rest| (1..=4).contains(&rest.len())) {
            return Some(name(0, rest.len()));
        }
        None
    }
}

/// The grammar of the talk packs the home holds (`screen.instant`).
pub fn of_packs() -> Grammar {
    crate::talk::pack::held()
        .into_iter()
        .fold(Grammar::default(), |grammar, pack| of_words(grammar, pack.screen.instant))
}

/// A pack's instant words added to `grammar`.
pub fn of_words(grammar: Grammar, words: &crate::talk::pack::InstantWords) -> Grammar {
    let grammar = grammar
        .fixed(Slot::ScrollDown, words.scroll_down)
        .fixed(Slot::ScrollDownLittle, words.scroll_down_little)
        .fixed(Slot::PageDown, words.page_down)
        .fixed(Slot::ScrollUp, words.scroll_up)
        .fixed(Slot::ScrollUpLittle, words.scroll_up_little)
        .fixed(Slot::PageUp, words.page_up)
        .fixed(Slot::Again, words.again)
        .fixed(Slot::LittleMore, words.little_more)
        .fixed(Slot::NextTab, words.next_tab)
        .fixed(Slot::PreviousTab, words.previous_tab)
        .fixed(Slot::Back, words.back)
        .fixed(Slot::Forward, words.forward)
        .fixed(Slot::Reload, words.reload)
        .fixed(Slot::NewTab, words.new_tab)
        .fixed(Slot::Find, words.find)
        .fixed(Slot::ZoomIn, words.zoom_in)
        .fixed(Slot::ZoomOut, words.zoom_out)
        .fixed(Slot::Undo, words.undo)
        .opens(words.opens)
        .opens_last(words.opens_last)
        .presses(words.presses)
        .presses_last(words.presses_last);
    words.keys.iter().fold(grammar, |grammar, (key, name)| grammar.key(key, &[name]))
}

/// What «ещё» repeats: the last scroll or keys, while it is fresh.
#[derive(Debug, Clone, Default)]
pub struct Last {
    command: Option<(Command, Moment)>,
}

impl Last {
    /// The command to run now for `command`: «ещё» becomes the last one (or half of its scroll); None — nothing to
    /// repeat, the planner has it.
    pub fn resolve(&mut self, command: Command, now: Moment) -> Option<Command> {
        let resolved = match command {
            Command::Again { half } => {
                let (last, at) = self.command.clone()?;
                if now.duration_since(at) > REPEAT_WITHIN {
                    return None;
                }
                match (last, half) {
                    (Command::Scroll(notches), true) => Command::Scroll((notches.abs() / 2).max(1) * notches.signum()),
                    (last, _) => last,
                }
            }
            command => command,
        };
        if matches!(resolved, Command::Scroll(_) | Command::Keys(_) | Command::BrowserKeys(_)) {
            self.command = Some((resolved.clone(), now));
        }
        Some(resolved)
    }
}

/// A text as lowercase words of letters and digits.
fn words(text: &str) -> Vec<String> {
    spans(text).into_iter().map(|(start, end)| text[start..end].to_lowercase()).collect()
}

/// Where each word of letters and digits starts and ends, in bytes.
fn spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = None;
    for (at, c) in text.char_indices() {
        match (c.is_alphanumeric(), start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                spans.push((from, at));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        spans.push((from, text.len()));
    }
    spans
}

/// The words before one of `ends`, the longest first.
fn before<'a>(said: &'a [String], ends: &[Vec<String>]) -> Option<&'a [String]> {
    ends.iter()
        .filter(|end| said.len() > end.len() && said.ends_with(end))
        .max_by_key(|end| end.len())
        .map(|end| &said[..said.len() - end.len()])
}

/// The words after one of `starts`, the longest first.
fn after<'a>(said: &'a [String], starts: &[Vec<String>]) -> Option<&'a [String]> {
    starts
        .iter()
        .filter(|start| said.len() > start.len() && said.starts_with(start))
        .max_by_key(|start| start.len())
        .map(|start| &said[start.len()..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grammar() -> Grammar {
        Grammar::default()
            .fixed(Slot::ScrollDown, &["прокрути вниз", "вниз", "scroll down"])
            .fixed(Slot::ScrollDownLittle, &["прокрути немного вниз", "чуть ниже"])
            .fixed(Slot::PageUp, &["страница вверх", "page up"])
            .fixed(Slot::Again, &["ещё", "еще", "again"])
            .fixed(Slot::LittleMore, &["ещё немного", "a little more"])
            .fixed(Slot::NextTab, &["следующая вкладка", "next tab"])
            .fixed(Slot::Back, &["назад", "go back"])
            .opens(&["открой", "запусти", "open"])
            .presses(&["нажми", "press"])
            .key("return", &["enter", "энтер", "ввод"])
            .key("space", &["пробел", "space"])
            .key("f13", &["эф тринадцать"])
    }

    #[test]
    fn whole_commands_in_any_pack_match_and_longer_ones_go_to_the_planner() {
        let grammar = grammar();
        assert_eq!(grammar.parse("Прокрути вниз."), Some(Command::Scroll(NOTCHES)));
        assert_eq!(grammar.parse("scroll down"), Some(Command::Scroll(NOTCHES)));
        assert_eq!(grammar.parse("чуть ниже"), Some(Command::Scroll(NOTCHES_LITTLE)));
        assert_eq!(grammar.parse("page up"), Some(Command::Scroll(-NOTCHES_PAGE)));
        assert_eq!(grammar.parse("Следующая вкладка"), Some(Command::Keys("ctrl+tab")));
        assert_eq!(grammar.parse("назад"), Some(Command::BrowserKeys(keys("cmd+[", "alt+left"))));
        assert_eq!(grammar.parse("прокрути вниз и найди письмо Ани"), None);
        assert_eq!(grammar.parse("вниз по течению"), None);
        assert_eq!(grammar.parse(""), None);
    }

    #[test]
    fn a_number_multiplies_a_scroll_and_nothing_else() {
        let grammar = grammar();
        assert_eq!(grammar.parse("прокрути вниз 3"), Some(Command::Scroll(NOTCHES * 3)));
        assert_eq!(grammar.parse("прокрути вниз 300"), None);
        assert_eq!(grammar.parse("следующая вкладка 2"), None);
    }

    #[test]
    fn press_names_a_known_key_only() {
        let grammar = grammar();
        assert_eq!(grammar.parse("нажми Enter"), Some(Command::Keys("return")));
        assert_eq!(grammar.parse("press space"), Some(Command::Keys("space")));
        assert_eq!(grammar.parse("нажми кнопку отправить"), None);
        assert_eq!(grammar.parse("нажми эф тринадцать"), None);
    }

    #[test]
    fn open_takes_a_short_name_as_said() {
        let grammar = grammar();
        assert_eq!(grammar.parse("открой Заметки"), Some(Command::Open("Заметки".into())));
        assert_eq!(grammar.parse("open Visual Studio Code"), Some(Command::Open("Visual Studio Code".into())));
        assert_eq!(grammar.parse("открой Microsoft-Word."), Some(Command::Open("Microsoft-Word".into())));
        assert_eq!(grammar.parse("открой почту и ответь Ане что я опоздаю"), None);
        assert_eq!(grammar.parse("открой"), None);
    }

    #[test]
    fn again_repeats_the_last_scroll_or_keys_while_fresh() {
        let mut last = Last::default();
        let now = Moment::now();
        assert_eq!(last.resolve(Command::Again { half: false }, now), None);
        assert_eq!(last.resolve(Command::Scroll(NOTCHES), now), Some(Command::Scroll(NOTCHES)));
        let soon = now + Duration::from_secs(5);
        assert_eq!(last.resolve(Command::Again { half: false }, soon), Some(Command::Scroll(NOTCHES)));
        assert_eq!(last.resolve(Command::Again { half: true }, soon), Some(Command::Scroll(NOTCHES / 2)));
        assert_eq!(last.resolve(Command::Scroll(-NOTCHES), soon), Some(Command::Scroll(-NOTCHES)));
        assert_eq!(last.resolve(Command::Again { half: true }, soon), Some(Command::Scroll(-NOTCHES / 2)));
        let late = soon + REPEAT_WITHIN + Duration::from_secs(1);
        assert_eq!(last.resolve(Command::Again { half: false }, late), None);
        assert_eq!(last.resolve(Command::Keys("ctrl+tab"), late), Some(Command::Keys("ctrl+tab")));
        assert_eq!(last.resolve(Command::Again { half: true }, late), Some(Command::Keys("ctrl+tab")));
        assert_eq!(last.resolve(Command::Open("Notes".into()), late), Some(Command::Open("Notes".into())));
        assert_eq!(last.resolve(Command::Again { half: false }, late), Some(Command::Keys("ctrl+tab")));
    }

    #[test]
    fn the_packs_words_make_the_grammar_verb_last_too() {
        let grammar = [pack_of("ru"), pack_of("en")]
            .into_iter()
            .fold(Grammar::default(), |grammar, pack| of_words(grammar, pack.screen.instant));
        // Turkish is a draft the server serves: its words as the file holds them.
        let turkish: serde_json::Value =
            serde_json::from_str(include_str!("../../../../gateway/locales/talk/tr.json")).expect("a pack is JSON");
        let instant = &turkish["screen"]["instant"];
        let list = |key: &str| -> Vec<String> {
            instant[key].as_array().expect(key).iter().map(|word| word.as_str().expect(key).to_string()).collect()
        };
        let (opens, presses) = (list("opens_last"), list("presses_last"));
        let mut grammar = grammar
            .opens_last(&opens.iter().map(String::as_str).collect::<Vec<_>>())
            .presses_last(&presses.iter().map(String::as_str).collect::<Vec<_>>());
        for pair in instant["keys"].as_array().expect("keys") {
            grammar = grammar.key(pair[0].as_str().expect("a key"), &[pair[1].as_str().expect("a name")]);
        }
        assert_eq!(grammar.parse("Прокрути вниз"), Some(Command::Scroll(NOTCHES)));
        assert_eq!(grammar.parse("следующая вкладка"), Some(Command::Keys("ctrl+tab")));
        assert_eq!(grammar.parse("нажми энтер"), Some(Command::Keys("return")));
        assert_eq!(grammar.parse("открой Заметки"), Some(Command::Open("Заметки".into())));
        assert_eq!(grammar.parse("Notlar aç"), Some(Command::Open("Notlar".into())));
        assert_eq!(grammar.parse("Enter a bas"), Some(Command::Keys("return")));
        assert_eq!(grammar.parse("scroll down 3"), Some(Command::Scroll(NOTCHES * 3)));
        assert_eq!(grammar.parse("прокрути вниз и найди письмо Ани"), None);
    }

    fn pack_of(code: &str) -> &'static crate::talk::pack::Pack {
        crate::talk::pack::of(code)
    }
}
