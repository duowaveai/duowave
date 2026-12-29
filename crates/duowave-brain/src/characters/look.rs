//! A character's look (docs/plans/character-look.md; the phones' contract is docs/plans/phone-character/README.md): its
//! pictures and animations by mood, from its package's `contributes.characters[].look`, and the one answer every screen
//! draws them by.
//!
//! `GET /api/v1/character/look` gives whoever answers: all ten moods, each with its own pictures or the nearest mood's
//! the set has, so a client keeps no table of replacements. A file's address is the hash of what is in it: a client
//! keeps it for good, and a package's new version brings only the files that changed.
//!
//! A picture that does not check out is left out with a line in the log, and the character is offered all the same: a
//! look is never a reason to have no character.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::contributes::{asset, hex_color, text, Character};
use super::picture::{self, Kind, Picture};

/// The moods every screen knows (mascot/src/engine/moods.ts has the same list), each with the one that stands for it
/// when the set lacks it. `idle` is the last of every chain.
pub const MOODS: &[(&str, &str)] = &[
    ("idle", "idle"),
    ("tender", "success"),
    ("wink", "success"),
    ("sleep", "idle"),
    ("listen", "idle"),
    ("think", "idle"),
    ("speak", "idle"),
    ("success", "idle"),
    ("surprise", "idle"),
    ("sad", "idle"),
];
const IDLE: &str = "idle";
/// Whose pictures a mood has when the character has no moods at all.
const PORTRAIT: &str = "portrait";

const KB: u64 = 1024;
const MAX_MARK: u64 = 16 * KB;
const MAX_STILL: u64 = 40 * KB;
const MAX_LOOP: u64 = 300 * KB;
const MAX_BIG: u64 = 600 * KB;
const MAX_ENTER: u64 = 100 * KB;
/// The loop for a watch that reads no WebP.
const MAX_WATCH: u64 = 300 * KB;
/// The longer side of a still picture made for a watch.
const WATCH_SIDE: u32 = 192;
/// Where the pictures are.
pub const FILES: &str = "/api/v1/character/look/file/";

/// A circle on the moods' canvas, in its parts: the middle and the width.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Circle {
    pub x: f64,
    pub y: f64,
    pub size: f64,
}

/// A point on the moods' canvas, in its parts.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// A mood's pictures, paths in the package's assets/.
#[derive(Debug, Clone, PartialEq)]
pub struct Mood {
    pub still: String,
    pub moving: Option<String>,
    /// The same loop for a big place. A hub on a speaker leaves these files out as it installs (src/plugins/install.rs).
    pub big: Option<String>,
    pub enter: Option<String>,
    pub watch: Option<String>,
    pub color: Option<String>,
}

/// A character's set as its package gives it, checked.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Look {
    pub mark: Option<String>,
    pub glyph: Option<String>,
    pub face: Option<Circle>,
    pub stand: Option<Point>,
    /// By mood; empty, or with `idle` among them.
    pub moods: BTreeMap<&'static str, Mood>,
}

/// The set of a package's character: what checks out of it. What does not goes to `problems`.
pub fn read(assets: &Path, value: Option<&Value>, problems: &mut Vec<String>) -> Look {
    let Some(value) = value else { return Look::default() };
    let Some(fields) = value.as_object() else {
        problems.push("look: an object".into());
        return Look::default();
    };
    let mut file = |at: &Value, key: &str, what: String, kinds: &[&str], max: u64| {
        let given = at.get(key).filter(|given| !given.is_null())?;
        asset(assets, Some(given), &what, kinds, max).map_err(|problem| problems.push(problem)).ok()
    };
    let mark = file(value, "mark", "look.mark".into(), &["webp", "png"], MAX_MARK);
    let glyph = file(value, "glyph", "look.glyph".into(), &["png"], MAX_MARK);
    let mut moods = BTreeMap::new();
    for (id, _) in MOODS {
        let Some(given) = fields.get("moods").and_then(|moods| moods.get(id)) else { continue };
        let at = |key: &str| format!("look.moods.{id}.{key}");
        // Without its still picture a mood has nothing for a widget and for a person who asked for no motion.
        let Some(still) = file(given, "still", at("still"), &["webp", "png"], MAX_STILL) else { continue };
        let there = |path: &Value| path.as_str().is_some_and(|path| assets.join(path).is_file());
        let mood = Mood {
            still,
            moving: file(given, "loop", at("loop"), &["webp"], MAX_LOOP),
            // Not there on a speaker, by our own hand: no problem to tell of.
            big: given
                .get("big")
                .filter(|big| there(big))
                .and_then(|_| file(given, "big", at("big"), &["webp"], MAX_BIG)),
            enter: file(given, "enter", at("enter"), &["webp"], MAX_ENTER),
            watch: file(given, "watch", at("watch"), &["png", "heic", "heics"], MAX_WATCH),
            color: text(given, "color").filter(|color| hex_color(color)),
        };
        moods.insert(*id, mood);
    }
    if !moods.is_empty() && !moods.contains_key(IDLE) {
        problems.push("look.moods: no idle, the last of every replacement".into());
        moods.clear();
    }
    let part = |at: Option<&Value>, key: &str| {
        at.and_then(|at| at.get(key)).and_then(Value::as_f64).filter(|part| (0.0..=1.0).contains(part))
    };
    let (face, stand) = (fields.get("face"), fields.get("stand"));
    let circle = |face| Some(Circle { x: part(face, "x")?, y: part(face, "y")?, size: part(face, "size")? });
    let point = |stand| Some(Point { x: part(stand, "x")?, y: part(stand, "y")? });
    Look { mark, glyph, face: circle(face).filter(|face| face.size > 0.0), stand: point(stand), moods }
}

/// A picture of a look as a client gets it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileView {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub h: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frames: Option<u32>,
    /// One whole round.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ms: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MoodView {
    /// Whose pictures these are.
    pub from: &'static str,
    pub color: Option<String>,
    pub still: Option<FileView>,
    #[serde(rename = "loop")]
    pub moving: Option<FileView>,
    pub big: Option<FileView>,
    pub enter: Option<FileView>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Whose {
    /// None: the home speaks by the owner's own text.
    pub id: Option<String>,
    pub title: String,
    pub builtin: bool,
}

/// How a client draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Draw {
    /// By its own code of the built-in character.
    Deevi,
    /// By the files.
    Files,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LookView {
    /// Of this whole answer.
    pub rev: String,
    pub character: Whose,
    pub draw: Draw,
    pub color: Option<String>,
    pub mark: Option<FileView>,
    pub portrait: Option<FileView>,
    pub glyph: Option<FileView>,
    pub face: Option<Circle>,
    pub stand: Option<Point>,
    /// All ten, always.
    pub moods: BTreeMap<&'static str, MoodView>,
}

/// The first letters of the hash of these bytes.
fn hash_of(bytes: &[u8], letters: usize) -> String {
    Sha256::digest(bytes).iter().take(letters / 2).map(|byte| format!("{byte:02x}")).collect()
}

impl LookView {
    fn with_rev(mut self) -> LookView {
        let whole = serde_json::to_vec(&self).unwrap_or_default();
        self.rev = hash_of(&whole, 16);
        self
    }
}

/// The set a client asks for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Set {
    #[default]
    Main,
    /// For a watch: still pictures as PNG, its own loop.
    Small,
}

/// The built-in character: every client has his code.
pub fn built_in(id: Option<String>, title: String) -> LookView {
    let nothing = |from| MoodView { from, color: None, still: None, moving: None, big: None, enter: None };
    LookView {
        rev: String::new(),
        character: Whose { id, title, builtin: true },
        draw: Draw::Deevi,
        color: None,
        mark: None,
        portrait: None,
        glyph: None,
        face: None,
        stand: None,
        moods: MOODS.iter().map(|(id, _)| (*id, nothing(*id))).collect(),
    }
    .with_rev()
}

/// A file as it was when its hash was taken.
#[derive(Debug, Clone)]
struct Known {
    at: (u64, Option<SystemTime>),
    /// None: no picture of ours.
    file: Option<(String, Picture)>,
}

/// The pictures of the looks by the hash of what is in them. A file is read once, and again when it was written anew.
#[derive(Default)]
pub struct Files {
    by_path: Mutex<HashMap<PathBuf, Known>>,
}

impl Files {
    fn known(&self) -> MutexGuard<'_, HashMap<PathBuf, Known>> {
        self.by_path.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The file's hash, its size and what its picture is.
    fn of(&self, path: &Path) -> Option<(String, u64, Picture)> {
        let meta = std::fs::symlink_metadata(path).ok().filter(|meta| meta.is_file())?;
        let at = (meta.len(), meta.modified().ok());
        if let Some(known) = self.known().get(path).filter(|known| known.at == at) {
            return known.file.clone().map(|(hash, picture)| (hash, at.0, picture));
        }
        let bytes = std::fs::read(path).ok()?;
        let file = picture::read(&bytes).map(|picture| (hash_of(&bytes, 32), picture));
        if file.is_none() {
            tracing::warn!(target: "characters", "{}: no picture we know, left out", path.display());
        }
        self.known().insert(path.to_path_buf(), Known { at, file: file.clone() });
        file.map(|(hash, picture)| (hash, at.0, picture))
    }

    fn view(&self, assets: &Path, path: Option<&String>) -> Option<FileView> {
        let (hash, bytes, picture) = self.of(&assets.join(path?))?;
        Some(FileView {
            url: format!("{FILES}{hash}.{}", picture.kind.ending()),
            w: picture.size.map(|size| size.0),
            h: picture.size.map(|size| size.1),
            bytes: Some(bytes),
            frames: picture.round.map(|round| round.0),
            ms: picture.round.map(|round| round.1),
        })
    }

    /// The picture as a watch takes it: a PNG made when it is asked for.
    fn small(&self, assets: &Path, path: Option<&String>) -> Option<FileView> {
        let (hash, _, picture) = self.of(&assets.join(path?))?;
        let (wide, high) = picture.size?;
        let (w, h) = fitted(wide, high, WATCH_SIDE);
        Some(FileView {
            url: format!("{FILES}{hash}-{WATCH_SIDE}.png"),
            w: Some(w),
            h: Some(h),
            bytes: None,
            frames: None,
            ms: None,
        })
    }

    /// The look of a package's character, `title` as it is shown to whoever asks.
    pub fn look(&self, character: &Character, title: String, set: Set) -> LookView {
        let (assets, look) = (character.assets.as_path(), &character.look);
        let still = |path: Option<&String>| match set {
            Set::Main => self.view(assets, path),
            Set::Small => self.small(assets, path),
        };
        let main = |path: Option<&String>| self.view(assets, path).filter(|_| set == Set::Main);
        let mood_of = |wanted: &'static str| {
            let mut from = wanted;
            while !look.moods.contains_key(from) && from != IDLE {
                from = MOODS.iter().find(|(id, _)| *id == from).map_or(IDLE, |(_, next)| next);
            }
            let Some(mood) = look.moods.get(from) else {
                let still = still(character.avatar.as_ref());
                return MoodView { from: PORTRAIT, color: None, still, moving: None, big: None, enter: None };
            };
            let moving = match set {
                Set::Main => mood.moving.as_ref(),
                Set::Small => mood.watch.as_ref(),
            };
            MoodView {
                from,
                color: mood.color.clone(),
                still: still(Some(&mood.still)),
                moving: self.view(assets, moving),
                big: main(mood.big.as_ref()),
                enter: main(mood.enter.as_ref()),
            }
        };
        let moods: BTreeMap<&'static str, MoodView> = MOODS.iter().map(|(id, _)| (*id, mood_of(id))).collect();
        let drawn = !look.moods.is_empty();
        LookView {
            rev: String::new(),
            character: Whose { id: Some(character.id.clone()), title, builtin: false },
            draw: Draw::Files,
            color: character.color.clone(),
            mark: still(look.mark.as_ref()),
            portrait: still(character.avatar.as_ref()),
            glyph: self.view(assets, look.glyph.as_ref()),
            face: look.face.filter(|_| drawn),
            stand: look.stand.filter(|_| drawn),
            moods,
        }
        .with_rev()
    }

    /// The file one of these characters has under this name of an address, and the side to make it small to.
    pub fn named(&self, characters: &[Character], name: &str) -> Option<Found> {
        let (stem, ending) = name.rsplit_once('.')?;
        let (hash, side) = match stem.rsplit_once('-') {
            Some((hash, side)) => (hash, Some(side.parse::<u32>().ok().filter(|side| *side == WATCH_SIDE)?)),
            None => (stem, None),
        };
        for character in characters {
            for path in files_of(character) {
                let path = character.assets.join(path);
                let Some((known, _, picture)) = self.of(&path) else { continue };
                let ending_fits = if side.is_some() { ending == "png" } else { ending == picture.kind.ending() };
                if known == hash && ending_fits {
                    return Some(Found { path, kind: picture.kind, side });
                }
            }
        }
        None
    }
}

/// A file of a look by its address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    path: PathBuf,
    kind: Kind,
    side: Option<u32>,
}

impl Found {
    /// Its bytes and their type; made small when it was asked so.
    pub fn bytes(&self) -> Result<(Vec<u8>, &'static str), String> {
        match self.side {
            Some(side) => crate::utils::preview::png(&self.path, side).map(|bytes| (bytes, Kind::Png.mime())),
            None => {
                let bytes = std::fs::read(&self.path).map_err(|error| error.to_string())?;
                Ok((bytes, self.kind.mime()))
            }
        }
    }
}

/// Every file a character's look names, its portrait among them.
fn files_of(character: &Character) -> impl Iterator<Item = &String> {
    let look = &character.look;
    let moods = look.moods.values().flat_map(|mood| {
        std::iter::once(&mood.still).chain([&mood.moving, &mood.big, &mood.enter, &mood.watch].into_iter().flatten())
    });
    character.avatar.iter().chain(&look.mark).chain(&look.glyph).chain(moods)
}

/// The sides of a picture made to fit `side`; a smaller one stays.
fn fitted(wide: u32, high: u32, side: u32) -> (u32, u32) {
    let longer = wide.max(high);
    if longer <= side {
        return (wide, high);
    }
    let fit = |one: u32| ((f64::from(one) * f64::from(side) / f64::from(longer)).round() as u32).max(1);
    (fit(wide), fit(high))
}
