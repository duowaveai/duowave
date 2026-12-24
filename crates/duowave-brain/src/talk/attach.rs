//! Files attached at the chat's line (docs/plans/chat-attach.md). A file is held first, then placed when its message
//! is sent: a project's go into its folder `Projects/<name>/`, the general chat's into the home folder `Chat/`. The
//! holding and the placing are the files' floor's (`TalkFiles`, made by crates/duowave-apps, client/attach.rs); this
//! module is the talk's side of it:
//!
//! - the model's question: the person's words and a block per file, in the order of the chips. The text files share
//!   `TEXT_BUDGET` evenly; a short one leaves its unused part to the others, and a cut one ends with where the whole
//!   file lies. A picture, a scan, a file the person did not give to the cloud: its name and place only;
//! - the person's line in the chat keeps the files in its card `{kind: "files", files: [{name, address, size, kind}]}`
//!   (no migration: the card is JSON);
//! - the chat's last files, for the block «Сейчас» and for a work's brief (TalkLayer).
//!
//! A message with files goes to the model itself: the talk's rules, the closed window and the reader do not take it.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::SystemTime;

use serde::Serialize;
use serde_json::{json, Value};

use super::pack::{fill, Pack};
use super::threads::Thread;
use crate::core::identity::Principal;
use crate::dialog::llm::LlmPicture;
use crate::platform::http::ApiError;

/// A folder a work writes its files to, by its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// Its project's, in the home folder's `Projects`.
    Project(String),
    /// Its task's own, in `Agent`: a task in no project.
    Task(String),
}

/// A folder as one work sees it (decision 10): the folder, the time the work was at it, from its start, or from when it
/// was put into the project, to its end (now, while it goes), and what the folder held then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub place: Place,
    pub from: u64,
    pub to: u64,
    /// The folder as the work found it (`TalkFiles::snapshot`): none when the hub did not see it come (a restart since)
    /// or the folder was too big to see whole.
    pub before: Option<Snapshot>,
}

/// What a task takes into the project it became (talk/task_files.rs).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Goes {
    /// The project's folder, by its name.
    pub project: String,
    /// The task's own folder in `Agent`, by its name: it goes whole, if it is there.
    pub own: String,
    /// What it made that lies elsewhere, among the things of other tasks: each a file with those it is made of.
    pub things: Vec<Vec<Loose>>,
}

/// A file that lies among those of other tasks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loose {
    /// Its bus address.
    pub address: String,
    /// Its path in the project's folder.
    pub to: String,
    /// Another task's thing needs it too: the project gets a copy.
    pub shared: bool,
}

/// A file or a whole folder that has another address now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Went {
    pub from: String,
    pub to: String,
}

/// What went into a project's folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Taken {
    pub went: Vec<Went>,
    /// Each rename on the disk, from and to, for the way back.
    pub steps: Vec<(PathBuf, PathBuf)>,
}

/// What a project's folder holds at a moment: each file the folder shows, by its path below the folder, with its size
/// and when it was last written. Two of them, as a work came there and at its end, tell what it made or changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub files: HashMap<String, Stamp>,
}

/// A file as a snapshot holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    pub size: u64,
    pub written: Option<SystemTime>,
}

/// A message carries this many files at most.
pub const MOST_FILES: usize = 5;
/// A file at most this big.
pub const MOST_BYTES: u64 = 25 * 1024 * 1024;
/// The model gets at most this many characters of the files' text per message, about 15 pages.
pub const TEXT_BUDGET: usize = 30_000;
/// The card kind of a person's line with files.
pub const CARD: &str = "files";
/// The chat's last files the block «Сейчас» names.
pub const RECENT: usize = 5;

/// What the model gets of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    /// A text or a document: its text.
    Text(String),
    /// A PDF without a text layer.
    Scan,
    /// A picture: it goes to a model that sees pictures (section 8 of the plan), a blind one gets its name.
    Picture,
    /// Any other file.
    Other,
    /// A text file whose text was not read: why.
    Unread(String),
    /// A file of a closed folder the person did not give to the model in the cloud.
    Withheld,
}

/// A file's kind for the panel's thumbnail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Picture,
    Document,
    Other,
}

/// A file of a message, placed and read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachedFile {
    /// The id it was held by (`a-<12 hex>`).
    pub id: String,
    pub name: String,
    /// Where it lies in the home folder, as people and the model read it: `Projects/Ремонт/смета.csv`.
    pub place: String,
    /// Its bus address: `files/project/Ремонт/смета.csv`, `files/home/Chat/кот.jpg`.
    pub address: String,
    /// Its path on this computer.
    pub path: PathBuf,
    pub size: u64,
    pub kind: Kind,
    pub content: Content,
}

/// A file held for a message not sent yet, as the panel's chip shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Held {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub kind: Kind,
    /// The model answering the chat is in the cloud now: the chip says «уйдёт модели в облаке».
    pub cloud: bool,
    /// A file of a home folder whose tick «модели в облаке можно читать» is off: the chip asks once.
    pub ask: bool,
    /// The model answering the chat sees pictures now: a picture's chip says «Модель видит картинку», else «Эта
    /// модель картинки не видит».
    pub sees: bool,
    /// Where it lies, when it was dropped from inside the home folder: it is used there, not copied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
}

/// The files' floor: what is held, placed into a chat's folder and read for the model.
pub trait TalkFiles: Send + Sync {
    /// A file uploaded by the panel (`POST /api/v1/talk/files`), held under a new id.
    fn hold(&self, principal: &Principal, name: &str, bytes: &[u8]) -> Result<Held, ApiError>;
    /// Files dropped on the app's window, by their paths on this computer: the ones the home folder holds stay where
    /// they lie, the rest are copied. What cannot be held is left out, said in the log.
    fn hold_paths(&self, paths: &[PathBuf]) -> Vec<Held>;
    /// The held files of these ids a person may use.
    fn held(&self, principal: &Principal, ids: &[String]) -> Vec<Held>;
    /// A chip's cross: the file leaves the holding place.
    fn forget(&self, principal: &Principal, id: &str) -> Result<(), ApiError>;
    /// A held picture made small, as a JPEG.
    fn preview(&self, principal: &Principal, id: &str) -> Result<Vec<u8>, ApiError>;
    /// The held files `ids` of a person's message in `thread`, placed into its folder and read, in the order given.
    /// `given` — the files of a closed home folder the person gave to the model in the cloud (once, for this file).
    fn take(
        &self,
        principal: &Principal,
        thread: &Thread,
        ids: &[String],
        given: &[String],
    ) -> Result<Vec<AttachedFile>, ApiError>;
    /// A file a work made, by its bus address (docs/plans/landing-chat-tasks.md §8): its name, its folder as people
    /// read it, the first lines of a text. None: no such file here.
    fn glance(&self, _address: &str) -> Option<Glance> {
        None
    }
    /// Where a file of this bus address lies on the disk. None: no such file here.
    fn file_at(&self, _address: &str) -> Option<PathBuf> {
        None
    }
    /// A file's words, read by its kind; none for a picture, a scan and what has none.
    fn text_at(&self, _file: &std::path::Path) -> Option<String> {
        None
    }
    /// The files new in a work's own folder, or with `output` those new or changed in that folder since the work came
    /// there (docs/plans/projects-board.md, decision 10): their addresses and names.
    fn made_in(&self, _work: &str, _output: Option<&Output>) -> Vec<(String, String)> {
        Vec::new()
    }
    /// What a folder holds now, as a work comes to it. None: a folder too big to see whole, or no files' floor.
    fn snapshot(&self, _place: &Place) -> Option<Snapshot> {
        None
    }
    /// A task's files go into its project's folder. Nothing there is written over, and all of them go or none.
    fn take_to_project(&self, _goes: &Goes) -> Result<Taken, String> {
        Err("no files' floor".into())
    }
    /// The way back: the base did not take their new addresses.
    fn put_back(&self, _taken: &Taken) {}
    /// How many files a project's `output` holds (docs/plans/projects-board.md, decision 10), by the project's folder
    /// name. None: no such folder yet.
    fn output_count(&self, _project: &str) -> Option<usize> {
        None
    }
    /// «Сохранить в Документы»: a copy of the file at `address` in the home's «Документы»; the place it got there.
    /// `remote`: asked from outside the home, where a folder kept at home stays closed.
    fn keep(&self, _principal: &Principal, _address: &str, _remote: bool) -> Result<String, ApiError> {
        Err(ApiError::conflict(crate::tr!(plugins::home_folder_is)))
    }
}

/// A look at a file a work made, for its sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Glance {
    pub name: String,
    /// Its folder as people read it: «Works/dw-1a2b3c4d», «Agent».
    pub folder: String,
    /// The first lines of a text, at most a few; none for other files.
    pub lines: Vec<String>,
}

/// A size as people read it: «340 КБ», «2,1 МБ».
pub fn size_words(size: u64, pack: &Pack) -> String {
    let (kb, mb, point) = pack.files.units;
    if size < 1024 * 1024 {
        return format!("{} {kb}", size.div_ceil(1024).max(1));
    }
    let tenths = (size * 10).div_ceil(1024 * 1024);
    let number = if tenths.is_multiple_of(10) {
        format!("{}", tenths / 10)
    } else {
        format!("{}{point}{}", tenths / 10, tenths % 10)
    };
    format!("{number} {mb}")
}

/// The shares of the text budget: evenly, a short text's unused part to the others.
fn shares(lengths: &[usize], budget: usize) -> Vec<usize> {
    let mut shares = vec![0; lengths.len()];
    let mut left: Vec<usize> = (0..lengths.len()).collect();
    let mut budget = budget;
    while !left.is_empty() {
        let even = budget / left.len();
        let (short, long): (Vec<usize>, Vec<usize>) = left.iter().partition(|&&at| lengths[at] <= even);
        if short.is_empty() {
            for at in long {
                shares[at] = even;
            }
            break;
        }
        for at in short {
            shares[at] = lengths[at];
            budget -= lengths[at];
        }
        left = long;
    }
    shares
}

/// The model's question: the words, then a block per file. With no words, the files and the ask to say what is in
/// them. `seen` — the ids of the pictures that go with it to a model that sees (`pictures_of`); every other picture is
/// named as one the model does not see.
pub fn question(words: &str, files: &[AttachedFile], pack: &Pack, seen: &[String]) -> String {
    let lengths: Vec<usize> = files
        .iter()
        .map(|file| match &file.content {
            Content::Text(text) => text.chars().count(),
            _ => 0,
        })
        .collect();
    let shares = shares(&lengths, TEXT_BUDGET);
    let mut blocks = Vec::new();
    let words = words.trim();
    if !words.is_empty() {
        blocks.push(words.to_string());
    }
    for (at, file) in files.iter().enumerate() {
        let named = [("name", file.name.as_str()), ("place", file.place.as_str())];
        let block = match &file.content {
            Content::Text(text) => {
                let share = shares[at];
                let whole = lengths[at] <= share;
                let mut shown: String = text.chars().take(share).collect();
                if !whole {
                    shown = shown.trim_end().to_string();
                    shown.push('\n');
                    shown.push_str(&fill(pack.files.cut, &[("place", &file.place)]));
                }
                format!("{}\n{shown}", fill(pack.files.text, &named))
            }
            Content::Scan => fill(pack.files.scan, &named),
            Content::Picture if seen.contains(&file.id) => fill(pack.files.picture_seen, &named),
            Content::Picture => fill(pack.files.picture, &named),
            Content::Other => {
                let size = size_words(file.size, pack);
                fill(pack.files.other, &[named[0], named[1], ("size", &size)])
            }
            Content::Unread(why) => fill(pack.files.unread, &[named[0], named[1], ("why", why)]),
            Content::Withheld => fill(pack.files.withheld, &named),
        };
        blocks.push(block);
    }
    if words.is_empty() && !files.is_empty() {
        blocks.push(pack.files.only_files.to_string());
    }
    blocks.join("\n\n")
}

/// The pictures of a message made small for a model that sees, in the order of the chips, with their ids. A picture
/// that cannot be opened is left out, said in the log: the model gets its name.
pub fn pictures_of(files: &[AttachedFile]) -> Vec<(String, LlmPicture)> {
    files
        .iter()
        .filter(|file| file.content == Content::Picture)
        .filter_map(|file| match crate::utils::preview::for_model(&file.path) {
            Ok(bytes) => Some((file.id.clone(), LlmPicture::jpeg(bytes))),
            Err(error) => {
                tracing::warn!(target: "talk", "a picture of the chat does not go to the model: {error}");
                None
            }
        })
        .collect()
}

/// The card of the person's line: the files, without their text.
pub fn card(files: &[AttachedFile]) -> Value {
    let files: Vec<Value> = files
        .iter()
        .map(|file| json!({ "name": file.name, "address": file.address, "size": file.size, "kind": file.kind }))
        .collect();
    json!({ "kind": CARD, "files": files })
}

/// The files' names a line's card names: for the home's search.
pub fn names_of(card: &Value) -> Vec<String> {
    if card.get("kind").and_then(Value::as_str) != Some(CARD) {
        return Vec::new();
    }
    card.get("files")
        .and_then(Value::as_array)
        .map(|files| {
            files.iter().filter_map(|file| file.get("name").and_then(Value::as_str)).map(str::to_string).collect()
        })
        .unwrap_or_default()
}

/// A message carries no more files than it may.
pub fn few_enough(ids: &[String]) -> Result<(), ApiError> {
    match ids.len() > MOST_FILES {
        true => Err(ApiError::field("files", crate::tr!(plugins::no_more_than_most, most = MOST_FILES))),
        false => Ok(()),
    }
}

/// The files a line's card names, with their bus addresses.
pub fn addresses_of(card: &Value) -> Vec<(String, String)> {
    let files = card.get("files").and_then(Value::as_array).filter(|_| card.get("kind") == Some(&json!(CARD)));
    let text = |file: &Value, key: &str| file.get(key).and_then(Value::as_str).map(str::to_string);
    files.into_iter().flatten().filter_map(|file| Some((text(file, "name")?, text(file, "address")?))).collect()
}

/// What the journal and the chat keep of a message without words: its files' names.
pub fn said_of(words: &str, files: &[AttachedFile]) -> String {
    if !words.trim().is_empty() || files.is_empty() {
        return words.trim().to_string();
    }
    files.iter().map(|file| file.name.as_str()).collect::<Vec<_>>().join(", ")
}

/// A file the chat attached lately: what the brain and a work's brief name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatFile {
    pub name: String,
    pub place: String,
    pub path: PathBuf,
    /// When it was attached (ms since the epoch).
    pub at: u64,
}

impl ChatFile {
    pub fn of(file: &AttachedFile, at: u64) -> ChatFile {
        ChatFile { name: file.name.clone(), place: file.place.clone(), path: file.path.clone(), at }
    }
}

/// The line of «Сейчас»: the chat's last files with their places; none when there are none.
pub fn recent_line(files: &[ChatFile], pack: &Pack) -> Option<String> {
    if files.is_empty() {
        return None;
    }
    let list: Vec<String> =
        files.iter().rev().take(RECENT).map(|file| format!("{} ({})", file.name, file.place)).collect();
    Some(fill(pack.files.recent, &[("list", &list.join(", "))]))
}

/// A work's brief with the places of the files attached for it: the agent reads them whole.
pub fn brief_with(brief: &str, files: &[ChatFile], pack: &Pack) -> String {
    if files.is_empty() || brief.trim().is_empty() {
        return brief.to_string();
    }
    let mut text = format!("{}\n\n{}", brief.trim_end(), pack.files.brief);
    for file in files {
        text.push_str(&format!("\n- {}", file.path.display()));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::text::Lang;

    fn file(name: &str, place: &str, content: Content) -> AttachedFile {
        AttachedFile {
            id: format!("a-{name}"),
            name: name.into(),
            place: place.into(),
            address: format!("files/home/{place}"),
            path: PathBuf::from(format!("/home/DuoWave/{place}")),
            size: 2_200_000,
            kind: Kind::Document,
            content,
        }
    }

    fn ru() -> &'static Pack {
        super::super::pack::of(Lang::Ru)
    }

    #[test]
    fn a_picture_for_a_model_that_sees_goes_made_small_and_is_named_as_attached() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("кот.png");
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(3000, 1000, image::Rgb([20, 120, 200]))
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        std::fs::write(&path, bytes.into_inner()).unwrap();
        let mut cat = file("кот.png", "Chat/кот.png", Content::Picture);
        cat.path = path;
        let mut broken = file("сломан.jpg", "Chat/сломан.jpg", Content::Picture);
        broken.path = dir.path().join("нет такого.jpg");
        let files = [cat, broken, file("смета.csv", "Chat/смета.csv", Content::Text("1".into()))];

        let pictures = pictures_of(&files);
        assert_eq!(pictures.len(), 1, "a picture that does not open stays a name");
        let (id, picture) = &pictures[0];
        assert_eq!(id, "a-кот.png");
        assert_eq!(picture.media_type, "image/jpeg");
        let small = image::load_from_memory(&picture.bytes).unwrap();
        assert_eq!((small.width(), small.height()), (1568, 523));

        let seen: Vec<String> = pictures.iter().map(|(id, _)| id.clone()).collect();
        let asked = question("Что на картинке?", &files, ru(), &seen);
        assert!(asked.contains("Файл «кот.png» (Chat/кот.png): это картинка, она приложена к сообщению."));
        assert!(asked.contains("Файл «сломан.jpg» (Chat/сломан.jpg): это картинка, картинку модель не видит."));
    }

    #[test]
    fn the_budget_is_shared_evenly_and_a_short_text_leaves_its_part_to_the_others() {
        assert_eq!(shares(&[100, 100], 1000), vec![100, 100]);
        assert_eq!(shares(&[100, 5000, 5000], 1000), vec![100, 450, 450]);
        assert_eq!(shares(&[5000, 5000], 1000), vec![500, 500]);
        assert_eq!(shares(&[0, 700, 200], 1000), vec![0, 700, 200]);
        assert_eq!(shares(&[], 1000), Vec::<usize>::new());
    }

    #[test]
    fn the_question_carries_the_words_and_a_block_per_file() {
        let files = [
            file("смета.csv", "Projects/Ремонт/смета.csv", Content::Text("плитка;1200".into())),
            file("кот.jpg", "Chat/кот.jpg", Content::Picture),
            file("скан.pdf", "Chat/скан.pdf", Content::Scan),
            file("архив.zip", "Chat/архив.zip", Content::Other),
            file("договор.docx", "Documents/договор.docx", Content::Withheld),
        ];
        let asked = question("Что тут главное?", &files, ru(), &[]);
        assert!(asked.starts_with("Что тут главное?\n\nФайл «смета.csv» (Projects/Ремонт/смета.csv):\nплитка;1200"));
        assert!(asked.contains("Файл «кот.jpg» (Chat/кот.jpg): это картинка, картинку модель не видит."));
        assert!(asked.contains("в PDF нет текста — это скан"));
        assert!(asked.contains("Файл «архив.zip» (Chat/архив.zip), 2,1 МБ: его текст не читается."));
        assert!(asked.contains("человек не дал его модели в облаке"));
        assert!(!asked.contains("Скажи коротко"), "with words, nothing is added");

        let only = question("  ", &files[..1], ru(), &[]);
        assert!(only.starts_with("Файл «смета.csv»"));
        assert!(only.ends_with("Скажи коротко, что в этих файлах, и спроси, что с ними сделать."));
    }

    #[test]
    fn a_long_text_is_cut_and_says_where_the_whole_file_lies() {
        let long = "щ".repeat(TEXT_BUDGET + 500);
        let asked = question("", &[file("книга.txt", "Chat/книга.txt", Content::Text(long))], ru(), &[]);
        assert!(asked.contains("… дальше не показано: весь файл лежит в Chat/книга.txt"));
        assert_eq!(asked.matches('щ').count(), TEXT_BUDGET);
    }

    #[test]
    fn the_card_keeps_names_and_places_and_the_search_reads_the_names() {
        let files = [file("Договор.docx", "Chat/Договор.docx", Content::Text("…".into()))];
        let card = card(&files);
        assert_eq!(card["kind"], "files");
        assert_eq!(card["files"][0]["address"], "files/home/Chat/Договор.docx");
        assert_eq!(card["files"][0]["kind"], "document");
        assert!(card["files"][0].get("text").is_none(), "the text stays out of the chat");
        assert_eq!(names_of(&card), vec!["Договор.docx".to_string()]);
        assert!(names_of(&json!({ "kind": "work", "work": "1" })).is_empty());
        assert_eq!(said_of("", &files), "Договор.docx");
        assert_eq!(said_of(" вот ", &files), "вот");
    }

    #[test]
    fn sizes_and_the_lines_of_now_and_of_a_brief() {
        assert_eq!(size_words(340 * 1024, ru()), "340 КБ");
        assert_eq!(size_words(2 * 1024 * 1024, ru()), "2 МБ");
        assert_eq!(size_words(10, ru()), "1 КБ");
        let chat = |name: &str, place: &str| ChatFile {
            name: name.into(),
            place: place.into(),
            path: PathBuf::from(format!("/home/user/DuoWave/{place}")),
            at: 1,
        };
        let files = [chat("смета.csv", "Projects/Ремонт/смета.csv"), chat("кот.jpg", "Chat/кот.jpg")];
        assert_eq!(
            recent_line(&files, ru()).as_deref(),
            Some("В этом чате приложены: кот.jpg (Chat/кот.jpg), смета.csv (Projects/Ремонт/смета.csv).")
        );
        assert_eq!(recent_line(&[], ru()), None);
        assert_eq!(
            brief_with("сравни цены", &files, ru()),
            "сравни цены\n\nFiles attached in the chat (read them whole):\n- /home/user/DuoWave/Projects/Ремонт/смета.csv\n- \
             /home/user/DuoWave/Chat/кот.jpg"
        );
        assert_eq!(brief_with("сравни", &[], ru()), "сравни");
    }
}
