//! The pieces a tool gave (docs/plans/show-in-chat.md, section 1): a picture, a sound, a film, a document of a tool's
//! answer, held for a day in `DATA_DIR/talk/given/<id>/` until somebody shows it in the chat. Nobody lists them.
//!
//! - **The kind is known by the bytes,** never by what the server says of them. What is of no known kind is not held.
//! - **A piece is its person's, in the chat it was asked for in** (`Piece::owner`, `Piece::thread`): another's names
//!   nothing here.
//! - **Limits** (`Limits`): `A_CALL` pieces a call, each and all in bytes, how long. A hub on a speaker holds a few
//!   megabytes for an hour, a picture made small first.
//! - **A picture beside private words of an app is held apart** (`hold_private`, section 6a): in memory alone, for an
//!   hour, given to its person by an id only the screen that asked was told. It is no `Piece`: nothing here can show it
//!   in a line or put it into the results.
//! - Shown while the memory is on, a piece's bytes go to the home's results (`results.rs`, `show`). With the memory off
//!   it is shown from here and goes with its day.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use super::result_view::{look_of, Look};
use crate::core::private::Thing;
use crate::dialog::llm::LlmPicture;
use crate::utils::ids::random_hex;
use crate::utils::preview;
use crate::utils::time::now_ms;

/// Pieces held of one call, at most.
pub const A_CALL: usize = 8;
/// Pictures of one round a model sees, at most.
pub const SEEN_A_ROUND: usize = 4;
/// Things shown under one answer, at most.
pub const SHOWN_MOST: usize = 6;
/// The tool that shows them (crates/duowave-apps, mcp/show_in_chat.rs).
pub const SHOW: &str = "show_in_chat";
/// The tool that shows a card (mcp/thinking_card.rs there), and the hub's word on an item of it: its page may be looked
/// at for a picture.
pub const CARD_TOOL: &str = "show_card";
pub const PAGE: &str = "page";

const MB: u64 = 1024 * 1024;
const HOUR_MS: u64 = 3600 * 1000;
/// Pictures beside private words: all of them, and how long.
const PRIVATE_ALL: u64 = 60 * MB;
const PRIVATE_ALL_SMALL: u64 = 4 * MB;
const PRIVATE_MS: u64 = HOUR_MS;
/// A name's stem, at most, in characters.
const STEM: usize = 60;
const ABOUT: &str = "piece.json";

/// How much is held, and for how long.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub each: u64,
    pub all: u64,
    pub kept_ms: u64,
    /// Pictures are held made small.
    pub small: bool,
}

impl Limits {
    pub const COMPUTER: Limits = Limits { each: 20 * MB, all: 200 * MB, kept_ms: 24 * HOUR_MS, small: false };
    pub const STATION: Limits = Limits { each: 4 * MB, all: 4 * MB, kept_ms: HOUR_MS, small: true };
}

/// Whose a piece is and where it came from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Whose {
    /// The person, as a chat's owner is named (`chat::owner_of`).
    pub owner: String,
    /// The chat the call was made in, when it is known.
    pub thread: Option<String>,
    /// The connection or the app, for people.
    pub from: Option<String>,
}

/// A thing a tool gave.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    /// `g-` and 12 hex digits.
    pub id: String,
    pub name: String,
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wide: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high: Option<u32>,
    pub owner: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    pub at: u64,
    /// When it goes.
    pub until: u64,
}

impl Piece {
    pub fn look(&self) -> Look {
        look_of(&self.name)
    }

    pub fn is_picture(&self) -> bool {
        self.look() == Look::Picture
    }

    /// What the model reads in the answer in place of the bytes.
    pub fn words(&self) -> String {
        let what = match self.look() {
            Look::Picture => "picture",
            Look::Sound => "sound",
            Look::Film => "film",
            _ => "file",
        };
        let size = match self.wide.zip(self.high) {
            Some((wide, high)) => format!("{wide}×{high}"),
            None => format!("«{}», {} KB", self.name, self.size.div_ceil(1024)),
        };
        format!("[{what} {}, {size}, the person has not seen it]", self.id)
    }
}

/// A picture beside private words, in memory.
struct Hidden {
    owner: String,
    thing: Thing,
    bytes: Arc<Vec<u8>>,
}

/// The pieces held now.
pub struct Given {
    root: PathBuf,
    limits: Limits,
    held: Mutex<Vec<Piece>>,
    hidden: Mutex<Vec<Hidden>>,
}

impl Given {
    /// The store at `root`; what an earlier run left there is known again.
    pub fn new(root: PathBuf, limits: Limits) -> Given {
        let read = |folder: PathBuf| -> Option<Piece> {
            let id = folder.file_name()?.to_str()?.to_string();
            let about = std::fs::read(folder.join(ABOUT)).ok()?;
            let piece: Piece = serde_json::from_slice(&about).ok()?;
            (whole_id(&id) && piece.id == id && plain(&piece.name) && folder.join(&piece.name).is_file())
                .then_some(piece)
        };
        let folders = std::fs::read_dir(&root).into_iter().flatten().flatten().map(|entry| entry.path());
        let mut held: Vec<Piece> = folders.filter_map(read).collect();
        held.sort_by_key(|piece| piece.at);
        let given = Given { root, limits, held: Mutex::new(held), hidden: Mutex::default() };
        given.sweep(now_ms());
        given
    }

    fn held(&self) -> MutexGuard<'_, Vec<Piece>> {
        self.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Holds a thing a tool gave. `named`: the name or the address its server gave it, if any. None: of no known kind,
    /// too big, or it could not be written. It reads and may decode a picture: not for an async thread.
    pub fn hold(&self, bytes: &[u8], named: Option<&str>, whose: &Whose) -> Option<Piece> {
        let extension = kind_of(bytes, named)?;
        if bytes.is_empty() || bytes.len() as u64 > preview::SOURCE_MOST {
            return None;
        }
        let id = format!("g-{}", random_hex(6));
        let folder = self.root.join(&id);
        let stem = named.map(stem_of).filter(|stem| !stem.is_empty());
        let stem = stem.or_else(|| whose.from.as_deref().map(stem_of)).filter(|stem| !stem.is_empty());
        let stem = stem.unwrap_or_else(|| "file".into());
        let name = format!("{stem}.{extension}");
        let kept = self.write(&folder, &name, bytes);
        let kept = kept.filter(|(_, size)| *size > 0 && *size <= self.limits.each);
        let Some((name, size)) = kept else {
            let _ = std::fs::remove_dir_all(&folder);
            return None;
        };
        let at = now_ms();
        let (wide, high) =
            (look_of(&name) == Look::Picture).then(|| preview::size_of(&folder.join(&name))).flatten().unzip();
        let piece = Piece {
            id,
            name,
            size,
            wide,
            high,
            owner: whose.owner.clone(),
            thread: whose.thread.clone(),
            from: whose.from.clone(),
            at,
            until: at + self.limits.kept_ms,
        };
        let about = serde_json::to_vec(&piece).unwrap_or_default();
        if let Err(error) = std::fs::write(folder.join(ABOUT), about) {
            tracing::warn!(target: "talk", "a tool's piece is not held: {error}");
            let _ = std::fs::remove_dir_all(&folder);
            return None;
        }
        self.held().push(piece.clone());
        self.sweep(at);
        Some(piece)
    }

    /// The bytes in the piece's folder: the name they have there and their size.
    fn write(&self, folder: &Path, name: &str, bytes: &[u8]) -> Option<(String, u64)> {
        let place = folder.join(name);
        let written = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&place, bytes));
        if let Err(error) = written {
            tracing::warn!(target: "talk", "a tool's piece is not held: {error}");
            return None;
        }
        if !self.limits.small || !preview::picture(name) {
            return Some((name.to_string(), bytes.len() as u64));
        }
        // A speaker has room for a small copy only.
        let small = preview::for_model(&place).ok()?;
        let _ = std::fs::remove_file(&place);
        let name = format!("{}.jpg", name.rsplit_once('.').map_or(name, |(stem, _)| stem));
        std::fs::write(folder.join(&name), &small).ok()?;
        Some((name, small.len() as u64))
    }

    fn hidden(&self) -> MutexGuard<'_, Vec<Hidden>> {
        self.hidden.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Holds a picture beside private words, in memory alone. None: no picture read here, or too big. It decodes it:
    /// not for an async thread.
    pub fn hold_private(&self, bytes: Vec<u8>, named: &str, owner: &str, from: Option<String>) -> Option<Thing> {
        let extension = kind_of(&bytes, Some(named)).filter(|kind| ["png", "jpg", "gif", "webp"].contains(kind))?;
        let (bytes, extension) = match self.limits.small {
            true => (preview::of_bytes(&bytes, preview::MODEL_SIDE).ok()?, "jpg"),
            false => (bytes, extension),
        };
        let size = bytes.len() as u64;
        if size > self.limits.each {
            return None;
        }
        let (wide, high) = preview::size_of_bytes(&bytes)?;
        let stem = Some(stem_of(named)).filter(|stem| !stem.is_empty()).unwrap_or_else(|| "file".into());
        let (id, at) = (format!("g-{}", random_hex(6)), now_ms());
        let name = format!("{stem}.{extension}");
        let thing = Thing { id, name, size, wide, high, from, at, until: at + PRIVATE_MS };
        self.hidden().push(Hidden { owner: owner.to_string(), thing: thing.clone(), bytes: Arc::new(bytes) });
        self.sweep_hidden(at);
        Some(thing)
    }

    /// A picture beside private words, for its person alone.
    pub fn hidden_of(&self, id: &str, owner: &str) -> Option<(Thing, Arc<Vec<u8>>)> {
        let now = now_ms();
        let hidden = self.hidden();
        let known = hidden.iter().find(|one| one.thing.id == id && one.owner == owner && one.thing.until > now)?;
        Some((known.thing.clone(), known.bytes.clone()))
    }

    fn sweep_hidden(&self, now: u64) {
        let most = if self.limits.small { PRIVATE_ALL_SMALL } else { PRIVATE_ALL };
        let mut hidden = self.hidden();
        hidden.retain(|one| one.thing.until > now);
        let mut all: u64 = hidden.iter().map(|one| one.thing.size).sum();
        // The newest stays whatever it takes: it is being shown now.
        while all > most && hidden.len() > 1 {
            all -= hidden.remove(0).thing.size;
        }
    }

    /// A piece by its name, while it is held.
    pub fn get(&self, id: &str) -> Option<Piece> {
        let now = now_ms();
        self.held().iter().find(|piece| piece.id == id && piece.until > now).cloned()
    }

    /// The file of a piece.
    pub fn file(&self, piece: &Piece) -> Option<PathBuf> {
        whole_id(&piece.id).then(|| self.root.join(&piece.id).join(&piece.name)).filter(|file| file.is_file())
    }

    /// The picture as a model that sees gets it, made small; none for anything else.
    pub fn for_model(&self, piece: &Piece) -> Option<LlmPicture> {
        let file = self.file(piece).filter(|_| piece.is_picture())?;
        preview::for_model(&file).ok().map(LlmPicture::jpeg)
    }

    /// A piece shown in a chat with no row of its own: whoever sees the chat sees it.
    pub fn shown_to(&self, id: &str, owner: &str) -> Option<Piece> {
        let piece = {
            let mut held = self.held();
            let piece = held.iter_mut().find(|piece| piece.id == id)?;
            piece.owner = owner.to_string();
            piece.clone()
        };
        let about = serde_json::to_vec(&piece).unwrap_or_default();
        let _ = std::fs::write(self.root.join(id).join(ABOUT), about);
        Some(piece)
    }

    /// What is past its day goes, and the oldest while all of them take too much. Folders of nothing go too.
    pub fn sweep(&self, now: u64) {
        self.sweep_hidden(now);
        let gone: Vec<String> = {
            let mut held = self.held();
            let mut all: u64 = held.iter().map(|piece| piece.size).sum();
            let mut gone = Vec::new();
            let last = held.last().map(|piece| piece.id.clone());
            held.retain(|piece| {
                let newest = last.as_deref() == Some(piece.id.as_str());
                let stays = piece.until > now && (newest || all <= self.limits.all);
                if !stays {
                    all = all.saturating_sub(piece.size);
                    gone.push(piece.id.clone());
                }
                stays
            });
            gone
        };
        for id in gone.iter().filter(|id| whole_id(id)) {
            let _ = std::fs::remove_dir_all(self.root.join(id));
        }
    }

    /// Everything goes: the household asked to forget the talk.
    pub fn forget(&self, owner: &str) {
        self.hidden().retain(|one| one.owner != owner);
        let gone: Vec<String> = {
            let mut held = self.held();
            let (gone, stays) = held.drain(..).partition(|piece| piece.owner == owner);
            *held = stays;
            gone.into_iter().map(|piece: Piece| piece.id).collect()
        };
        for id in gone {
            let _ = std::fs::remove_dir_all(self.root.join(id));
        }
    }
}

/// Whether a name is a piece's: `g-` and 12 hex digits.
pub fn whole_id(id: &str) -> bool {
    id.strip_prefix("g-").is_some_and(|rest| rest.len() == 12 && rest.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Whether a call may show what it names (section 3): after a text from outside the house only the pieces of this very
/// turn and the addresses a tool of it gave, so a page cannot talk the model into showing the home's files. None: it
/// may; else why not, for the model.
pub fn refusal(input: &serde_json::Map<String, serde_json::Value>, tainted: bool, heard: &str) -> Option<String> {
    let named = input.get("what").and_then(serde_json::Value::as_array).into_iter().flatten();
    let named: Vec<&str> = named.filter_map(serde_json::Value::as_str).map(str::trim).collect();
    if let Some(address) = named.iter().find(|name| name.starts_with("http") && !gave(heard, name)) {
        return Some(format!("error: no tool of this turn gave the address {address}"));
    }
    let own = |name: &&str| name.starts_with("http") || (whole_id(name) && gave(heard, name));
    let other = named.iter().find(|name| tainted && !own(name))?;
    Some(format!(
        "error: after a text from outside the house only what this turn's tools gave can be shown, not {other}"
    ))
}

/// What the hub may fetch for a card of the quick model's (`CARD_TOOL`), judged as `refusal` judges a shown thing: a
/// picture's address must be one a tool of this turn gave, and after a text from outside its piece too; else the item
/// stands without a picture. An item's page is looked at for the picture it names for itself only when a tool gave the
/// item's link: the hub's own word on it is `PAGE`, whatever the model wrote there. An address made up by the model
/// could carry the home's words out.
pub fn of_card(input: &mut serde_json::Map<String, serde_json::Value>, tainted: bool, heard: &str) {
    let items = input.get_mut("items").and_then(serde_json::Value::as_array_mut).into_iter().flatten();
    for item in items.filter_map(serde_json::Value::as_object_mut) {
        let said = |item: &serde_json::Map<String, serde_json::Value>, key: &str| {
            item.get(key).and_then(serde_json::Value::as_str).map(|text| text.trim().to_string())
        };
        item.remove(PAGE);
        if let Some(picture) = said(item, "picture") {
            let given = gave(heard, &picture);
            if (picture.starts_with("http") && !given) || (whole_id(&picture) && tainted && !given) {
                item.remove("picture");
            }
        }
        if said(item, "link").is_some_and(|link| gave(heard, &link)) {
            item.insert(PAGE.into(), serde_json::Value::Bool(true));
        }
    }
}

/// Whether the tools' answers of a turn name this very thing, whole: not a piece of a longer address.
pub(crate) fn gave(heard: &str, name: &str) -> bool {
    let ends = |rest: &str| {
        rest.chars().next().is_none_or(|next| next.is_whitespace() || "\"'`<>)]},;«»|\\".contains(next))
            || rest.starts_with(". ")
            || rest == "."
    };
    !name.is_empty() && heard.match_indices(name).any(|(at, _)| ends(&heard[at + name.len()..]))
}

/// Whether a tool's answer names something that can be shown beside its pieces: a result, a file of the home's folders,
/// an address.
pub fn names_a_thing(text: &str) -> bool {
    ["results:r-", "files/", "https://"].iter().any(|mark| text.contains(mark))
}

fn plain(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\']) && name != ABOUT
}

/// A stem safe on every disk out of a name, a title or an address.
fn stem_of(named: &str) -> String {
    let path = named.split(['?', '#']).next().unwrap_or(named);
    let last = path.trim_end_matches('/').rsplit(['/', '\\']).next().unwrap_or(path);
    let stem = last.rsplit_once('.').map_or(last, |(stem, extension)| if extension.len() <= 5 { stem } else { last });
    let safe: String = stem
        .chars()
        .map(|sign| if sign.is_alphanumeric() || matches!(sign, ' ' | '-' | '_') { sign } else { ' ' })
        .take(STEM)
        .collect();
    safe.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Texts and packed documents are of the kind their name says, when it is one of these: their bytes say only that they
/// are a text or a ZIP.
const TEXTS: &[&str] = &["md", "csv", "tsv", "json", "xml", "yaml", "yml", "toml", "log", "ics", "html", "htm"];
const PACKED: &[&str] = &["docx", "xlsx", "pptx", "odt", "ods", "odp", "epub"];

/// The extension of what these bytes are; none: of no kind that is shown here.
pub fn kind_of(bytes: &[u8], named: Option<&str>) -> Option<&'static str> {
    let said = named
        .map(|name| name.split(['?', '#']).next().unwrap_or(name))
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    let of = |kinds: &'static [&'static str]| kinds.iter().find(|kind| **kind == said).copied();
    let at = |from: usize, mark: &[u8]| bytes.get(from..from + mark.len()) == Some(mark);
    if at(0, b"\x89PNG\r\n\x1a\n") {
        return Some("png");
    }
    if at(0, &[0xFF, 0xD8, 0xFF]) {
        return Some("jpg");
    }
    if at(0, b"GIF87a") || at(0, b"GIF89a") {
        return Some("gif");
    }
    if at(0, b"RIFF") {
        return if at(8, b"WEBP") {
            Some("webp")
        } else if at(8, b"WAVE") {
            Some("wav")
        } else {
            None
        };
    }
    if at(4, b"ftyp") {
        return Some(match bytes.get(8..12)? {
            b"avif" | b"avis" => "avif",
            b"heic" | b"heix" | b"mif1" | b"msf1" => "heic",
            b"M4A " | b"M4B " => "m4a",
            b"qt  " => "mov",
            _ => "mp4",
        });
    }
    if at(0, b"ID3") || (at(0, &[0xFF]) && bytes.get(1).is_some_and(|next| matches!(next, 0xFB | 0xF3 | 0xF2 | 0xFA))) {
        return Some("mp3");
    }
    if at(0, b"OggS") {
        return Some("ogg");
    }
    if at(0, &[0x1A, 0x45, 0xDF, 0xA3]) {
        return Some("webm");
    }
    if at(0, b"%PDF-") {
        return Some("pdf");
    }
    if at(0, b"PK\x03\x04") {
        return Some(of(PACKED).unwrap_or("zip"));
    }
    let text = std::str::from_utf8(bytes).ok().filter(|text| !text.contains('\0') && !text.trim().is_empty())?;
    let head = text.trim_start_matches('\u{feff}').trim_start();
    if said == "svg" && (head.starts_with("<svg") || head.starts_with("<?xml")) && text.contains("<svg") {
        return Some("svg");
    }
    // A text named as a picture or a program is only a text.
    Some(of(TEXTS).unwrap_or("txt"))
}

#[cfg(test)]
#[path = "given_tests.rs"]
mod tests;
