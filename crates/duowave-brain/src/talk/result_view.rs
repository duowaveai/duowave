//! A result as the panel reads it (docs/plans/task-threads.md, sections 5, 6 and 14): what it is, where it came from,
//! how it opens in DuoWave and what its small view is made of. The same view stands under a task's row, in its talk, in
//! the chat, in a project and in the gallery.
//!
//! Reading a file for the screen, its small picture and the page's address are the routes'
//! (`crates/duowave-apps/src/client/results.rs`): here is only what the store and the file's name say.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;

use super::chat::AppTitle;
use super::given::Piece;
use super::layer::TalkLayer;
use super::origin::{About, Origin, Shown};
use super::results::{is_file, name_in, Kept, Results, Version, MESSAGE, PAGE, WINDOW};
use super::search_sources::RESULTS;
use super::threads::{self, ThreadKind};
use super::works::made;
use crate::core::identity::Principal;
use crate::core::private::Thing;
use crate::utils::preview;

/// A thing by its id and its name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Named {
    pub id: String,
    pub title: String,
}

/// How a file opens in DuoWave, by its name (section 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    Picture,
    Pdf,
    Text,
    Markdown,
    /// Read with its headings, lists and tables.
    Document,
    /// Read into rows, a tab for each sheet.
    Table,
    Sound,
    Film,
    /// Its first page, drawn by this computer (a Mac's Quick Look).
    First,
    /// Its kind's mark, «Сохранить» and «Показать в папке».
    None,
}

/// How a file of this name opens.
pub fn look_of(name: &str) -> Look {
    let extension = name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "avif" => Look::Picture,
        "pdf" => Look::Pdf,
        "md" | "markdown" => Look::Markdown,
        "txt" | "log" | "ics" | "json" | "xml" | "yaml" | "yml" | "toml" => Look::Text,
        "docx" | "rtf" => Look::Document,
        "xlsx" | "csv" | "tsv" => Look::Table,
        "mp3" | "m4a" | "wav" | "ogg" => Look::Sound,
        "mp4" | "mov" | "webm" => Look::Film,
        _ if cfg!(target_os = "macos") && (preview::picture(name) || preview::document(name)) => Look::First,
        _ => Look::None,
    }
}

/// Whether the gateway makes a small picture of a file of this name.
pub fn small_of(name: &str) -> bool {
    let extension = name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default();
    let mac = cfg!(target_os = "macos");
    match extension.as_str() {
        // An iPhone's photo is read by the Mac's own tool only.
        "heic" | "heif" => mac,
        // A film's cover frame, where the computer can take one.
        "mp4" | "mov" | "webm" => true,
        _ => preview::picture(name) || (mac && preview::document(name)),
    }
}

/// A file of a result.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileView {
    pub name: String,
    pub ext: String,
    pub size: u64,
    pub look: Look,
    /// A small picture of it can be asked for.
    pub small: bool,
    /// Where it lies in the home's folders: «Показать в папке». None: only our copy is there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// Its bytes can be had: from our copy, or from its place.
    pub there: bool,
    /// A picture's size in pixels, turned as it is to be seen: its place is held before it comes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wide: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub high: Option<u32>,
}

/// A card's parts, drawn by the kit.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CardView {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub parts: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// A connection's window as it was kept.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WindowView {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// When its data was given.
    pub at: u64,
    /// The server says that the tool only reads: «Обновить» may call it again (section 8).
    pub reads: bool,
}

/// A result, one of its versions shown.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultView {
    pub id: String,
    /// `file`, `page`, `card`, `window`, `message`, `widget`, `game`, `theme`, `app`, `draft`, `skill`, `branch`.
    pub kind: String,
    pub title: String,
    /// When its newest version was made, ms since the epoch.
    pub at: u64,
    /// Who made it, for people; none for what a person kept themselves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub made_by: Option<String>,
    /// Where a card or a window came from: the server's or the app's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<Named>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<Named>,
    /// The run that made the version shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work: Option<String>,
    /// The version shown; the newest unless another was asked for.
    pub version: u32,
    /// The newest one.
    pub newest: u32,
    /// This person has not opened it since it changed.
    pub fresh: bool,
    /// A small picture of the version shown can be asked for (`…/small`): a file's, or one the app took of a thing with a
    /// look of its own (result_shots.rs).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub small: bool,
    /// The person's folder has the file as it was: this version waits for «Заменить в папке» or «Положить рядом»
    /// (own_files.rs). An opened result tells what changed.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub waits: bool,
    /// It takes marks (talk/marks.rs): «Отметить» may stand under it wherever it is shown.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mark: bool,
    /// «Убрать» was tapped: it can still be brought back.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub removed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<FileView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<CardView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowView>,
    /// What an answer, a card or a window says, its beginning.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The draft of the Workshop, or the skill's file: where the thing itself lives.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft: Option<String>,
    /// Shown in the chat, and not moved to «Основное» (docs/plans/show-in-chat.md): «Из чата».
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shown: bool,
    /// Not kept: shown from where what a tool gave is held, until `until`, ms since the epoch. Only its bytes and its
    /// words can be asked for, by its `g-…` id.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub passing: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
    /// Of an answer an app marked private: for this screen alone, written down nowhere.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
}

/// A picture beside private words, for the screen that asked (docs/plans/show-in-chat.md, section 6a).
pub fn private(thing: &Thing) -> ResultView {
    let piece = Piece {
        id: thing.id.clone(),
        name: thing.name.clone(),
        size: thing.size,
        wide: Some(thing.wide),
        high: Some(thing.high),
        owner: String::new(),
        thread: None,
        from: thing.from.clone(),
        at: thing.at,
        until: thing.until,
    };
    ResultView { private: true, ..passing(&piece) }
}

/// A thing a tool gave, shown while it is held (talk/given.rs).
pub fn passing(piece: &Piece) -> ResultView {
    let file = FileView {
        ext: piece.name.rsplit_once('.').map(|(_, extension)| extension.to_lowercase()).unwrap_or_default(),
        size: piece.size,
        look: piece.look(),
        small: small_of(&piece.name),
        address: None,
        there: true,
        wide: piece.wide,
        high: piece.high,
        name: piece.name.clone(),
    };
    ResultView {
        id: piece.id.clone(),
        kind: made::FILE.into(),
        title: piece.name.rsplit_once('.').map_or(piece.name.as_str(), |(stem, _)| stem).to_string(),
        at: piece.at,
        made_by: None,
        from: piece.from.clone(),
        project: None,
        task: None,
        work: None,
        version: 1,
        newest: 1,
        fresh: false,
        small: file.small,
        waits: false,
        mark: false,
        removed: false,
        file: Some(file),
        card: None,
        window: None,
        text: None,
        draft: None,
        shown: false,
        passing: true,
        until: Some(piece.until),
        private: false,
    }
}

/// What words point at, for their bubble: a result and a place in it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AboutView {
    pub result: String,
    pub version: u32,
    /// Its name and its kind now; none for a thing that is gone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The words of the place pointed at.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
}

/// The kinds that take marks: a place on some, words alone on a card and a window.
const MARKED: [&str; 5] = [made::FILE, PAGE, MESSAGE, made::CARD, WINDOW];
/// The words of a small view, at most, in characters.
const HEAD_CHARS: usize = 600;

/// Makes the views for one reader; what many results share (a project's name, a task's) is read once.
pub struct Views<'a> {
    talk: &'a TalkLayer,
    results: &'a Results,
    /// The reader, as `seen` names people.
    who: &'a str,
    projects: HashMap<String, Option<Named>>,
    tasks: HashMap<String, Option<Named>>,
}

impl<'a> Views<'a> {
    pub fn new(talk: &'a TalkLayer, results: &'a Results, who: &'a str) -> Views<'a> {
        Views { talk, results, who, projects: HashMap::new(), tasks: HashMap::new() }
    }

    /// The project a chat is; none for a general chat.
    pub fn project(&mut self, thread: Option<&str>) -> Option<Named> {
        let id = thread?;
        let known = self.projects.entry(id.to_string()).or_insert_with(|| {
            let chat = self.talk.chat()?;
            let thread = threads::thread(chat.db(), id).ok().flatten()?;
            (thread.kind == ThreadKind::Project).then_some(Named { id: thread.id, title: thread.title })
        });
        known.clone()
    }

    /// A task's id and its name.
    pub fn task(&mut self, task: Option<&str>) -> Option<Named> {
        let id = task?;
        let known = self
            .tasks
            .entry(id.to_string())
            .or_insert_with(|| self.talk.works().get(id).map(|first| Named { id: id.to_string(), title: first.title }));
        known.clone()
    }

    /// What a line points at (`talk_messages.about`).
    pub fn about(&self, about: &Value) -> Option<AboutView> {
        let about: About = serde_json::from_value(about.clone()).ok()?;
        let kept = self.results.get(&about.result);
        Some(AboutView {
            title: kept.as_ref().map(|kept| kept.title.clone()),
            kind: kept.map(|kept| kept.kind),
            place: about.place.map(|place| place.text).filter(|text| !text.trim().is_empty()),
            result: about.result,
            version: about.version,
        })
    }

    /// The newest version of a result.
    pub fn newest(&mut self, kept: &Kept) -> ResultView {
        let version = self.results.version(&kept.id, kept.version);
        self.at(kept, version.as_ref())
    }

    /// These results, in their order.
    pub fn all(&mut self, kept: &[Kept]) -> Vec<ResultView> {
        kept.iter().map(|kept| self.newest(kept)).collect()
    }

    /// A result with one of its versions shown; none: it has no version in the table (it never happens to a whole row).
    pub fn at(&mut self, kept: &Kept, version: Option<&Version>) -> ResultView {
        let shown = version.map_or(kept.version, |version| version.version);
        let data = version.and_then(|version| self.data(kept, version));
        let words = |data: &Value| data.get("words").and_then(Value::as_str).map(str::trim).map(str::to_string);
        let text = match kept.kind.as_str() {
            MESSAGE => version.and_then(|version| self.results.text_of(kept, version)),
            WINDOW | made::CARD => data.as_ref().and_then(words),
            _ => None,
        };
        let text = text.filter(|text| !text.is_empty()).map(|text| beginning(&text, HEAD_CHARS));
        let file = is_file(&kept.kind).then(|| self.file(kept, version));
        ResultView {
            id: kept.id.clone(),
            kind: kept.kind.clone(),
            title: kept.title.clone(),
            at: version.map_or(kept.updated_at, |version| version.at),
            made_by: self.maker(kept),
            from: kept.of.from.clone(),
            project: self.project(kept.thread.as_deref()),
            task: self.task(kept.task.as_deref()),
            work: version.and_then(|version| version.work.clone()).or_else(|| kept.work.clone()),
            version: shown,
            newest: kept.version,
            fresh: !kept.seen_by(self.who),
            waits: is_file(&kept.kind) && shown == kept.version && self.results.waits(kept),
            mark: self.talk.marks().is_some() && MARKED.contains(&kept.kind.as_str()) && kept.removed_at.is_none(),
            removed: kept.removed_at.is_some(),
            small: file.as_ref().is_some_and(|file| file.small && file.there)
                || self.results.shot(&kept.id, shown).is_some(),
            file,
            card: data.as_ref().filter(|_| kept.kind == made::CARD).map(|data| CardView {
                title: data.get("title").and_then(Value::as_str).map(str::to_string),
                parts: data.get("parts").cloned().unwrap_or_else(|| serde_json::json!({})),
                text: text.clone(),
            }),
            window: (kept.kind == WINDOW).then(|| window(kept, data.as_ref(), version)),
            text,
            draft: (made::is_draft(&kept.kind) || kept.kind == made::SKILL).then(|| kept.of.id.clone()),
            shown: kept.shown,
            passing: false,
            until: None,
            private: false,
        }
    }

    /// A card's or a window's data; a card made before the results were kept is still in its work.
    fn data(&self, kept: &Kept, version: &Version) -> Option<Value> {
        if let Some(data) = self.results.data_of(kept, version) {
            return Some(data);
        }
        let work = version.work.as_deref().filter(|_| kept.kind == made::CARD)?;
        let card = self.talk.works().get(work)?.card?;
        Some(serde_json::json!({ "title": card.title, "parts": card.parts, "words": card.words }))
    }

    fn file(&self, kept: &Kept, version: Option<&Version>) -> FileView {
        let name = name_in(&kept.of.id).to_string();
        let file = version.and_then(|version| self.results.file_of(kept, version));
        let size = file.as_ref().and_then(|file| std::fs::metadata(file).ok()).map_or(0, |meta| meta.len());
        FileView {
            ext: name.rsplit_once('.').map(|(_, extension)| extension.to_lowercase()).unwrap_or_default(),
            size,
            look: look_of(&name),
            small: small_of(&name),
            address: self.results.in_place(kept).then(|| kept.of.id.clone()),
            there: file.is_some(),
            wide: version.and_then(|version| version.size).map(|(wide, _)| wide),
            high: version.and_then(|version| version.size).map(|(_, high)| high),
            name,
        }
    }

    /// The system that made it, by its name for people.
    fn maker(&self, kept: &Kept) -> Option<String> {
        let by = kept.made_by.as_deref().filter(|by| !by.starts_with("person-"))?;
        Some(self.talk.systems().map_or_else(|| by.to_string(), |systems| systems.title_of(by)))
    }
}

fn window(kept: &Kept, data: Option<&Value>, version: Option<&Version>) -> WindowView {
    let field = |name: &str| data?.get(name)?.as_str().map(str::to_string);
    WindowView {
        server: field("serverTitle").or_else(|| kept.of.from.clone()),
        tool: field("toolTitle").or_else(|| field("tool")),
        at: version.map_or(kept.updated_at, |version| version.at),
        reads: data.and_then(|data| data.get("readOnly")).and_then(Value::as_bool).unwrap_or(false),
    }
}

/// A text's beginning, with its lines: cut at the end of a word.
fn beginning(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_string();
    }
    let cut: String = text.chars().take(most).collect();
    let ends_there = text.chars().nth(most).is_some_and(char::is_whitespace);
    let word = cut.rfind(char::is_whitespace).filter(|at| !ends_there && *at > most / 2);
    let whole = word.map_or(cut.as_str(), |at| &cut[..at]);
    format!("{}…", whole.trim_end())
}

/// The text of a result given with the words about it, at most, in characters: the rest is opened when it is needed.
const POINTED_CHARS: usize = 3_000;
/// The things of one phrase whose text it gets, at most.
const POINTED_MOST: usize = 3;
/// The words of a place pointed at, at most, in characters.
const PLACE_CHARS: usize = 200;

impl TalkLayer {
    /// The result a person points at, checked: it is there and theirs to see. Its version is one it has, the newest
    /// when the one named is not kept any more.
    pub fn pointing(&self, principal: &Principal, about: About) -> Option<About> {
        let results = self.results()?;
        let kept = results.get(&about.result).filter(|kept| kept.removed_at.is_none())?;
        if !kept.shown_to(&super::chat::owner_of(principal)) {
            return None;
        }
        let version = results.version(&kept.id, about.version).map_or(kept.version, |version| version.version);
        let place = about.place.map(|place| Shown {
            text: beginning(place.text.trim(), PLACE_CHARS),
            path: place.path.trim().chars().take(PLACE_CHARS).collect(),
        });
        let place = place.filter(|place| !place.text.is_empty() || !place.path.is_empty());
        Some(self.pointed(About { result: kept.id, version, place, words: None }))
    }

    /// The thing the face names by its ref, `results:r-…`, at its newest version, when it is this person's to see.
    pub fn about_named(&self, principal: &Principal, named: &str) -> Option<About> {
        let id = named.trim().trim_matches(['[', ']', '`']);
        let id = id.strip_prefix(RESULTS).and_then(|id| id.strip_prefix(':')).unwrap_or(id);
        let version = self.results()?.get(id)?.version;
        self.pointing(principal, About { result: id.to_string(), version, place: None, words: None })
    }

    /// A pointer with its words for a model, as the thing is now.
    pub fn pointed(&self, about: About) -> About {
        About { words: self.pointed_words(&about), ..about }
    }

    /// The result by its name, its version, its file's address, the place in it. None: the thing is gone.
    fn pointed_words(&self, about: &About) -> Option<String> {
        let results = self.results()?;
        let kept = results.get(&about.result)?;
        let mut words = format!("the result «{}» ({}", kept.title, kept.kind);
        if is_file(&kept.kind) && results.in_place(&kept) {
            words.push_str(&format!(", {}", kept.of.id));
        } else if made::is_draft(&kept.kind) {
            words.push_str(&format!(", draft {}", kept.of.id));
        }
        words.push_str(&format!("), version {} of {}", about.version, kept.version));
        if about.version != kept.version {
            words.push_str(", an old one: what lies in its place is the newest");
        }
        if let Some(place) = &about.place {
            if !place.text.is_empty() {
                words.push_str(&format!("; the place in it: «{}»", place.text));
            }
            if !place.path.is_empty() {
                words.push_str(&format!(", at `{}`", place.path));
            }
        }
        Some(words)
    }

    /// What stands in front of the person where they speak, for the face: the project's desk and the timers set in it
    /// (docs/plans/widgets-apps.md, stage 2), the regular task they have open, and the result their words point at,
    /// with its text.
    pub fn in_front(&self, origin: &Origin, titles: Option<AppTitle<'_>>) -> Option<String> {
        let thread = origin.thread.as_deref();
        let desk = thread.and_then(|thread| self.chat()?.desk_note(thread, titles));
        let timers = thread.and_then(|thread| self.timers_here(thread));
        let timed = self.timed_words(origin).map(|timed| {
            format!(
                "The person has this regular task open, and their words are about it: {timed}. A new time, new days or \
                 other work for it is `change_timer` with its id, never a second task beside it."
            )
        });
        let parts: Vec<String> = [desk, timers, timed, self.pointed_text(origin)].into_iter().flatten().collect();
        (!parts.is_empty()).then(|| parts.join("\n"))
    }

    /// What the things its words are about say: a few of them, each its share.
    fn pointed_text(&self, origin: &Origin) -> Option<String> {
        let mut things: Vec<&About> = Vec::new();
        for about in origin.things() {
            if things.iter().all(|known| known.result != about.result) && things.len() < POINTED_MOST {
                things.push(about);
            }
        }
        let each = POINTED_CHARS / things.len().max(1);
        let said: Vec<String> = things.iter().filter_map(|about| self.text_pointed(about, each)).collect();
        (!said.is_empty()).then(|| said.join("\n"))
    }

    fn text_pointed(&self, about: &About, most: usize) -> Option<String> {
        let results = self.results()?;
        let kept = results.get(&about.result)?;
        let text = results.version(&kept.id, about.version).and_then(|version| results.text_of(&kept, &version))?;
        let whole = text.chars().count() <= most;
        let rest = match whole {
            true => String::new(),
            false => format!(" (its beginning; `open_found` {RESULTS}:{} gives more)", kept.id),
        };
        Some(format!(
            "The person has the result «{}» open, and their words are about it. What it says{rest}:\n{}",
            kept.title,
            beginning(&text, most)
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_file_opens_somehow() {
        for (name, look) in [
            ("план.PDF", Look::Pdf),
            ("фото.jpeg", Look::Picture),
            ("смета.xlsx", Look::Table),
            ("смета.csv", Look::Table),
            ("договор.docx", Look::Document),
            ("заметка.md", Look::Markdown),
            ("запись.m4a", Look::Sound),
            ("ролик.mp4", Look::Film),
            ("архив.zip", Look::None),
            ("без расширения", Look::None),
        ] {
            assert_eq!(look_of(name), look, "{name}");
        }
        let first = if cfg!(target_os = "macos") { Look::First } else { Look::None };
        for name in ["показ.pptx", "старый.doc", "фото.heic"] {
            assert_eq!(look_of(name), first, "{name}");
        }
        assert!(small_of("фото.png") && small_of("ролик.mp4") && !small_of("архив.zip") && !small_of("заметка.md"));
    }

    #[test]
    fn a_long_answer_is_cut_at_a_words_end() {
        assert_eq!(beginning("Коротко.", 20), "Коротко.");
        assert_eq!(beginning("Первое слово второе", 14), "Первое слово…");
        assert_eq!(beginning("Первая строка\nВторая строка", 20), "Первая строка\nВторая…");
    }
}
