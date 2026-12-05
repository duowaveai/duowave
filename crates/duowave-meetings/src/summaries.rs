// Adapted from Meetily (https://github.com/Zackriya-Solutions/meetily), frontend/src-tauri/src/summary/templates/types.rs and defaults.rs. MIT License, Copyright (c) 2024 Zackriya Solutions; the license text is in THIRD_PARTY.md.

//! A meeting's notes, written by a language model the program hands in as a [`Summarizer`]: DuoWave's «Мозг», a
//! program's paid cloud, or the person's own key. The layout comes from a [`Template`]: six are built in
//! (`templates/`, adapted from Meetily's), and a program may bring its own.
//!
//! Templates hold no language a person reads: ids, and the headings and instructions for the model in English. The
//! prompt ([`Asked::prompt`]) tells the model to write everything, the headings included, in the meeting's language
//! (or the one the person chose); the program names a template in its own words, by its id.

use std::collections::HashSet;
use std::fmt::Write as _;

use async_trait::async_trait;
use chrono::{DateTime, FixedOffset};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::checkpoints::Recorded;
use crate::transcript::{Transcript, Who};

/// The built-in templates: their ids and files.
pub const BUILT_IN: [(&str, &str); 6] = [
    ("standard_meeting", include_str!("../templates/standard_meeting.json")),
    ("daily_standup", include_str!("../templates/daily_standup.json")),
    ("project_sync", include_str!("../templates/project_sync.json")),
    ("retrospective", include_str!("../templates/retrospective.json")),
    ("client_call", include_str!("../templates/client_call.json")),
    ("psychiatric_session", include_str!("../templates/psychiatric_session.json")),
];

/// How a section is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    /// Prose.
    Paragraph,
    /// A bulleted list.
    List,
    /// A table with the section's columns.
    Table,
    /// A single line (Meetily's `string`).
    Line,
}

/// A section of the notes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    /// Unique in its template.
    pub id: String,
    /// The heading in English, for the model to write in the notes' language.
    pub heading: String,
    /// What the model writes under it.
    pub instruction: String,
    pub format: Format,
    /// A table's columns in English, for the model to write in the notes' language.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<String>,
}

/// The notes' layout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Template {
    /// Lower case letters, digits and `_`; the program words the template by it.
    pub id: String,
    /// What kind of meeting it is for, in English, for the model.
    pub purpose: String,
    pub sections: Vec<Section>,
}

/// Why a template is not one.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TemplateError {
    #[error("not a template: {0}")]
    Json(String),
    #[error("the id `{0}` is not lower case letters, digits and `_`")]
    Id(String),
    #[error("a template without a purpose")]
    NoPurpose,
    #[error("a template without sections")]
    NoSections,
    #[error("section `{0}`: {1}")]
    Section(String, &'static str),
    #[error("two sections are `{0}`")]
    SameSection(String),
}

fn is_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

impl Template {
    /// A template from its JSON, checked.
    pub fn parse(json: &str) -> Result<Template, TemplateError> {
        let template: Template = serde_json::from_str(json).map_err(|error| TemplateError::Json(error.to_string()))?;
        template.validate()?;
        Ok(template)
    }

    /// Checks what a model needs: ids, a purpose, sections with a heading and an instruction, columns for a table
    /// and only for one.
    pub fn validate(&self) -> Result<(), TemplateError> {
        if !is_id(&self.id) {
            return Err(TemplateError::Id(self.id.clone()));
        }
        if self.purpose.trim().is_empty() {
            return Err(TemplateError::NoPurpose);
        }
        if self.sections.is_empty() {
            return Err(TemplateError::NoSections);
        }
        let mut seen = HashSet::new();
        for section in &self.sections {
            let wrong = |why| Err(TemplateError::Section(section.id.clone(), why));
            if !is_id(&section.id) {
                return wrong("its id is not lower case letters, digits and `_`");
            }
            if !seen.insert(section.id.as_str()) {
                return Err(TemplateError::SameSection(section.id.clone()));
            }
            if section.heading.trim().is_empty() {
                return wrong("no heading");
            }
            if section.instruction.trim().is_empty() {
                return wrong("no instruction");
            }
            match (section.format, section.columns.is_empty()) {
                (Format::Table, true) => return wrong("a table without columns"),
                (Format::Table, false) if section.columns.iter().any(|column| column.trim().is_empty()) => {
                    return wrong("a column without a name")
                }
                (Format::Paragraph | Format::List | Format::Line, false) => return wrong("columns, but not a table"),
                _ => {}
            }
        }
        Ok(())
    }
}

/// The built-in templates, in [`BUILT_IN`]'s order.
pub fn built_in() -> Vec<Template> {
    BUILT_IN.iter().filter_map(|(_, json)| Template::parse(json).ok()).collect()
}

/// A built-in template by its id.
pub fn template(id: &str) -> Option<Template> {
    BUILT_IN.iter().find(|(known, _)| *known == id).and_then(|(_, json)| Template::parse(json).ok())
}

/// What a language model is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    /// The instructions: what to write, in which language, laid out how.
    pub system: String,
    /// The meeting itself: when it was, and its transcript.
    pub user: String,
}

impl Prompt {
    /// Both in one text, for a model that takes a single message.
    pub fn whole(&self) -> String {
        format!("{}\n\n{}", self.system, self.user)
    }
}

/// What a summarizer is asked for: a meeting's notes after a template.
#[derive(Debug, Clone, Copy)]
pub struct Asked<'a> {
    pub template: &'a Template,
    pub transcript: &'a Transcript,
    /// The notes' language, a tag such as `ru`: the meeting's, or the one the person chose. None: the language most
    /// of the transcript is in.
    pub language: Option<&'a str>,
    /// When the meeting began, in the person's time zone: the notes' date. None: not said.
    pub started: Option<DateTime<FixedOffset>>,
}

/// A time on the meeting's clock as the transcript shows it: `[mm:ss]`, or `[h:mm:ss]` past an hour.
fn clock(ms: u64) -> String {
    let seconds = ms / 1000;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("[{hours}:{minutes:02}:{seconds:02}]")
    } else {
        format!("[{minutes:02}:{seconds:02}]")
    }
}

/// A side as the transcript in the prompt marks it: words for the model, not for people.
fn side(who: Who) -> &'static str {
    match who {
        Who::You => "You",
        Who::Others => "Others",
    }
}

impl Asked<'_> {
    /// The prompt for a language model, adapted from Meetily's (the skeleton and the section instructions of
    /// `Template::to_markdown_structure` and `to_section_instructions`). It is in English and tells the model to write
    /// the notes in their language.
    pub fn prompt(&self) -> Prompt {
        let language = match self.language.map(str::trim).filter(|code| !code.is_empty()) {
            Some(code) => format!("the language whose ISO 639 code is \"{code}\""),
            None => "the language most of the transcript is in".to_string(),
        };
        let mut system = String::new();
        let _ = writeln!(system, "You write the notes of a meeting from its transcript.");
        let _ = writeln!(system);
        let _ = writeln!(
            system,
            "Write the notes in {language}: the title, every heading, every table column and all of the text. This \
             prompt and the layout below are in English only to describe the notes: translate their headings and \
             columns."
        );
        let _ = writeln!(system);
        let _ = writeln!(system, "The meeting: {}", self.template.purpose.trim());
        let _ = writeln!(system);
        let _ = writeln!(
            system,
            "The transcript is speech recognition of a call recorded on one side, so some words may be misheard. Each \
             line starts with its time from the meeting's start and who spoke. \"You\" is the person the notes are \
             for: call them \"you\" in the notes' language unless the transcript gives their name. \"Others\" is the \
             other side of the call, one person or several, which the recording does not tell apart: use their names \
             when the transcript gives them."
        );
        let _ = writeln!(system);
        let _ = writeln!(
            system,
            "Use only what the transcript says: do not invent names, dates, numbers, decisions or tasks. When the \
             transcript gives nothing for a section, say so in a few words under its heading."
        );
        let _ = writeln!(system);
        let _ = writeln!(system, "Write Markdown in exactly this layout:");
        let _ = writeln!(system);
        let _ = writeln!(system, "# <title>");
        for section in &self.template.sections {
            let _ = writeln!(system);
            let _ = writeln!(system, "## <{}>", section.heading.trim());
        }
        let _ = writeln!(system);
        let _ = writeln!(system, "What goes where:");
        let _ = writeln!(
            system,
            "- The title: analyze the entire transcript and write a concise, descriptive title for the meeting."
        );
        for section in &self.template.sections {
            let form = match section.format {
                Format::Paragraph => "Write it as a paragraph.".to_string(),
                Format::List => "Write it as a bulleted list.".to_string(),
                Format::Line => "Write it as a single line.".to_string(),
                Format::Table => format!("Write it as a table with the columns: {}.", section.columns.join(" | ")),
            };
            let instruction = section.instruction.trim().trim_end_matches('.');
            let _ = writeln!(system, "- \"{}\": {instruction}. {form}", section.heading.trim());
        }

        let mut user = String::new();
        let length = self.transcript.end_ms().div_ceil(60_000);
        match self.started {
            Some(started) => {
                let _ = writeln!(
                    user,
                    "The meeting began on {} at {} (UTC{}) and lasted about {length} min.",
                    started.format("%Y-%m-%d"),
                    started.format("%H:%M"),
                    started.format("%:z")
                );
            }
            None => {
                let _ = writeln!(user, "The meeting lasted about {length} min.");
            }
        }
        let _ = writeln!(user);
        let _ = writeln!(user, "Transcript:");
        for segment in &self.transcript.segments {
            let _ = writeln!(user, "{} {}: {}", clock(segment.start_ms), side(segment.who), segment.text.trim());
        }
        Prompt { system: system.trim_end().to_string(), user: user.trim_end().to_string() }
    }
}

/// Writes a meeting's notes.
#[async_trait]
pub trait Summarizer: Send + Sync {
    /// The notes as `asked.template` lays them out, in `asked.language`: Markdown, the title first. A summarizer on
    /// a language model sends it [`Asked::prompt`].
    async fn summarize(&self, asked: &Asked<'_>, cancel: &CancellationToken) -> anyhow::Result<String>;
}

/// A meeting's notes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    /// The template's id.
    pub template: String,
    /// As the summarizer wrote them: Markdown.
    pub text: String,
}

impl Summary {
    /// The notes' title: their first `# ` heading.
    pub fn title(&self) -> Option<&str> {
        self.text.lines().find_map(|line| line.strip_prefix("# ")).map(str::trim).filter(|title| !title.is_empty())
    }
}

/// A recorded meeting's notes after a template: in `language` when the person chose one, else in the meeting's.
pub async fn summarize(
    summarizer: &dyn Summarizer,
    template: &Template,
    recorded: &Recorded,
    language: Option<&str>,
    cancel: &CancellationToken,
) -> anyhow::Result<Summary> {
    let asked = Asked {
        template,
        transcript: &recorded.transcript,
        language: language.or(recorded.info.language.as_deref()),
        started: Some(recorded.info.started),
    };
    let text = summarizer.summarize(&asked, cancel).await?;
    Ok(Summary { template: template.id.clone(), text: text.trim().to_string() })
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use chrono::TimeZone;

    use super::*;
    use crate::checkpoints::{MeetingInfo, State};
    use crate::transcript::Segment;

    #[test]
    fn the_six_built_in_templates_read_and_hold_together() {
        let templates = built_in();
        assert_eq!(templates.len(), 6, "every built-in template parses and validates");
        for (template, (id, _)) in templates.iter().zip(BUILT_IN) {
            assert_eq!(template.id, id, "a template's id is its file's name");
            assert!(template.sections.len() >= 4);
        }
        let standard = template("standard_meeting").unwrap();
        let actions = standard.sections.iter().find(|section| section.id == "action_items").unwrap();
        assert_eq!(actions.format, Format::Table);
        assert_eq!(actions.columns, ["Owner", "Task", "Due", "Transcript line", "Time"]);
        assert!(template("no_such").is_none());
    }

    #[test]
    fn a_template_that_does_not_hold_together_is_refused() {
        let section = r#"{"id": "summary", "heading": "Summary", "instruction": "Sum up.", "format": "paragraph"}"#;
        let with =
            |id: &str, sections: &str| format!(r#"{{"id": "{id}", "purpose": "A test.", "sections": [{sections}]}}"#);
        assert!(Template::parse(&with("mine", section)).is_ok());
        assert_eq!(Template::parse(&with("Mine!", section)), Err(TemplateError::Id("Mine!".into())));
        assert_eq!(Template::parse(&with("mine", "")), Err(TemplateError::NoSections));
        assert_eq!(
            Template::parse(&with("mine", &format!("{section}, {section}"))),
            Err(TemplateError::SameSection("summary".into()))
        );
        let table = r#"{"id": "tasks", "heading": "Tasks", "instruction": "List them.", "format": "table"}"#;
        assert!(matches!(
            Template::parse(&with("mine", table)),
            Err(TemplateError::Section(_, "a table without columns"))
        ));
        let listed =
            r#"{"id": "tasks", "heading": "Tasks", "instruction": "List.", "format": "list", "columns": ["A"]}"#;
        assert!(matches!(Template::parse(&with("mine", listed)), Err(TemplateError::Section(_, _))));
        let worded = r#"{"id": "mine", "name": "Мой шаблон", "purpose": "A test.", "sections": []}"#;
        assert!(matches!(Template::parse(worded), Err(TemplateError::Json(_))), "no names for people in a template");
    }

    /// A summarizer that answers with what it would ask a model, so the test reads the prompt.
    #[derive(Default)]
    struct Fake {
        asked: Mutex<Vec<Prompt>>,
    }

    #[async_trait]
    impl Summarizer for Fake {
        async fn summarize(&self, asked: &Asked<'_>, _cancel: &CancellationToken) -> anyhow::Result<String> {
            let prompt = asked.prompt();
            self.asked.lock().unwrap().push(prompt.clone());
            Ok(format!("# Договор к пятнице\n\n{}\n", prompt.user.lines().count()))
        }
    }

    fn line(id: u32, who: Who, start_ms: u64, text: &str) -> Segment {
        Segment { id, who, start_ms, end_ms: start_ms + 2_000, text: text.into(), words: Vec::new(), language: None }
    }

    fn recorded(language: Option<&str>) -> Recorded {
        let started = FixedOffset::east_opt(7 * 3600).unwrap().with_ymd_and_hms(2026, 12, 4, 14, 30, 0).unwrap();
        Recorded {
            folder: "meeting".into(),
            info: MeetingInfo {
                id: "m".into(),
                started,
                ended: None,
                language: language.map(String::from),
                state: State::Finished,
                length_ms: 0,
                summary_template: None,
            },
            transcript: Transcript::new(vec![
                line(0, Who::Others, 3_000, "Добрый день! Договор пришлём завтра."),
                line(1, Who::You, 3_725_000, "Отлично, подпишем к пятнице."),
            ]),
            summary: None,
        }
    }

    #[tokio::test]
    async fn the_prompt_lays_out_the_template_and_asks_for_the_meeting_s_language() {
        let fake = Fake::default();
        let template = template("standard_meeting").unwrap();
        let cancel = CancellationToken::new();
        let summary = summarize(&fake, &template, &recorded(Some("ru")), None, &cancel).await.unwrap();
        assert_eq!(summary.template, "standard_meeting");
        assert_eq!(summary.title(), Some("Договор к пятнице"));

        let prompt = fake.asked.lock().unwrap()[0].clone();
        assert!(prompt.system.contains("Write the notes in the language whose ISO 639 code is \"ru\""));
        assert!(prompt.system.contains("translate their headings"));
        assert!(prompt.system.contains("The meeting: General meeting notes"));
        for section in &template.sections {
            assert!(prompt.system.contains(&format!("## <{}>", section.heading)), "{}", section.heading);
            assert!(prompt.system.contains(section.instruction.trim_end_matches('.')), "{}", section.id);
        }
        assert!(prompt.system.contains("a table with the columns: Owner | Task | Due | Transcript line | Time."));
        assert!(prompt
            .user
            .starts_with("The meeting began on 2026-12-04 at 14:30 (UTC+07:00) and lasted about 63 min."));
        assert!(prompt.user.contains("[00:03] Others: Добрый день! Договор пришлём завтра."));
        assert!(prompt.user.contains("[1:02:05] You: Отлично, подпишем к пятнице."));
        assert!(prompt.whole().contains("Transcript:"));

        // The person's choice over the meeting's; no language at all: the transcript's own.
        summarize(&fake, &template, &recorded(Some("ru")), Some("en"), &cancel).await.unwrap();
        summarize(&fake, &template, &recorded(None), None, &cancel).await.unwrap();
        let asked = fake.asked.lock().unwrap();
        assert!(asked[1].system.contains("code is \"en\""));
        assert!(asked[2].system.contains("Write the notes in the language most of the transcript is in"));
    }
}
