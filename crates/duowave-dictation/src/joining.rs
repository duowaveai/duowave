//! The recognized pieces of a dictation joined into one text (docs/plans/dictation.md, Д1), with the language pack's
//! rules (docs/plans/hearing-core-and-apps.md, «Language packs»):
//!
//! - a piece said on its own that is one of the pack's commands acts: a new line, a new paragraph, the last piece
//!   deleted, a mark put in (when [`Rules::commands`]). A command is matched only as a whole piece, between pauses:
//!   many marks' names are everyday words too (Hungarian «pont», Galician «coma»);
//! - the pack's filler words go;
//! - for a model that writes no punctuation ([`Rules::spoken_marks`]) the marks' spoken names inside the text become
//!   the marks;
//! - a piece that goes on with a sentence (the text before it has no sentence end) loses its capital, except in the
//!   languages that write their nouns with one; a piece cut by force loses its final full stop.
//!
//! Punctuation, capitals and numbers are otherwise the model's own; the rest is a cleanup's job.

use duowave_hearing::packs::{normalize, Command, Pack};

/// Which of the pack's rules apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rules {
    /// A piece said on its own that is a command acts.
    pub commands: bool,
    /// The model writes no punctuation: the marks' spoken names inside the text become marks.
    pub spoken_marks: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Text(String),
    Break(&'static str),
}

/// The text so far.
#[derive(Debug, Clone, Default)]
pub struct Joiner {
    rules: Rules,
    parts: Vec<Part>,
}

/// Marks that end a sentence, in the scripts of the catalog.
const SENTENCE_ENDS: &[char] = &['.', '?', '!', '…', '。', '？', '！', '։', '।', '॥', '۔', '؟', '။', '።', '។', '།'];
/// What may close a sentence after its mark: quotes and brackets.
const CLOSERS: &[char] = &['"', '\'', '»', '”', '’', ')', ']', '」', '』', '）'];

fn ends_sentence(text: &str) -> bool {
    text.trim_end().trim_end_matches(CLOSERS).ends_with(SENTENCE_ENDS)
}

/// Whether a character is written without spaces around it: Chinese and Japanese.
fn unspaced(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}')
}

/// `text` as it goes in right after `before`, another dictation's text in the same field: with a space between them,
/// where the script writes one and neither side brings its own.
pub fn after(before: &str, text: &str) -> String {
    let (Some(last), Some(first)) = (before.chars().last(), text.chars().next()) else { return text.to_string() };
    let apart = !last.is_whitespace() && !unspaced(last) && !unspaced(first);
    if apart && (first.is_alphanumeric() || matches!(first, '«' | '“' | '"' | '(' | '¿' | '¡' | '„' | '—' | '–'))
    {
        format!(" {text}")
    } else {
        text.to_string()
    }
}

/// Languages that write every noun with a capital: a piece going on with a sentence keeps its capital there.
fn nouns_capitalized(language: Option<&str>) -> bool {
    matches!(language, Some("de" | "lb"))
}

/// The first letter in lower case, unless the first word is all capitals (an abbreviation) or a single letter («I»).
fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    let Some(first) = chars.next() else { return String::new() };
    let second = chars.clone().next();
    let word_goes_on = second.is_some_and(char::is_alphabetic);
    if !first.is_uppercase() || !word_goes_on || second.is_some_and(char::is_uppercase) {
        return text.to_string();
    }
    first.to_lowercase().chain(chars).collect()
}

fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

impl Joiner {
    pub fn new(rules: Rules) -> Joiner {
        Joiner { rules, parts: Vec::new() }
    }

    /// A recognized piece: its text, whether it was cut by force, its language, and the pack of that language.
    pub fn push(&mut self, heard: &str, forced: bool, language: Option<&str>, pack: Option<&Pack>) {
        let heard = heard.trim();
        if heard.is_empty() {
            return;
        }
        if let (true, Some(pack)) = (self.rules.commands, pack) {
            if let Some(command) = pack.command(heard) {
                self.act(command, pack);
                return;
            }
        }
        let mut words: Vec<String> = heard.split_whitespace().map(str::to_string).collect();
        if let Some(pack) = pack {
            words = drop_fillers(words, pack);
            if self.rules.spoken_marks {
                let (leading, rest) = spoken_marks(words, pack);
                if let Some(mark) = leading {
                    self.attach(&mark);
                }
                words = rest;
            }
        }
        let mut text = words.join(" ");
        if text.is_empty() {
            return;
        }
        if forced && text.ends_with('.') && !text.ends_with("..") {
            text.pop();
        }
        if let Some(Part::Text(before)) = self.parts.last() {
            if !ends_sentence(before) && !nouns_capitalized(language) {
                text = lower_first(&text);
            }
        }
        self.parts.push(Part::Text(text));
    }

    fn act(&mut self, command: Command, pack: &Pack) {
        match command {
            Command::NewLine => self.parts.push(Part::Break("\n")),
            Command::NewParagraph => self.parts.push(Part::Break("\n\n")),
            Command::DeleteLast | Command::Undo => {
                self.parts.pop();
            }
            _ => {
                if let Some(mark) = pack.mark(command) {
                    self.attach(mark);
                }
            }
        }
    }

    /// A mark at the end of the text so far: a sentence end takes the place of a comma before it.
    fn attach(&mut self, mark: &str) {
        let Some(Part::Text(text)) = self.parts.last_mut() else { return };
        put_mark(text, mark);
    }

    /// The text so far.
    pub fn text(&self) -> String {
        let mut text = String::new();
        let mut after_text = false;
        for part in &self.parts {
            match part {
                Part::Text(piece) => {
                    let joined = text.chars().last().zip(piece.chars().next());
                    if after_text && !joined.is_some_and(|(before, after)| unspaced(before) && unspaced(after)) {
                        text.push(' ');
                    }
                    text.push_str(piece);
                    after_text = true;
                }
                Part::Break(newlines) => {
                    text.truncate(text.trim_end_matches(' ').len());
                    text.push_str(newlines);
                    after_text = false;
                }
            }
        }
        text.trim().to_string()
    }

    pub fn is_empty(&self) -> bool {
        self.text().is_empty()
    }
}

fn put_mark(text: &mut String, mark: &str) {
    if mark.starts_with(SENTENCE_ENDS) {
        let kept = text.trim_end_matches([',', '،', '，', '、']).len();
        text.truncate(kept);
    }
    if !text.ends_with(mark) {
        text.push_str(mark);
    }
}

/// The phrases of a pack as words, the longest first, so «dấu chấm hỏi» is found before «dấu chấm».
fn phrases<'a>(list: impl Iterator<Item = (&'a str, Command)>) -> Vec<(Vec<String>, Command)> {
    let mut phrases: Vec<(Vec<String>, Command)> =
        list.map(|(phrase, command)| (phrase.split(' ').map(str::to_string).collect(), command)).collect();
    phrases.sort_by_key(|(words, _)| std::cmp::Reverse(words.len()));
    phrases
}

/// How many words from `at` say the phrase, as packs keep words.
fn says(words: &[String], at: usize, phrase: &[String]) -> bool {
    at + phrase.len() <= words.len()
        && words[at..at + phrase.len()].iter().zip(phrase).all(|(word, said)| normalize(word) == *said)
}

/// The words without the pack's fillers. A filler's sentence end moves to the word before it; a capital it had at a
/// sentence's start moves to the word after it.
fn drop_fillers(words: Vec<String>, pack: &Pack) -> Vec<String> {
    if pack.fillers.is_empty() {
        return words;
    }
    let fillers = phrases(pack.fillers.iter().map(|filler| (filler.as_str(), Command::Undo)));
    let mut kept: Vec<String> = Vec::new();
    let mut capital_next = false;
    let mut at = 0;
    while at < words.len() {
        if let Some((filler, _)) = fillers.iter().find(|(filler, _)| says(&words, at, filler)) {
            let first = &words[at];
            let last = &words[at + filler.len() - 1];
            if first.chars().next().is_some_and(char::is_uppercase) {
                capital_next = true;
            }
            let end: String = last.chars().rev().take_while(|c| SENTENCE_ENDS.contains(c)).collect();
            if !end.is_empty() {
                if let Some(before) = kept.last_mut() {
                    let end: String = end.chars().rev().collect();
                    put_mark(before, &end);
                }
            }
            at += filler.len();
            continue;
        }
        let word = &words[at];
        kept.push(if capital_next { upper_first(word) } else { word.clone() });
        capital_next = false;
        at += 1;
    }
    kept
}

/// The marks' spoken names turned into marks: a mark joins the word before it, and the word after a sentence end gets
/// a capital. A name at the very start of the piece gives its mark back for the text before the piece.
fn spoken_marks(words: Vec<String>, pack: &Pack) -> (Option<String>, Vec<String>) {
    let names = phrases(
        pack.commands
            .iter()
            .filter(|(command, _)| command.mark().is_some())
            .flat_map(|(command, phrases)| phrases.iter().map(move |phrase| (phrase.as_str(), *command))),
    );
    if names.is_empty() {
        return (None, words);
    }
    let mut kept: Vec<String> = Vec::new();
    let mut leading = None;
    let mut capital_next = false;
    let mut at = 0;
    while at < words.len() {
        if let Some((name, command)) = names.iter().find(|(name, _)| says(&words, at, name)) {
            let mark = pack.mark(*command).unwrap_or_default().to_string();
            match kept.last_mut() {
                Some(before) => put_mark(before, &mark),
                None => leading = Some(mark.clone()),
            }
            capital_next = mark.starts_with(SENTENCE_ENDS);
            at += name.len();
            continue;
        }
        let word = &words[at];
        kept.push(if capital_next { upper_first(word) } else { word.clone() });
        capital_next = false;
        at += 1;
    }
    (leading, kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use duowave_hearing::packs::for_language;

    fn joined(rules: Rules, language: &str, pieces: &[(&str, bool)]) -> String {
        let pack = for_language(language);
        let mut joiner = Joiner::new(rules);
        for (text, forced) in pieces {
            joiner.push(text, *forced, Some(language), pack.as_deref());
        }
        joiner.text()
    }

    const ALL: Rules = Rules { commands: true, spoken_marks: false };

    #[test]
    fn a_dictation_after_another_in_the_same_field_is_set_off_by_a_space() {
        assert_eq!(after("Привет.", "Как дела?"), " Как дела?");
        assert_eq!(after("Привет.", "«Да»"), " «Да»");
        assert_eq!(after("Список:\n", "Молоко"), "Молоко");
        assert_eq!(after("Привет", ", мир"), ", мир");
        assert_eq!(after("Привет.", "\nКак дела?"), "\nКак дела?");
        assert_eq!(after("你好。", "再见"), "再见");
        assert_eq!(after("", "Привет."), "Привет.");
    }

    #[test]
    fn a_piece_going_on_with_a_sentence_loses_its_capital_and_a_forced_cut_its_full_stop() {
        let text =
            joined(Rules::default(), "ru", &[("Привет, присылаю договор.", true), ("Посмотри до пятницы.", false)]);
        assert_eq!(text, "Привет, присылаю договор посмотри до пятницы.");
        let text = joined(Rules::default(), "ru", &[("Привет.", false), ("Как дела?", false)]);
        assert_eq!(text, "Привет. Как дела?", "a sentence that ended keeps the next capital");
        let text = joined(Rules::default(), "en", &[("So", false), ("I think NASA did it.", false)]);
        assert_eq!(text, "So I think NASA did it.", "«I» and abbreviations keep their capitals");
        let text = joined(Rules::default(), "en", &[("We met", false), ("NASA engineers.", false)]);
        assert_eq!(text, "We met NASA engineers.");
        let text = joined(Rules::default(), "de", &[("Ich sehe", false), ("Häuser am See.", false)]);
        assert_eq!(text, "Ich sehe Häuser am See.", "German nouns keep their capitals");
        let text = joined(Rules::default(), "en", &[("Wait...", true)]);
        assert_eq!(text, "Wait...", "an ellipsis is not a full stop to drop");
    }

    #[test]
    fn chinese_and_japanese_pieces_join_without_a_space() {
        assert_eq!(joined(Rules::default(), "zh", &[("你好。", false), ("我们走吧。", false)]), "你好。我们走吧。");
        assert_eq!(joined(Rules::default(), "ja", &[("こんにちは。", false), ("元気？", false)]), "こんにちは。元気？");
    }

    #[test]
    fn a_piece_said_alone_that_is_a_command_acts() {
        let text = joined(ALL, "ru", &[("Купить молоко", false), ("Новая строка.", false), ("Хлеб", false)]);
        assert_eq!(text, "Купить молоко\nХлеб");
        let text = joined(ALL, "ru", &[("Первое.", false), ("Новый абзац", false), ("Второе.", false)]);
        assert_eq!(text, "Первое.\n\nВторое.");
        let text = joined(ALL, "en", &[("Hello there.", false), ("I hate this.", false), ("Scratch that.", false)]);
        assert_eq!(text, "Hello there.");
        let text = joined(ALL, "en", &[("Is it ready", false), ("Question mark.", false), ("Yes", false)]);
        assert_eq!(text, "Is it ready? Yes");
        let text = joined(ALL, "en", &[("Wait,", false), ("period", false)]);
        assert_eq!(text, "Wait.", "a full stop takes the place of a comma");
        let text = joined(ALL, "hi", &[("नमस्ते", false), ("पूर्ण विराम", false)]);
        assert!(text.ends_with('।'), "{text}: Hindi's own full stop");
    }

    #[test]
    fn commands_are_text_when_they_are_off_or_inside_a_sentence() {
        let text = joined(Rules::default(), "en", &[("New line.", false)]);
        assert_eq!(text, "New line.");
        let text = joined(ALL, "en", &[("Draw a new line here.", false)]);
        assert_eq!(text, "Draw a new line here.");
    }

    #[test]
    fn fillers_go_with_their_marks_handed_on() {
        let text = joined(Rules::default(), "ru", &[("Эм, давай встретимся э в среду, ммм.", false)]);
        assert_eq!(text, "Давай встретимся в среду.");
        let text = joined(Rules::default(), "en", &[("Um, I think, uh, yes.", false)]);
        assert_eq!(text, "I think, yes.");
        let text = joined(Rules::default(), "en", &[("Umbrella", false)]);
        assert_eq!(text, "Umbrella");
    }

    #[test]
    fn the_marks_spoken_names_become_marks_for_a_model_without_punctuation() {
        let rules = Rules { commands: true, spoken_marks: true };
        let text =
            joined(rules, "ru", &[("привет запятая как дела вопросительный знак у меня всё хорошо точка", false)]);
        assert_eq!(text, "привет, как дела? У меня всё хорошо.");
        let text = joined(rules, "ru", &[("пиши", false), ("запятая потом", false)]);
        assert_eq!(text, "пиши, потом");
    }

    #[test]
    fn a_language_without_a_pack_keeps_the_text_as_the_model_gave_it() {
        let mut joiner = Joiner::new(ALL);
        joiner.push("Um new line", false, Some("xx"), None);
        assert_eq!(joiner.text(), "Um new line");
        assert!(!joiner.is_empty());
        assert!(Joiner::new(ALL).is_empty());
    }
}
