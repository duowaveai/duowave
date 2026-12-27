//! How much of an answer is said aloud (the owner's decision of 19.12, variant В). A device with a screen says the
//! answer's first part, one or two sentences of plain speech, and shows the rest in its chat: lists, links, prices,
//! paths, code. A phone in a call is one too since 26.12 (docs/plans/voiced-results.md). A device with no screen says it all, as before. «Прочитай полностью» says it all on a screen too, in
//! plain speech, naming what stays in the chat (a path, a link, code) instead of reading it.
//!
//! The model marks where its details begin with a line of its own, `[details]` (`SCREEN_ANSWER` asks for it); with no
//! such line, the first list, code block, heading, quote, table or rule ends the spoken part. A plain paragraph after a
//! blank line is still speech: a story told aloud is not cut after its first paragraph.

use std::sync::LazyLock;

use regex::Regex;

use super::phrase_splitter::{clean_for_speech, Cut};

/// How much of an answer the voice says.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Aloud {
    /// All of it, cleaned for a voice: a device with no screen (a station), as always.
    #[default]
    All,
    /// The first part: a screen shows the rest.
    First,
    /// All of it, asked for («прочитай полностью»): paths, links and code are named, not read.
    Retold,
}

impl Aloud {
    /// For an answer on a device: the first part where a screen shows the rest, all of it where the person asked to
    /// hear it whole or there is no screen.
    pub fn of(screen: bool, phrase: &str) -> Aloud {
        match screen {
            false => Aloud::All,
            true if asks_whole(phrase) => Aloud::Retold,
            true => Aloud::First,
        }
    }
}

/// The instruction a screen's answer adds to the model's: the spoken part first, then the details for the chat.
pub const SCREEN_ANSWER: &str = "This answer goes to a chat on a screen, and only its first part is said aloud. \
Start with one or two short sentences of plain speech that carry the main thing: no Markdown, links, paths or code \
in them (the rule against lists, markup and links is for this part). If details help (a list, links, prices, paths, \
code, steps), write a line `[details]` after those sentences and then the details in Markdown for the chat: they are \
not said. A short plain answer has no second part and no such line.";

/// The instruction when the person asked to hear the whole answer.
pub const RETOLD_ANSWER: &str = "The person asked to hear the whole answer: say all of it as plain speech, with no \
Markdown and no `[details]` line. Never read out paths, links or code: say that they are in the chat.";

/// Words the voice says for what stays in the chat, in the answer's language.
struct Words {
    details: &'static str,
    answer: &'static str,
    path: &'static str,
    link: &'static str,
    code: &'static str,
}

const RU: Words = Words {
    details: "Подробности в чате.",
    answer: "Ответ в чате.",
    path: "путь в чате",
    link: "ссылка в чате",
    code: "код в чате",
};

const EN: Words = Words {
    details: "The details are in the chat.",
    answer: "The answer is in the chat.",
    path: "the path is in the chat",
    link: "the link is in the chat",
    code: "the code is in the chat",
};

/// What the person says to hear the whole answer, normalized.
const WHOLE: &[&str] = &[
    "прочитай полностью",
    "прочитай целиком",
    "прочитай все",
    "прочитай весь",
    "зачитай полностью",
    "зачитай целиком",
    "расскажи подробно",
    "расскажи подробнее",
    "расскажи полностью",
    "скажи полностью",
    "read it all",
    "read all of it",
    "read the whole",
    "read it in full",
    "read everything",
    "read it out in full",
    "tell me in detail",
    "tell me everything",
];

/// Whether the phrase asks to hear the whole answer.
pub fn asks_whole(phrase: &str) -> bool {
    let normalized = crate::skills::text::normalize(phrase);
    let padded = format!(" {normalized} ");
    WHOLE.iter().any(|words| padded.contains(&format!(" {words} ")))
}

static MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\\?\[\s*(details|подробности|подробно)\s*\\?\]:?").unwrap());
// A line cut right after its mark («1.» at a piece's end) is a list's line too.
static LIST_ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:[-*+•]|\d+[.)])(?:\s|$)").unwrap());
static RULE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:-{3,}|\*{3,}|_{3,})$").unwrap());
static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]\n]*)\]\(([^)\s]+)\)").unwrap());
static URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:https?://|www\.)[^\s)»]+").unwrap());
static INLINE_CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`+([^`\n]+?)`+").unwrap());
static PATH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(^|[\s(«])((?:~|\.{1,2})?/[\w.~-]+(?:/[\w.~-]*)*|[A-Za-z]:\\[\w.~\\-]+)").unwrap());

/// The marker of the details in a line: what stands before it and after it. A model puts it on a line of its own, as it
/// was asked, or before words of the same line. A link «[details](…)» is not it.
fn marked(line: &str) -> Option<(&str, &str)> {
    let found = MARKER.find(line)?;
    let after = &line[found.end()..];
    (!after.starts_with('(')).then(|| (&line[..found.start()], after))
}

fn is_fence(line: &str) -> bool {
    line.starts_with("```") || line.starts_with("~~~")
}

/// A line that begins the details where the model marked none: a list, code, a heading, a quote, a table, a rule.
fn opens_details(line: &str) -> bool {
    LIST_ITEM.is_match(line)
        || is_fence(line)
        || line.starts_with('#')
        || line.starts_with('>')
        || line.starts_with('|')
        || RULE.is_match(line)
}

fn is_path(text: &str) -> bool {
    PATH.is_match(text.trim())
}

/// Code rather than a word: what a voice must not read.
fn is_code(text: &str) -> bool {
    text.chars().count() > 30 || text.contains(|c: char| "(){}[]=;<>$|\\".contains(c))
}

/// A piece of the answer as a voice may say it: link labels and not addresses, a path or code named and not read,
/// no marks.
fn speakable(text: &str, words: &Words) -> String {
    let text = INLINE_CODE.replace_all(text, |caps: &regex::Captures| {
        let inner = &caps[1];
        if is_path(inner) {
            words.path.to_string()
        } else if is_code(inner) {
            words.code.to_string()
        } else {
            inner.to_string()
        }
    });
    let text = LINK.replace_all(&text, |caps: &regex::Captures| {
        let label = caps[1].trim();
        if label.is_empty() || URL.is_match(label) {
            words.link.to_string()
        } else {
            label.to_string()
        }
    });
    let text = URL.replace_all(&text, words.link);
    let text = PATH.replace_all(&text, |caps: &regex::Captures| format!("{}{}", &caps[1], words.path));
    clean_for_speech(&text.replace('|', ", "))
}

/// Splits an answer's pieces into what is said and what is only shown, as they stream.
#[derive(Debug, Clone, Default)]
pub struct VoiceGate {
    aloud: Aloud,
    /// The answer's language is Russian: decided by its first letters.
    russian: Option<bool>,
    /// The next piece begins a line.
    mid_line: bool,
    in_fence: bool,
    /// The spoken part is over (`First`).
    ended: bool,
    spoke: bool,
    left_out: bool,
    /// Written text with nothing to say or show yet (a lone line break): it goes with the next piece.
    carried: String,
}

impl VoiceGate {
    pub fn new(aloud: Aloud) -> VoiceGate {
        VoiceGate { aloud, ..VoiceGate::default() }
    }

    fn words(&self) -> &'static Words {
        if self.russian == Some(true) {
            &RU
        } else {
            &EN
        }
    }

    fn learn_language(&mut self, text: &str) {
        if self.russian.is_none() {
            if let Some(letter) = text.chars().find(|c| c.is_alphabetic()) {
                self.russian = Some(matches!(letter, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё'));
            }
        }
    }

    /// A piece of the answer as the splitter cut it, as said and shown pieces: the details marker left out, a voice
    /// part named in words where it is a path, a link or code.
    pub fn pass(&mut self, cut: Cut) -> Vec<Cut> {
        if self.aloud == Aloud::All {
            if !cut.spoken.is_empty() {
                self.spoke = true;
            }
            return vec![cut];
        }
        self.learn_language(&cut.written);
        let mut written = std::mem::take(&mut self.carried);
        written.push_str(&cut.written);
        let (mut voice, mut shown, mut said) = (String::new(), String::new(), String::new());
        // The lines, each parted at its marker; what stands in a block of code is code.
        let (mut lines, mut fenced, mut starts) = (Vec::new(), self.in_fence, !self.mid_line);
        for line in written.split_inclusive('\n') {
            fenced ^= starts && is_fence(line.trim());
            starts = line.ends_with('\n');
            match marked(line).filter(|_| !fenced) {
                None => lines.push((line, false)),
                // The marker's own line goes with it.
                Some((before, after)) if before.trim().is_empty() && after.trim().is_empty() => lines.push(("", true)),
                Some((before, after)) => lines.extend([(before, false), (after.trim_start_matches(' '), true)]),
            }
        }
        for (line, after_marker) in lines {
            let starts = !self.mid_line || after_marker;
            // Before the first words there is nothing the details could follow: what comes is said.
            if after_marker && self.aloud == Aloud::First && (self.spoke || !voice.trim().is_empty()) {
                self.ended = true;
            }
            if line.is_empty() {
                continue;
            }
            self.mid_line = !line.ends_with('\n');
            let trimmed = line.trim();
            let fence = starts && is_fence(trimmed);
            match self.aloud {
                Aloud::First => {
                    if !self.ended && starts && opens_details(trimmed) {
                        self.ended = true;
                    }
                    if self.ended {
                        shown.push_str(line);
                    } else {
                        voice.push_str(line);
                    }
                }
                _ => {
                    voice.push_str(line);
                    if fence && !self.in_fence {
                        said.push_str(&format!(" {}. ", self.words().code));
                    } else if !fence && !self.in_fence {
                        said.push_str(line);
                    }
                }
            }
            if fence {
                self.in_fence = !self.in_fence;
            }
        }
        let mut cuts = Vec::new();
        let words = self.words();
        let spoken = match self.aloud {
            Aloud::First => speakable(&voice, words),
            _ => speakable(&said, words),
        };
        if spoken.is_empty() {
            // Nothing to say: the text goes with what is shown.
            shown.insert_str(0, &voice);
        } else {
            self.spoke = true;
            cuts.push(Cut { spoken, written: voice, aloud: true });
        }
        if !shown.is_empty() {
            let spoken = clean_for_speech(&shown);
            // A line break or a rule alone tells nothing: it goes with the next piece.
            if !shown.chars().any(char::is_alphanumeric) {
                self.carried = shown;
            } else {
                self.left_out = true;
                cuts.push(Cut { spoken, written: shown, aloud: false });
            }
        }
        cuts
    }

    /// What the voice says when the answer is over: that its details are in the chat, when some were left out. Its
    /// written text is what is still carried (a closing line break).
    pub fn end(&mut self) -> Option<Cut> {
        let carried = std::mem::take(&mut self.carried);
        if self.aloud != Aloud::First || !self.left_out {
            return None;
        }
        let words = self.words();
        let line = if self.spoke { words.details } else { words.answer };
        Some(Cut { spoken: line.to_string(), written: carried, aloud: true })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialog::phrase_splitter::PhraseSplitter;

    /// The answer streamed in small deltas through the splitter and the gate: (said, shown) as joined.
    fn through(aloud: Aloud, text: &str, delta: usize) -> (String, String, Vec<Cut>) {
        let mut splitter = PhraseSplitter::new();
        let mut gate = VoiceGate::new(aloud);
        let mut cuts = Vec::new();
        let chars: Vec<char> = text.chars().collect();
        for piece in chars.chunks(delta) {
            for cut in splitter.push_cuts(&piece.iter().collect::<String>()) {
                cuts.extend(gate.pass(cut));
            }
        }
        for cut in splitter.flush_cuts() {
            cuts.extend(gate.pass(cut));
        }
        cuts.extend(gate.end());
        let said: Vec<&str> = cuts.iter().filter(|cut| cut.aloud).map(|cut| cut.spoken.as_str()).collect();
        let shown: String = cuts.iter().map(|cut| cut.written.as_str()).collect();
        (said.join(" "), shown, cuts)
    }

    const ANSWER: &str = "Нашла три рейса, дешевле всего во вторник.\n\n[details]\n\n- **Вт**, 8:10 — 4 200 ₽, [Aviasales](https://aviasales.ru/x)\n- Ср, 9:30 — 5 100 ₽\n\nФайл лежит в `~/Downloads/рейсы.csv`.";

    #[test]
    fn a_screen_says_the_first_part_and_shows_the_rest_without_the_marker() {
        for delta in [1, 4, 9, 200] {
            let (said, shown, _) = through(Aloud::First, ANSWER, delta);
            assert_eq!(said, "Нашла три рейса, дешевле всего во вторник. Подробности в чате.", "delta {delta}");
            assert_eq!(shown, ANSWER.replace("[details]\n", ""), "delta {delta}");
        }
    }

    /// The hand check of 25.12: «[details] Здесь написано …» stood in the chat as it came. The marker before words of its
    /// own line is taken out as well: at the answer's start they are said, after the first words they are the details.
    #[test]
    fn a_marker_before_words_of_its_line_is_taken_out() {
        for delta in [1, 5, 200] {
            let first = "[details] Здесь написано «Релизы».\n\nЭто ссылка.";
            let (said, shown, _) = through(Aloud::First, first, delta);
            assert_eq!(said, "Здесь написано «Релизы». Это ссылка.", "delta {delta}");
            assert_eq!(shown, "Здесь написано «Релизы».\n\nЭто ссылка.", "delta {delta}");
            let later = "Нашла три рейса. [details] Вторник в восемь.\nСреда в девять.";
            let (said, shown, _) = through(Aloud::First, later, delta);
            assert_eq!(said, "Нашла три рейса. Подробности в чате.", "delta {delta}");
            assert!(!shown.contains("details") && shown.contains("Вторник в восемь."), "delta {delta}: {shown}");
        }
        let own_line = "[details]\nСемь утра.";
        assert_eq!(through(Aloud::First, own_line, 3).0, "Семь утра.", "nothing was said before it");
        let link = "Читай [details](https://example.org/x).";
        assert_eq!(through(Aloud::First, link, 200).1, link);
        let code = "Вот:\n```\na[details]\n```\nГотово.";
        assert_eq!(through(Aloud::First, code, 200).1, code);
    }

    #[test]
    fn with_no_marker_a_list_or_code_ends_the_spoken_part_and_a_plain_answer_is_said_whole() {
        let listed = "Вот шаги.\n1. Открой настройки.\n2. Нажми «Сеть».";
        assert_eq!(through(Aloud::First, listed, 3).0, "Вот шаги. Подробности в чате.");
        let coded = "Запусти так:\n```\nnpm run dev\n```";
        assert_eq!(through(Aloud::First, coded, 5).0, "Запусти так: Подробности в чате.");
        let story = "Жил-был ёжик.\n\nОднажды он нашёл яблоко. Конец.";
        assert_eq!(through(Aloud::First, story, 4).0, "Жил-был ёжик. Однажды он нашёл яблоко. Конец.");
        assert_eq!(through(Aloud::First, "Сейчас семь утра.", 3).0, "Сейчас семь утра.");
    }

    #[test]
    fn an_answer_that_starts_with_its_details_says_where_it_is() {
        assert_eq!(through(Aloud::First, "- один\n- два", 2).0, "Ответ в чате.");
        assert_eq!(
            through(Aloud::First, "Here you go.\n\n- one\n- two", 2).0,
            "Here you go. The details are in the chat."
        );
    }

    #[test]
    fn paths_links_and_code_are_never_read_aloud() {
        let said =
            through(Aloud::First, "Открой `/etc/hosts`, см. https://example.org и [доку](https://x.io), `a = b;`.", 3)
                .0;
        assert_eq!(said, "Открой путь в чате, см. ссылка в чате и доку, код в чате.");
        let said = through(Aloud::First, "Лежит в ~/Projects/site, нажми `Enter`.", 3).0;
        assert_eq!(said, "Лежит в путь в чате, нажми Enter.");
    }

    #[test]
    fn retold_says_everything_and_names_what_stays_in_the_chat() {
        let (said, shown, _) = through(Aloud::Retold, ANSWER, 4);
        assert!(said.starts_with("Нашла три рейса, дешевле всего во вторник."), "{said}");
        assert!(said.contains("Вт, 8:10") && said.contains("Aviasales") && said.contains("путь в чате"), "{said}");
        assert!(!said.contains("http") && !said.contains("Подробности"), "{said}");
        assert_eq!(shown, ANSWER.replace("[details]\n", ""));
        let code = through(Aloud::Retold, "Так:\n```\nlet a = 1;\n```\nГотово.", 3).0;
        assert_eq!(code, "Так: код в чате. Готово.");
    }

    #[test]
    fn with_no_screen_everything_is_said_as_before() {
        let (said, shown, cuts) = through(Aloud::All, ANSWER, 4);
        assert!(cuts.iter().all(|cut| cut.aloud));
        assert!(said.contains("Вт, 8:10") && said.contains("[details]"), "{said}");
        assert_eq!(shown, ANSWER);
    }

    #[test]
    fn the_whole_answer_is_asked_in_both_languages() {
        assert!(asks_whole("Прочитай полностью"));
        assert!(asks_whole("а расскажи подробнее, пожалуйста"));
        assert!(asks_whole("Read it all, please"));
        assert!(!asks_whole("Прочитай книгу"));
        assert_eq!(Aloud::of(false, "прочитай полностью"), Aloud::All);
        assert_eq!(Aloud::of(true, "прочитай полностью"), Aloud::Retold);
        assert_eq!(Aloud::of(true, "который час"), Aloud::First);
    }
}
