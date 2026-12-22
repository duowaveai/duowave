//! Tool calls a model wrote as text. DeepSeek writes its calls in a markup of its own (DSML), and its service turns
//! them into `tool_calls`; now and then it does not, and the markup comes as the answer's words:
//!
//! ```text
//! <｜DSML｜tool_calls>
//! <｜DSML｜invoke name="play_music">
//! <｜DSML｜parameter name="query" string="true">chillout</｜DSML｜parameter>
//! </｜DSML｜invoke>
//! </｜DSML｜tool_calls>
//! ```
//!
//! The bars come full-width or plain, one or two a side, spaces may stand between the parts, and the wrapper has had
//! several names (`function_calls`, `tool_calls`) or is missing. A value is never escaped: `string="true"` is the text
//! as it stands, `string="false"` is JSON.
//!
//! `ToolMarkup` takes the text as it streams and gives back only the words: a tag split between chunks is waited for,
//! and a `<` that begins no tag goes on as text at once it is told apart. Which of the calls may run is the caller's to
//! say (openai_chat.rs): only those whole and offered.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Map, Value};

use super::llm_client::{LlmTool, ToolCall};

const MARK: &str = "DSML";

static ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"([A-Za-z_]+)\s*=\s*"([^"]*)""#).unwrap());

fn attribute<'a>(attributes: &'a str, name: &str) -> Option<&'a str> {
    ATTRIBUTE
        .captures_iter(attributes)
        .find(|found| &found[1] == name)
        .and_then(|found| found.get(2))
        .map(|value| value.as_str())
}

/// What a `<` in the text begins.
#[derive(Debug, PartialEq)]
enum Look {
    /// Ordinary text.
    Text,
    /// It may be a tag: the text ended before it could be told.
    Maybe,
    /// A tag of the markup with its `>` still to come.
    Begun {
        closing: bool,
    },
    Tag(Tag),
}

#[derive(Debug, PartialEq)]
struct Tag {
    closing: bool,
    /// `invoke`, `parameter` or the wrapper's name.
    name: String,
    attributes: String,
    /// Bytes from `<` to `>`.
    len: usize,
}

/// The bars and spaces at the start of `text` (and the `/` of a closing tag, when it may stand there): how many bars,
/// whether the `/` was met, and what follows.
fn bars(text: &str, slash: bool) -> (usize, bool, &str) {
    let (mut bars, mut closing) = (0, false);
    for (at, c) in text.char_indices() {
        match c {
            '|' | '｜' => bars += 1,
            '/' if slash && !closing && bars == 0 => closing = true,
            c if c.is_whitespace() => {}
            _ => return (bars, closing, &text[at..]),
        }
    }
    (bars, closing, "")
}

/// `text` begins with `<`.
fn look(text: &str) -> Look {
    let (before, closing, rest) = bars(&text[1..], true);
    if rest.is_empty() {
        return Look::Maybe;
    }
    if before == 0 {
        return Look::Text;
    }
    let Some(rest) = rest.strip_prefix(MARK) else {
        return if MARK.starts_with(rest) { Look::Maybe } else { Look::Text };
    };
    let (after, _, rest) = bars(rest, false);
    if after == 0 {
        return if rest.is_empty() { Look::Maybe } else { Look::Text };
    }
    let Some(end) = rest.find('>') else { return Look::Begun { closing } };
    let inside = rest[..end].trim();
    let (name, attributes) = inside.split_once(char::is_whitespace).unwrap_or((inside, ""));
    let len = text.len() - rest.len() + end + 1;
    Look::Tag(Tag { closing, name: name.to_string(), attributes: attributes.to_string(), len })
}

/// A value as the model wrote it.
#[derive(Debug, Clone, PartialEq)]
struct Parameter {
    name: String,
    /// `string="true"` — text, `"false"` — JSON; None — the tag did not say.
    string: Option<bool>,
    value: String,
}

/// A call as the model wrote it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Written {
    /// Empty while its tag was not read.
    pub tool: String,
    parameters: Vec<Parameter>,
    /// Something in it does not read: it is no call.
    broken: bool,
}

impl Written {
    /// A parameter's text, when it was written whole.
    pub fn text_of(&self, name: &str) -> Option<&str> {
        self.parameters.iter().find(|parameter| parameter.name == name).map(|parameter| parameter.value.as_str())
    }

    /// The call as any other: its input by the tag's word on each value, else by the tool's schema. A value that is
    /// not the JSON it was said to be fails the call alone, and the model hears why, as with a call that came right.
    pub fn call(&self, tool: &LlmTool) -> ToolCall {
        let mut input = Map::new();
        let mut error = None;
        for Parameter { name, string, value } in &self.parameters {
            let text = || Value::String(value.clone());
            let read = serde_json::from_str::<Value>(value.trim());
            let taken = match string {
                Some(true) => text(),
                Some(false) => match read {
                    Ok(read) => read,
                    Err(_) => {
                        error.get_or_insert_with(|| format!("the argument {name} is not valid JSON"));
                        text()
                    }
                },
                None if tool.parameters["properties"][name.as_str()]["type"] == json!("string") => text(),
                None => read.unwrap_or_else(|_| text()),
            };
            input.insert(name.clone(), taken);
        }
        let written = error.is_some().then(|| Value::Object(input.clone()).to_string());
        ToolCall {
            id: format!("call_{}", uuid::Uuid::new_v4().simple()),
            name: self.tool.clone(),
            input: if error.is_some() { Map::new() } else { input },
            error,
            written,
        }
    }
}

/// What the text held besides its words, once it is over.
#[derive(Debug, Default, PartialEq)]
pub struct Found {
    /// The words still held back when the text ended.
    pub words: String,
    /// The calls written whole, in order.
    pub calls: Vec<Written>,
    /// The call the text broke off in.
    pub unfinished: Option<Written>,
    /// Any tag of the markup was there.
    pub seen: bool,
    /// A call was at least begun: an opening tag was there.
    pub begun: bool,
}

/// Tells the words of a streamed text from the tool calls written in it.
#[derive(Debug, Default)]
pub struct ToolMarkup {
    /// Text not told apart yet: from a `<` that may begin a tag.
    held: String,
    /// Blank text before the first word: it goes with the word, and with nothing when a call comes instead.
    blank: String,
    worded: bool,
    wrapped: bool,
    call: Option<Written>,
    parameter: Option<Parameter>,
    calls: Vec<Written>,
    seen: bool,
    begun: bool,
}

impl ToolMarkup {
    /// The next piece of the text; back come the words in it that are surely words.
    pub fn push(&mut self, piece: &str) -> String {
        self.held.push_str(piece);
        let held = std::mem::take(&mut self.held);
        let mut words = String::new();
        let mut from = 0;
        while from < held.len() {
            let Some(at) = held[from..].find('<').map(|at| from + at) else {
                self.text(&held[from..], &mut words);
                break;
            };
            self.text(&held[from..at], &mut words);
            match look(&held[at..]) {
                Look::Text => {
                    self.text("<", &mut words);
                    from = at + 1;
                }
                Look::Maybe | Look::Begun { .. } => {
                    self.held = held[at..].to_string();
                    break;
                }
                Look::Tag(tag) => {
                    from = at + tag.len;
                    self.tag(&tag);
                }
            }
        }
        words
    }

    /// The text is over.
    pub fn finish(mut self) -> Found {
        let mut words = String::new();
        let held = std::mem::take(&mut self.held);
        let mut cut_tag = false;
        if !held.is_empty() {
            match look(&held) {
                Look::Begun { closing } => {
                    self.seen = true;
                    self.begun |= !closing;
                    cut_tag = !closing;
                }
                _ => self.text(&held, &mut words),
            }
        }
        if !self.seen {
            words.insert_str(0, &std::mem::take(&mut self.blank));
        }
        let nothing_in_it = self.wrapped && self.calls.is_empty();
        let unfinished = self.call.take().or_else(|| (cut_tag || nothing_in_it).then(Written::default));
        Found { words, calls: self.calls, unfinished, seen: self.seen, begun: self.begun }
    }

    /// Text between the tags: a parameter's value, or words. Anything else inside a call breaks it; between the
    /// calls of a wrapper it is nobody's.
    fn text(&mut self, text: &str, words: &mut String) {
        if let Some(parameter) = &mut self.parameter {
            parameter.value.push_str(text);
        } else if let Some(call) = &mut self.call {
            call.broken |= !text.trim().is_empty();
        } else if !self.wrapped {
            if !self.worded && text.trim().is_empty() {
                self.blank.push_str(text);
                return;
            }
            self.worded = true;
            words.push_str(&std::mem::take(&mut self.blank));
            words.push_str(text);
        }
    }

    fn tag(&mut self, tag: &Tag) {
        self.seen = true;
        self.begun |= !tag.closing;
        match (tag.name.as_str(), tag.closing) {
            ("invoke", false) => {
                // One begun before it was never closed: it is no call.
                self.parameter = None;
                let tool = attribute(&tag.attributes, "name").unwrap_or_default().trim().to_string();
                self.call = Some(Written { broken: tool.is_empty(), tool, parameters: Vec::new() });
            }
            ("invoke", true) => {
                let unclosed = self.parameter.take().is_some();
                if let Some(call) = self.call.take().filter(|call| !call.broken && !unclosed) {
                    self.calls.push(call);
                }
            }
            ("parameter", false) => {
                let name = attribute(&tag.attributes, "name").unwrap_or_default().trim().to_string();
                let string = attribute(&tag.attributes, "string").map(|string| string == "true");
                // Without a call around it, it is a call that does not read: its value is still not for the voice.
                let call = self.call.get_or_insert_with(|| Written { broken: true, ..Written::default() });
                call.broken |= self.parameter.is_some() || name.is_empty() || call.text_of(&name).is_some();
                self.parameter = Some(Parameter { name, string, value: String::new() });
            }
            ("parameter", true) => {
                let parameter = self.parameter.take();
                if let Some(call) = &mut self.call {
                    match parameter {
                        Some(parameter) => call.parameters.push(parameter),
                        None => call.broken = true,
                    }
                }
            }
            (_, false) => self.wrapped = true,
            (_, true) => {
                self.wrapped = false;
                self.call = None;
                self.parameter = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The markup as DeepSeek's own encoder writes it.
    const WHOLE: &str = "<｜DSML｜tool_calls>\n<｜DSML｜invoke name=\"play_music\">\n\
<｜DSML｜parameter name=\"query\" string=\"true\">chillout</｜DSML｜parameter>\n\
<｜DSML｜parameter name=\"count\" string=\"false\">5</｜DSML｜parameter>\n\
</｜DSML｜invoke>\n</｜DSML｜tool_calls>";

    fn tool() -> LlmTool {
        LlmTool {
            name: "play_music".into(),
            description: "Music.".into(),
            parameters: json!({"type": "object", "properties": {"query": {"type": "string"}, "count": {"type": "integer"}}}),
        }
    }

    /// The words that came out while the text streamed, and what it held.
    fn read(pieces: &[&str]) -> (String, Found) {
        let mut markup = ToolMarkup::default();
        let mut words: String = pieces.iter().map(|piece| markup.push(piece)).collect();
        let found = markup.finish();
        words.push_str(&found.words);
        (words, found)
    }

    fn inputs(found: &Found) -> Vec<Value> {
        found.calls.iter().map(|call| Value::Object(call.call(&tool()).input)).collect()
    }

    #[test]
    fn a_whole_call_is_read_in_every_dress_it_comes_in() {
        let whole = json!({"query": "chillout", "count": 5});
        let bare = WHOLE
            .strip_prefix("<｜DSML｜tool_calls>\n")
            .and_then(|text| text.strip_suffix("\n</｜DSML｜tool_calls>"))
            .unwrap();
        for text in [
            WHOLE.to_string(),
            WHOLE.replace("tool_calls", "function_calls"),
            // As the station said it: two bars a side and a space.
            WHOLE.replace("｜DSML｜", "｜｜DSML｜｜ "),
            WHOLE.replace('｜', "||"),
            WHOLE.replace('\n', ""),
            bare.to_string(),
            WHOLE.replace("</｜DSML｜tool_calls>", ""),
        ] {
            let (words, found) = read(&[&text]);
            assert_eq!(words, "", "{text}");
            assert_eq!(found.calls[0].tool, "play_music", "{text}");
            assert_eq!(inputs(&found), std::slice::from_ref(&whole), "{text}");
            assert!(found.begun && found.unfinished.is_none(), "{text}");
        }
    }

    #[test]
    fn a_tag_split_anywhere_is_never_let_out() {
        let text = format!("Включаю.\n\n{WHOLE}");
        let chars: Vec<char> = text.chars().collect();
        for size in 1..=chars.len() {
            let pieces: Vec<String> = chars.chunks(size).map(|piece| piece.iter().collect()).collect();
            let pieces: Vec<&str> = pieces.iter().map(String::as_str).collect();
            let (words, found) = read(&pieces);
            assert_eq!(words.trim(), "Включаю.", "by {size}");
            assert_eq!(inputs(&found), [json!({"query": "chillout", "count": 5})], "by {size}");
        }
    }

    #[test]
    fn a_text_cut_anywhere_in_a_call_gives_no_call_and_no_markup() {
        let end = WHOLE.find("</｜DSML｜invoke>").unwrap() + "</｜DSML｜invoke>".len();
        // From the mark on it is told for markup; a shorter end («<｜DS») is held back while the text goes on.
        let start = "<｜DSML｜".len();
        for (at, _) in WHOLE.char_indices().filter(|(at, _)| (start..end).contains(at)) {
            let (words, found) = read(&["Включаю. ", &WHOLE[..at]]);
            assert_eq!(words.trim(), "Включаю.", "{}", &WHOLE[..at]);
            assert!(found.calls.is_empty() && found.unfinished.is_some() && found.begun, "{}", &WHOLE[..at]);
        }
        let (_, found) = read(&[&WHOLE[..WHOLE.find("lout").unwrap()]]);
        assert_eq!(found.unfinished.unwrap().tool, "play_music");
    }

    #[test]
    fn ordinary_text_stays_as_it_is() {
        for text in [
            "2 < 3, а 5 > 4 | конец",
            "| а | б |\n|---|---|\n| <b>1</b> | <|x|> |",
            "if a < b || c << 2 { }",
            "<div>\n  <p>DSML</p>\n</div>",
            "<｜начало｜> и < | DS | >",
            "\n\nСначала пусто",
            "Конец на <",
            "<｜DSM",
            "  \n",
        ] {
            let pieces: Vec<String> = text.chars().map(String::from).collect();
            let pieces: Vec<&str> = pieces.iter().map(String::as_str).collect();
            for pieces in [vec![text], pieces] {
                let (words, found) = read(&pieces);
                assert_eq!(words, text);
                assert!(!found.seen, "{text}");
            }
        }
        // Words that are surely words do not wait for the end.
        let mut markup = ToolMarkup::default();
        assert_eq!(markup.push("Да. "), "Да. ");
        assert_eq!(markup.push("a <"), "a ");
        assert_eq!(markup.push(" b"), "< b");
    }

    #[test]
    fn a_call_that_does_not_read_is_none_and_the_whole_one_beside_it_stays() {
        let invoke = |inside: &str| format!("<｜DSML｜invoke name=\"play_music\">{inside}</｜DSML｜invoke>");
        let query =
            |value: &str| format!("<｜DSML｜parameter name=\"query\" string=\"true\">{value}</｜DSML｜parameter>");
        for broken in [
            invoke("{\"query\": \"chillout\"}"),
            invoke("<｜DSML｜parameter name=\"query\" string=\"true\">chillout"),
            invoke(&format!("{}{}", query("a"), query("b"))),
            invoke("<｜DSML｜parameter string=\"true\">chillout</｜DSML｜parameter>"),
            "<｜DSML｜invoke>x</｜DSML｜invoke>".to_string(),
        ] {
            let text = format!("<｜DSML｜tool_calls>{broken}{}</｜DSML｜tool_calls>Вот.", invoke(&query("jazz")));
            let (words, found) = read(&[&text]);
            assert_eq!(words, "Вот.", "{text}");
            assert_eq!(inputs(&found), [json!({"query": "jazz"})], "{text}");
        }
        // A parameter with no call around it is no call either, and its value is not said.
        let (words, found) = read(&[&query("chillout")]);
        assert_eq!((words.as_str(), found.calls.len(), found.begun), ("", 0, true));
        // A closing tag alone says nothing of a call.
        let (words, found) = read(&["Готово.</｜DSML｜tool_calls>"]);
        assert_eq!((words.as_str(), found.seen, found.begun), ("Готово.", true, false));
    }

    #[test]
    fn a_value_is_text_or_json_as_its_tag_says_or_as_the_tool_takes_it() {
        let call = |parameter: &str| {
            let (_, found) = read(&[&format!("<|DSML|invoke name=\"play_music\">{parameter}</|DSML|invoke>")]);
            found.calls[0].call(&tool())
        };
        let named = |name: &str, string: &str, value: &str| {
            call(&format!("<|DSML|parameter name=\"{name}\"{string}>{value}</|DSML|parameter>"))
        };
        assert_eq!(named("query", " string=\"true\"", "a < b & \"c\"").input["query"], json!("a < b & \"c\""));
        assert_eq!(named("query", " string=\"true\"", "5").input["query"], json!("5"));
        assert_eq!(named("tags", " string=\"false\"", "[1, \"x\"]").input["tags"], json!([1, "x"]));
        assert_eq!(named("query", "", "5").input["query"], json!("5"), "the tool takes text");
        assert_eq!(named("count", "", "5").input["count"], json!(5));
        // Not the JSON it was said to be: the call fails alone, with what was written.
        let broken = named("count", " string=\"false\"", "five");
        assert_eq!(broken.error.as_deref(), Some("the argument count is not valid JSON"));
        assert!(broken.input.is_empty());
        assert_eq!(broken.written.as_deref(), Some("{\"count\":\"five\"}"));
        assert_ne!(call("").id, call("").id, "calls are told apart between rounds");
    }
}
