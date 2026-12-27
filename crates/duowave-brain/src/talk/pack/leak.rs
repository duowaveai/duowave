//! A talk pack's JSON read into the pack's shape: the structs the code reads, their texts kept for the process's life
//! (a taken pack is never freed, `packs::leak`), so the talk reads `&'static str` as it did when the packs were Rust.

use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{Map, Value};

/// A value of a pack, read from what its JSON holds.
pub trait Leak: Sized {
    /// What the JSON holds for it.
    type Owned: DeserializeOwned;
    fn leak(owned: Self::Owned) -> Result<Self, String>;
}

impl Leak for &'static str {
    type Owned = String;
    fn leak(owned: String) -> Result<Self, String> {
        Ok(Box::leak(owned.into_boxed_str()))
    }
}

macro_rules! plain {
    ($($ty:ty),*) => {$(
        impl Leak for $ty {
            type Owned = $ty;
            fn leak(owned: $ty) -> Result<Self, String> {
                Ok(owned)
            }
        }
    )*};
}

plain!(bool, char, usize);

impl<T: Leak> Leak for Option<T> {
    type Owned = Option<T::Owned>;
    fn leak(owned: Self::Owned) -> Result<Self, String> {
        owned.map(T::leak).transpose()
    }
}

impl<T: Leak> Leak for &'static [T] {
    type Owned = Vec<T::Owned>;
    fn leak(owned: Self::Owned) -> Result<Self, String> {
        Ok(Box::leak(all::<T>(owned)?.into_boxed_slice()))
    }
}

/// One line in several ways, one of them said each time. A pack made before 25.12 has a single text there, which is its
/// only way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ways(pub &'static [&'static str]);

#[derive(Deserialize)]
#[serde(untagged)]
pub enum OneOrSeveral {
    One(String),
    Several(Vec<String>),
}

impl Leak for Ways {
    type Owned = OneOrSeveral;
    fn leak(owned: OneOrSeveral) -> Result<Self, String> {
        let ways = match owned {
            OneOrSeveral::One(way) => vec![way],
            OneOrSeveral::Several(ways) => ways,
        };
        match ways.is_empty() {
            true => Err("no way to say it".into()),
            false => Leak::leak(ways).map(Ways),
        }
    }
}

impl<T: Leak, const N: usize> Leak for [T; N] {
    type Owned = Vec<T::Owned>;
    fn leak(owned: Self::Owned) -> Result<Self, String> {
        let got = owned.len();
        all::<T>(owned)?.try_into().map_err(|_| format!("{N} items, not {got}"))
    }
}

impl<A: Leak, B: Leak> Leak for (A, B) {
    type Owned = (A::Owned, B::Owned);
    fn leak((a, b): Self::Owned) -> Result<Self, String> {
        Ok((A::leak(a)?, B::leak(b)?))
    }
}

impl<A: Leak, B: Leak, C: Leak> Leak for (A, B, C) {
    type Owned = (A::Owned, B::Owned, C::Owned);
    fn leak((a, b, c): Self::Owned) -> Result<Self, String> {
        Ok((A::leak(a)?, B::leak(b)?, C::leak(c)?))
    }
}

/// The items of a list, each read; an error names the item's place.
fn all<T: Leak>(owned: Vec<T::Owned>) -> Result<Vec<T>, String> {
    owned.into_iter().enumerate().map(|(at, item)| T::leak(item).map_err(|error| format!("{at}: {error}"))).collect()
}

/// A field of an object, read and taken out of it; an error names the field.
pub fn field<T: Leak>(object: &mut Map<String, Value>, key: &str) -> Result<T, String> {
    let value = object.remove(key);
    let missing = value.is_none();
    let owned = serde_json::from_value::<T::Owned>(value.unwrap_or(Value::Null)).map_err(|error| {
        if missing {
            format!("{key}: missing")
        } else {
            format!("{key}: {error}")
        }
    })?;
    T::leak(owned).map_err(|error| format!("{key}: {error}"))
}

/// The fields a pack had once and the talk reads no more, by the struct they were in: a pack from the server made
/// before they went (the workshop's door, its old template, the handoff's and the resume's rules:
/// docs/plans/agent-first.md, «What goes») still carries them and is still taken; its words for them are dropped.
pub const RETIRED: &[(&str, &[&str])] = &[
    (
        "BuildWords",
        &["started", "busy", "later", "gone", "handed", "same", "no_builder", "workshop_names", "workshop_to"],
    ),
    ("WorkWords", &["door"]),
    // The person is not told which agent does a task (docs/plans/chat-flow.md, decision 1).
    ("SystemWords", &["handed_away"]),
    ("SayWords", &["door_open", "door_closed"]),
    // A work that waits for its turn is said the same way whatever its kind (talk/taken.rs, `work.say.queued_next`).
    ("FolderWords", &["cues", "queued"]),
    // The background's «done» was one template with its pointer inside; it is put together of parts now (R2 of the
    // hand check of 11.12).
    ("BackgroundWords", &["ready", "ready_bare", "queued"]),
    ("RuleWords", &["door_open", "door_close", "door_open_any", "door_close_any", "start", "hand_work", "go_on"]),
    // The screen's words of agreement are every work's now, `work.ack` (docs/plans/continuous-talk-b9.md, step 5).
    // The mouse taken holds a screen work as a «стоп» does, with its words (one pause, ScreenWave's decision 2): its own
    // line went, and packs drafted before still carry it (fix 26 of docs/plans/continuous-talk-b9-fixes.md).
    ("ScreenWords", &["added", "added_more", "mouse_taken"]),
];

/// The fields added after format 1 packs were made (the hand-over's lines, docs/plans/agent-first.md, §3), by their
/// place in the pack: a format 1 pack without them takes the English pack's words.
pub const ADDED: &[(&[&str], &str)] = &[
    (&["work", "system"], "handed"),
    (&["work", "system"], "handed_at"),
    (&["work", "system"], "starts_at"),
    (&["work", "system"], "quick"),
    (&["work", "system"], "handback"),
    (&["work", "system"], "off"),
    (&["work", "system"], "off_ask"),
    (&["work", "system"], "off_kept"),
    (&["work", "ends"], "handback"),
    (&["work", "say"], "can"),
    (&["work", "say"], "enable_q"),
    (&["work", "say"], "switched_on"),
    // A phone's phrase while the admin keeps the screen from phones (docs/plans/phone-ear.md, stage 2).
    (&["screen"], "from_phone"),
    (&["screen"], "by_phone"),
    // «Разговор» asked for in words (docs/plans/continuous-talk-b.md, Б2).
    (&[], "talk"),
    // The acts on works (docs/plans/continuous-talk-b9.md, step 1).
    (&["work", "say"], "resumed"),
    (&["work", "say"], "cancelled"),
    (&["work", "say"], "going_already"),
    (&["screen"], "busy"),
    // Answers by events (docs/plans/continuous-talk-b9.md, step 5).
    (&["work"], "ack"),
    (&["work", "say"], "placed"),
    (&["work", "say"], "taken_out"),
    (&["work", "say"], "step_done"),
    // What this computer lacks for ScreenWave (docs/plans/touch-windows-linux.md, «What the others are told»).
    (&["screen"], "old_macos"),
    (&["screen"], "no_card"),
    (&["screen"], "old_card"),
    (&["screen"], "card_memory_tight"),
    (&["screen"], "card_memory_low"),
    (&["screen"], "old_driver"),
    (&["screen"], "old_linux"),
    // Marks on files and results (docs/plans/file-marks.md).
    (&[], "marks"),
];

/// An object read whole: a key the shape has no field for is refused, as a misspelled one would lose its words; a
/// retired one (`RETIRED`) is let go.
pub fn done(name: &str, object: Map<String, Value>) -> Result<(), String> {
    let retired = RETIRED.iter().find(|(of, _)| *of == name).map_or(&[][..], |(_, keys)| *keys);
    match object.keys().find(|key| !retired.contains(&key.as_str())) {
        Some(key) => Err(format!("{key}: no such field")),
        None => Ok(()),
    }
}

/// The structs of a pack, declared as the code reads them (`&'static str`, lists, nested structs) and read from JSON
/// objects whose keys are their fields: every field is there, no other key is.
macro_rules! words {
    ($(
        $(#[$meta:meta])*
        pub struct $name:ident {
            $( $(#[$field_meta:meta])* pub $field:ident: $ty:ty, )*
        }
    )*) => {$(
        $(#[$meta])*
        pub struct $name {
            $( $(#[$field_meta])* pub $field: $ty, )*
        }

        impl $crate::talk::pack::leak::Leak for $name {
            type Owned = serde_json::Map<String, serde_json::Value>;
            fn leak(mut owned: Self::Owned) -> Result<Self, String> {
                let read = $name { $( $field: $crate::talk::pack::leak::field(&mut owned, stringify!($field))?, )* };
                $crate::talk::pack::leak::done(stringify!($name), owned)?;
                Ok(read)
            }
        }

        impl $crate::talk::pack::leak::Leak for &'static $name {
            type Owned = serde_json::Map<String, serde_json::Value>;
            fn leak(owned: Self::Owned) -> Result<Self, String> {
                let read = <$name as $crate::talk::pack::leak::Leak>::leak(owned)?;
                Ok(Box::leak(Box::new(read)))
            }
        }
    )*};
}

pub(crate) use words;
