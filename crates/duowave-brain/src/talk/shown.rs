//! What an answer shows in the chat (docs/plans/show-in-chat.md, sections 4–6): the things a model named by
//! `show_in_chat`, or the hub showed itself, noted while the request runs and written on the line of its answer.
//!
//! - **On the line** (`talk_messages.meta`): `results: [{id, version?}]`, a result of the home's (`r-…`) or, while the
//!   words are not kept, a piece as it is held (`g-…`); `unshown: {id, look}`, what was given and perhaps promised but
//!   not shown: the chat has a button for it.
//! - **Kept** by the home's results as any other thing, under «Из чата», within the place the owner gave them.

use serde_json::{json, Value};

use super::chat::{owner_of, Chat};
use super::given::{self, Given, Piece};
use super::path::Path;
use super::result_view::{self, Look, ResultView, Views};
use super::results::{Results, Showing};
use super::threads::{self, Message, Thread, HOUSEHOLD};
use super::{Origin, COMPUTER};
use crate::core::identity::Principal;
use crate::utils::time::now_ms;

/// The fields of a line's meta.
pub const RESULTS: &str = "results";
pub const UNSHOWN: &str = "unshown";
/// The program turned off that the answer told of, by its id (talk/turned_off.rs): the line has a button to its settings
/// while it is off.
pub const OFF: &str = "off";

/// Notes kept while their requests run, at most.
const NOTED: usize = 64;

/// A thing to show, checked: the person who asked may see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Thing {
    /// What a tool gave, held.
    Piece { id: String, title: Option<String> },
    /// A result of the home's.
    Result { id: String },
    /// A file of the home's folders, by its address.
    File { address: String, title: Option<String> },
}

impl Thing {
    /// The same thing, however it is titled.
    fn same(&self, other: &Thing) -> bool {
        match (self, other) {
            (Thing::Piece { id, .. }, Thing::Piece { id: other, .. }) => id == other,
            (Thing::Result { id }, Thing::Result { id: other }) => id == other,
            (Thing::File { address, .. }, Thing::File { address: other, .. }) => address == other,
            _ => false,
        }
    }
}

/// Whose note it is: the request by its id, or by where, by whom and when its call was made.
enum Of {
    Request(String),
    Call { device: String, thread: Option<String>, who: Option<String>, at: u64 },
}

impl Of {
    fn called(origin: &Origin) -> Of {
        let (device, thread, who) = (origin.device.clone(), origin.thread.clone(), origin.who.clone());
        Of::Call { device, thread, who, at: now_ms() }
    }
}

pub(super) struct Noted {
    of: Of,
    /// What is shown, or — `unshown` — what only gets its button.
    things: Vec<Thing>,
    unshown: Option<(String, Look)>,
    off: Option<String>,
}

/// What a request's line is to show.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Shows {
    pub things: Vec<Thing>,
    pub unshown: Option<(String, Look)>,
    /// The program turned off that it told of.
    pub off: Option<String>,
}

impl Chat {
    /// The store of what tools gave (the composition gives it once).
    pub fn set_given(&self, given: std::sync::Arc<Given>) {
        let _ = self.given.set(given);
    }

    pub fn given(&self) -> Option<&std::sync::Arc<Given>> {
        self.given.get()
    }

    /// What this person may show by a name: a piece they were given, or a result they see.
    pub fn thing_of(&self, principal: &Principal, name: &str, title: Option<&str>) -> Option<Thing> {
        let who = owner_of(principal);
        let title = title.map(str::to_string);
        if given::whole_id(name) {
            let piece = self.given()?.get(name).filter(|piece| piece.owner == who || piece.owner == HOUSEHOLD)?;
            return Some(Thing::Piece { id: piece.id, title });
        }
        let id = name.strip_prefix("results:").unwrap_or(name);
        let known = self.talk().results()?.get(id)?;
        (known.shown_to(&who) && known.removed_at.is_none()).then_some(Thing::Result { id: known.id })
    }

    /// Whether the person sent the file of this address in a chat for the model to have (`attach::card`).
    pub fn sent_open(&self, address: &str) -> bool {
        threads::sent_open(self.db(), address).unwrap_or_else(|error| {
            tracing::warn!(target: "chat", "what was sent in the chats is not read: {error}");
            false
        })
    }

    /// These things stand under the answer of the request this call runs in. Whether a screen beside the person shows
    /// it: this computer's app or a panel is open, or the person asked on a phone.
    pub fn note_shown(&self, origin: &Origin, things: Vec<Thing>) -> bool {
        self.talk().shown_now(&self.talk().talk_of(origin), &things);
        let of = Of::called(origin);
        self.note(Noted { of, things, unshown: None, off: None });
        self.screen_beside(origin)
    }

    /// The answer of the request this call runs in tells of a program turned off.
    pub(super) fn note_off(&self, origin: &Origin, system: &str) {
        let of = Of::called(origin);
        self.note(Noted { of, things: Vec::new(), unshown: None, off: Some(system.to_string()) });
    }

    /// The hub shows what the answer promised and forgot (section 5).
    pub fn note_forgotten(&self, request: &str, piece: &Piece) {
        let things = vec![Thing::Piece { id: piece.id.clone(), title: None }];
        self.note(Noted { of: Of::Request(request.to_string()), things, unshown: None, off: None });
    }

    /// Whether the answer promised it is not known: the chat gives a button for it.
    pub fn note_unshown(&self, request: &str, piece: &Piece) {
        let unshown = Some((piece.id.clone(), piece.look()));
        self.note(Noted { of: Of::Request(request.to_string()), things: Vec::new(), unshown, off: None });
    }

    /// Whether the person's own screen shows the chat: a phone they ask by is in their hand.
    pub fn screen_beside(&self, origin: &Origin) -> bool {
        let phone = crate::core::origin::is_phone(&origin.device);
        phone || (origin.device == COMPUTER && self.screen_nearby())
    }

    fn note(&self, noted: Noted) {
        let mut shows = self.shows.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        shows.push(noted);
        let over = shows.len().saturating_sub(NOTED);
        shows.drain(..over);
    }

    /// What this request shows, taken once: in the order it was named, each thing once.
    /// `place`: the request's device and its chat.
    pub(super) fn took_shows(
        &self,
        request: &str,
        place: (&str, Option<&str>),
        who: Option<&str>,
        started: u64,
        ended: u64,
    ) -> Shows {
        let (device, thread) = place;
        let mut noted = self.shows.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut taken = Shows::default();
        noted.retain_mut(|noted| {
            let its = match &noted.of {
                Of::Request(id) => id == request,
                Of::Call { device: on, thread: chat, who: by, at } => {
                    on == device
                        && super::chat::same_chat(chat.as_deref(), thread)
                        && by.as_deref() == who
                        && at + 1000 >= started
                        && *at <= ended + 5000
                }
            };
            if its {
                for thing in noted.things.drain(..) {
                    if taken.things.len() < given::SHOWN_MOST && !taken.things.iter().any(|known| known.same(&thing)) {
                        taken.things.push(thing);
                    }
                }
                taken.unshown = noted.unshown.take().or(taken.unshown.take());
                taken.off = noted.off.take().or(taken.off.take());
            }
            !its
        });
        if !taken.things.is_empty() {
            taken.unshown = None;
        }
        taken
    }

    /// Things kept for a line of this chat, as its meta names them. What is gone by now is left out.
    pub(super) fn kept_shown(&self, thread: &Thread, task: Option<&str>, things: &[Thing]) -> Vec<Value> {
        let kept: Vec<Value> = things.iter().filter_map(|thing| self.keep_thing(thread, task, thing)).collect();
        if let Some(results) = self.talk().results().filter(|_| !kept.is_empty()) {
            results.keep_to_limit();
        }
        kept
    }

    fn keep_thing(&self, thread: &Thread, task: Option<&str>, thing: &Thing) -> Option<Value> {
        let results = self.talk().results();
        let show = |showing: &Showing| -> Option<Value> {
            let kept = results?.show(thread, task, showing)?;
            Some(json!({ "id": kept.id, "version": kept.version }))
        };
        let words = self.words_kept();
        match thing {
            Thing::Result { id } => show(&Showing::Result(id.clone())),
            Thing::File { address, title } => {
                let of = || Showing::File { address: address.clone(), title: title.clone() };
                if words {
                    return show(&of());
                }
                // Nothing of the talk is written: the file is held for a day, as what a tool gave.
                let place = results?.place_of(address)?;
                let whose = given::Whose { owner: thread.owner.clone(), ..given::Whose::default() };
                let bytes = std::fs::read(place).ok()?;
                self.given()?.hold(&bytes, Some(address), &whose).map(|piece| json!({ "id": piece.id }))
            }
            Thing::Piece { id, title } => {
                let store = self.given()?;
                let piece = store.get(id)?;
                let showing = Showing::Piece {
                    id: piece.id.clone(),
                    place: store.file(&piece)?,
                    name: piece.name.clone(),
                    title: title.clone(),
                    from: piece.from.clone(),
                };
                let kept = words.then(|| show(&showing)).flatten();
                kept.or_else(|| store.shown_to(id, &thread.owner).map(|piece| json!({ "id": piece.id })))
            }
        }
    }

    /// The last screenshot of a screen run as it stopped, held till its end is told; None: there is none to show.
    pub fn note_frame(&self, work: &str, piece: Option<&Piece>) {
        let mut frames = self.frames.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        frames.retain(|(of, _)| of != work);
        frames.extend(piece.map(|piece| (work.to_string(), piece.id.clone())));
        let over = frames.len().saturating_sub(NOTED);
        frames.drain(..over);
    }

    /// The screenshot of an ended run, put away as what this line shows (docs/plans/show-in-chat.md, section 8).
    pub(super) fn frame_for(&self, work: &str, line: &Message) -> Option<Value> {
        let id = {
            let mut frames = self.frames.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let at = frames.iter().position(|(of, _)| of == work)?;
            frames.remove(at).1
        };
        let thread = threads::thread(self.db(), &line.thread).ok()??;
        self.kept_shown(&thread, line.task.as_deref(), &[Thing::Piece { id, title: None }]).pop()
    }

    /// A thing as a line keeps it (`{id, version?}`), as this person reads it now. None: it is gone.
    pub fn thing_view(&self, who: &str, kept: &Value) -> Option<ResultView> {
        let id = kept.get("id").and_then(Value::as_str)?;
        if given::whole_id(id) {
            return self.given()?.get(id).as_ref().map(result_view::passing);
        }
        let results = self.talk().results()?;
        let known = results.get(id).filter(|known| known.removed_at.is_none())?;
        let version = kept.get("version").and_then(Value::as_u64).and_then(|at| results.version(id, at as u32));
        let mut views = Views::new(self.talk(), results, who);
        Some(match version {
            Some(version) => views.at(&known, Some(&version)),
            None => views.newest(&known),
        })
    }

    /// A run's path as this person reads it: with its screenshot as a result, or none once that is gone.
    pub fn framed(&self, who: &str, mut path: Path) -> Path {
        let view = path.frame.take().and_then(|kept| self.thing_view(who, &kept));
        path.frame = view.and_then(|view| serde_json::to_value(view).ok());
        path
    }

    /// «Показать снимок»: what a line has only a button for is shown under it. None: another thing, or it is gone.
    pub fn show_unshown(&self, line: &Message, thread: &Thread, id: &str) -> Option<Message> {
        let mut meta = line.meta.clone()?;
        let named = meta.get(UNSHOWN)?.get("id")?.as_str()? == id;
        if !named {
            return None;
        }
        let thing = Thing::Piece { id: id.to_string(), title: None };
        let kept = self.kept_shown(thread, line.task.as_deref(), &[thing]);
        if kept.is_empty() {
            return None;
        }
        let fields = meta.as_object_mut()?;
        fields.remove(UNSHOWN);
        fields.insert(RESULTS.into(), json!(kept));
        threads::set_meta(self.db(), line.id, &meta).ok().filter(|set| *set)?;
        self.changed(&thread.id);
        Some(Message { meta: Some(meta), ..line.clone() })
    }
}

/// The meta of an answer's line that told of a program turned off.
pub(super) fn with_off(meta: Option<Value>, off: Option<String>) -> Option<Value> {
    let Some(off) = off else { return meta };
    let mut meta = meta.filter(Value::is_object).unwrap_or_else(|| json!({}));
    meta[OFF] = json!(off);
    Some(meta)
}

/// The meta of an answer's line with what it shows.
pub(super) fn with_shown(meta: Option<Value>, results: Vec<Value>, unshown: Option<(String, Look)>) -> Option<Value> {
    if results.is_empty() && unshown.is_none() {
        return meta;
    }
    let mut meta = meta.filter(Value::is_object).unwrap_or_else(|| json!({}));
    if !results.is_empty() {
        meta[RESULTS] = json!(results);
    }
    if let Some((id, look)) = unshown {
        meta[UNSHOWN] = json!({ "id": id, "look": look });
    }
    Some(meta)
}

/// How much of what was shown is kept, in bytes, asked each time: the household's setting.
pub type ShownLimit = std::sync::Arc<dyn Fn() -> u64 + Send + Sync>;

impl Results {
    pub fn set_shown_limit(&self, limit: ShownLimit) {
        let _ = self.shown_limit.set(limit);
    }

    /// What was shown, kept within the household's limit.
    pub fn keep_to_limit(&self) {
        if let Some(limit) = self.shown_limit.get() {
            let gone = self.keep_within(limit());
            if gone > 0 {
                tracing::info!(target: "results", "{gone} shown thing(s) went: over the place given to them");
            }
        }
    }
}

#[cfg(test)]
#[path = "shown_tests.rs"]
mod tests;
