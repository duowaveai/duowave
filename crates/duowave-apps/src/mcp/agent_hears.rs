//! What is said in a film or a recording, for an agent (docs/plans/chat-attach.md, section 10): `hear_file` gives the
//! words with their times, heard by the home's own hearing (capabilities/said.rs). An agent has no ear of its own.
//!
//! - **The agent of the home's own machine** names a file in the folders its machine shares, or one the hub named.
//! - **An agent on another computer of the home** names a file of the hub's as its task does, or sends its own: `send`
//!   gives an address to put the sound to, once, and the name the file has from then on. The address is the pass, so
//!   the agent's key never goes into a shell. What it sent goes in an hour.
//! - **The folder's rule holds.** Whoever gave the task sees the folder. One closed to clouds is asked for once
//!   for a task, when its words would go to a model there, or its sound to a hearing there. Whose yes counts is the one
//!   rule's (`core::danger`, `Access`): the same question as `files_take` asks, and one yes serves both.
//! - **An agent on the internet** has no home line, and so no ear here.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use futures::StreamExt;
use serde_json::{json, Map, Value};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

use super::agent_media::{machine_address, AGENT_FOLDER, MACHINE_HOME};
use super::home_line::HomeLine;
use crate::bus::address::Address;
use crate::bus::providers::files::places::Spot;
use crate::bus::providers::files::{path, Files, Kind};
use crate::capabilities::said::{ear_for, said_in, Ask, Recording, Said, CLOSED};
use crate::client::attach::{address_of, home_place};
use crate::core::identity::roles::Role;
use crate::core::identity::Principal;
use crate::talk::attach::LEFT_FREE;
use crate::talk::works::Work;

pub const HEAR: &str = "hear_file";
/// Where a file of another computer is sent: this and the address's last part.
pub const SOUND_PATH: &str = "/mcp/sound";
/// The letters of one call: some twenty minutes of talk.
const LETTERS: usize = 24_000;
/// The same with each word's own time.
const LETTERS_BY_WORD: usize = 5_000;
/// The time a call hears, inside what its harness gives it.
const HEARS: Duration = Duration::from_secs(240);
/// It hears this long at least, whatever is left of it.
const HEARS_LEAST: Duration = Duration::from_secs(5);
/// Of a refused file, at most this much is read before the answer.
const REFUSED_READ: usize = 16 * 1024 * 1024;
/// The biggest file sent: nine hours of plain sound.
const SENT_MOST: u64 = 1024 * 1024 * 1024;
/// The files one agent has here at once.
const SENT_AT_ONCE: usize = 5;
/// An address waits this long for its file, and a file for the next question of it.
const KEPT: Duration = Duration::from_secs(3600);
/// How often a file on its way looks at the room left, in bytes.
const LOOK_EVERY: u64 = 64 * 1024 * 1024;
/// The names of the files sent.
const SENT: &str = "sent-";

/// The tool. `own`: for the agent of the home's own machine; `cloud`: the home hears in a cloud now.
pub fn tool(own: bool, cloud: bool) -> Value {
    let text = |description: &str| json!({ "type": "string", "description": description });
    let place = match cloud {
        true => {
            " The home hears in a cloud now: the sound leaves the home. Tell the person so before you ask for a \
file of theirs."
        }
        false => " It is heard at home, the sound goes nowhere.",
    };
    let file = match own {
        true => format!(
            "The file: its path on your machine, in {MACHINE_HOME}/Agent or {MACHINE_HOME}/Projects, or a name DuoWave \
gave (results:r-…, files/…). A file elsewhere on your machine: copy it there first."
        ),
        false => "The file: its path as the task names it, a name DuoWave gave (results:r-…, files/…), or sent-…, the \
one you sent. With `send`: your file's own name, as talk.m4a."
            .to_string(),
    };
    let mut fields = json!({
        "file": text(&file),
        "task": text("The task it is for: DuoWave's id from the task line (dw-…). A file of the home's needs it."),
        "from": { "type": "number", "minimum": 0, "description": "The second to begin at, 75 for 1:15. None: the start." },
        "to": { "type": "number", "minimum": 0, "description": "The second to end at. None: the end." },
        "language": text("The language spoken, as en or ru, when you know it. None: it is heard."),
        "words": { "type": "boolean", "description": "The time of each word too, for a cut inside a line." },
    });
    if !own {
        fields["send"] =
            json!({ "type": "boolean", "description": "Give an address to send a file of your computer to." });
    }
    json!({ "name": HEAR,
        "description": format!("What is said in a film or a sound recording: the words in lines, each with the time \
it is said at. For a summary, subtitles, a translation, a cut at a word. It does not tell who is speaking, and tells \
nothing of music and noises. A long one comes in parts: the answer's end names the second to go on from.{place}"),
        "inputSchema": { "type": "object", "properties": fields } })
}

/// A file an agent sends, or its address that waits.
struct Sent {
    /// The key it is of.
    key: String,
    /// `sent-<12 hex>`.
    name: String,
    /// The last part of the address; none once the file is here.
    token: Option<String>,
    /// The file is on its way.
    coming: bool,
    title: String,
    file: PathBuf,
    /// When it was last asked about.
    at: Instant,
}

/// The files agents sent, in `DATA_DIR/talk/sounds`.
#[derive(Default)]
pub struct Sounds {
    dir: Mutex<Option<PathBuf>>,
    kept: Mutex<Vec<Sent>>,
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Sounds {
    /// Their folder, beside what waits to be sent in the chat. What a gateway before this one left there goes.
    pub fn set_dir(&self, files: &Files) {
        let dir = files.places().files.parent().map(Path::to_path_buf).unwrap_or_default().join("talk").join("sounds");
        let _ = std::fs::remove_dir_all(&dir);
        *locked(&self.dir) = Some(dir);
    }

    /// The old ones go, and of this key's the oldest when there are too many.
    fn sweep(&self, key: Option<&str>) {
        let mut kept = locked(&self.kept);
        let mut gone = Vec::new();
        let old = |sent: &Sent| !sent.coming && sent.at.elapsed() >= KEPT;
        let mut stays = Vec::new();
        for sent in kept.drain(..) {
            if old(&sent) {
                gone.push(sent);
            } else {
                stays.push(sent);
            }
        }
        *kept = stays;
        if let Some(key) = key {
            while kept.iter().filter(|sent| sent.key == key).count() >= SENT_AT_ONCE {
                let mine = kept.iter().enumerate().filter(|(_, sent)| sent.key == key && !sent.coming);
                let Some((oldest, _)) = mine.min_by_key(|(_, sent)| sent.at) else { break };
                gone.push(kept.remove(oldest));
            }
        }
        drop(kept);
        for sent in gone {
            let _ = std::fs::remove_file(&sent.file);
        }
    }

    /// An address for a file of this key's: its name from now on, and the address's last part.
    fn wait_for(&self, key: &str, called: Option<&str>) -> Result<(String, String), String> {
        self.sweep(Some(key));
        let dir = locked(&self.dir).clone().ok_or("this home takes no files")?;
        let random = |bytes: usize| hex::encode(crate::utils::ids::random_bytes(bytes));
        let (name, token) = (format!("{SENT}{}", random(6)), random(24));
        let title = called.and_then(|called| called.rsplit(['/', '\\']).next()).unwrap_or(&name).trim().to_string();
        let kind = title.rsplit_once('.').map(|(_, kind)| kind.to_ascii_lowercase());
        let kind = kind.filter(|kind| (1..=5).contains(&kind.len()) && kind.chars().all(|c| c.is_ascii_alphanumeric()));
        let file = dir.join(kind.map_or(name.clone(), |kind| format!("{name}.{kind}")));
        locked(&self.kept).push(Sent {
            key: key.to_string(),
            name: name.clone(),
            token: Some(token.clone()),
            coming: false,
            title,
            file,
            at: Instant::now(),
        });
        Ok((name, token))
    }

    /// Where the file of this address goes. None: no such address, or its file is here or on its way.
    fn begin(&self, token: &str) -> Option<PathBuf> {
        let mut kept = locked(&self.kept);
        let sent = kept.iter_mut().find(|sent| sent.token.as_deref() == Some(token))?;
        if sent.coming || sent.at.elapsed() >= KEPT {
            return None;
        }
        sent.coming = true;
        Some(sent.file.clone())
    }

    /// The file came whole, and its address is no more; or it did not, and may be sent again. Its name.
    fn over(&self, token: &str, whole: bool) -> Option<String> {
        let mut kept = locked(&self.kept);
        let sent = kept.iter_mut().find(|sent| sent.token.as_deref() == Some(token))?;
        (sent.coming, sent.at) = (false, Instant::now());
        if whole {
            sent.token = None;
        }
        Some(sent.name.clone())
    }

    /// A file this key sent.
    fn of(&self, key: &str, name: &str) -> Option<Recording> {
        let mut kept = locked(&self.kept);
        let sent = kept.iter_mut().find(|sent| sent.key == key && sent.name == name && sent.token.is_none())?;
        sent.at = Instant::now();
        Some(Recording { title: sent.title.clone(), file: sent.file.clone() })
    }

    /// Takes what comes to an address. An error is in words for the agent, with whether the address stands.
    pub async fn take(self: &Arc<Self>, token: &str, body: axum::body::Body) -> Result<String, (u16, String)> {
        let Some(file) = self.begin(token) else {
            let_through(body).await;
            return Err((404, "no such address, or its file is here already".to_string()));
        };
        let came = write_down(&file, body).await;
        if came.is_err() {
            let _ = tokio::fs::remove_file(&file).await;
        }
        let name = self.over(token, came.is_ok()).ok_or((404, "the address is no more".to_string()))?;
        let bytes = came?;
        let sounds: Weak<Sounds> = Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::time::sleep(KEPT + Duration::from_secs(5)).await;
            if let Some(sounds) = sounds.upgrade() {
                sounds.sweep(None);
            }
        });
        Ok(format!("Taken, {bytes} bytes. Now call {HEAR} with file: {name}. It is here for an hour.\n"))
    }
}

/// Reads a refused file to its end, a small one: a sender cut off in the middle of it sees a broken connection, not why
/// it was refused (Windows drops the answer with the connection).
async fn let_through(body: axum::body::Body) {
    let reading = async {
        let (mut bytes, mut body) = (0, body.into_data_stream());
        while let Some(Ok(piece)) = body.next().await {
            bytes += piece.len();
            if bytes > REFUSED_READ {
                break;
            }
        }
    };
    let _ = tokio::time::timeout(Duration::from_secs(5), reading).await;
}

async fn write_down(file: &Path, body: axum::body::Body) -> Result<u64, (u16, String)> {
    let failed = |error: std::io::Error| (500, format!("the file could not be written: {error}"));
    if let Some(dir) = file.parent() {
        tokio::fs::create_dir_all(dir).await.map_err(failed)?;
    }
    let room = || crate::operations::system_memory::free_disk_mb(file).map(|free| free * 1024 * 1024);
    let full = || room().is_some_and(|free| free < LEFT_FREE);
    let no_room = || (507, "the home's disk has no room for it: send its sound alone, or a part of it".to_string());
    if full() {
        return Err(no_room());
    }
    let mut to = tokio::fs::File::create(file).await.map_err(failed)?;
    let (mut bytes, mut looked) = (0u64, 0u64);
    let mut body = body.into_data_stream();
    while let Some(piece) = body.next().await {
        let piece = piece.map_err(|_| (400, "the file was cut on its way: send it again".to_string()))?;
        bytes += piece.len() as u64;
        if bytes > SENT_MOST {
            return Err((413, "it is over 1 GB: send its sound alone, without the picture".into()));
        }
        if bytes - looked >= LOOK_EVERY {
            looked = bytes;
            if full() {
                return Err(no_room());
            }
        }
        to.write_all(&piece).await.map_err(failed)?;
    }
    to.flush().await.map_err(failed)?;
    match bytes {
        0 => Err((400, "nothing came: send the file as the request's body".into())),
        bytes => Ok(bytes),
    }
}

/// A file of the hub's an agent named, and what its folder says of it.
#[derive(Debug)]
struct Named {
    recording: Recording,
    /// Its folder as the person knows it.
    folder: String,
    /// The words may go to the agent without a question.
    words: bool,
    /// The sound may go to a cloud without a question.
    leaves: bool,
}

impl HomeLine {
    pub(super) async fn hear_file(&self, principal: &Principal, args: &Map<String, Value>) -> Result<String, String> {
        let begun = Instant::now();
        let text = |key: &str| args.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
        let own = self.in_own_machine(principal);
        if args.get("send").and_then(Value::as_bool).unwrap_or_default() {
            return match own {
                true => Err(format!(
                    "nothing is sent from your machine: put the file into {MACHINE_HOME}/Agent and name it"
                )),
                false => self.sound_address(principal, text("file")),
            };
        }
        // Before a person is asked for a folder in vain.
        ear_for(self.speech(), true)?;
        let name = text("file").ok_or_else(|| crate::tr!(works::field_field_is, field = "file"))?;
        let task = text("task");
        let work = task.zip(self.talk()).and_then(|(task, talk)| {
            let line = format!("agent-{}/{task}", principal.id);
            talk.system_work(&line)
        });
        let (recording, may_leave) = match name.starts_with(SENT) {
            true => {
                let sent = self.sounds.of(&principal.id, name);
                (sent.ok_or_else(|| format!("{name} is not here (any more): send it again with `send`"))?, true)
            }
            false => {
                let named = self.named_recording(name, own, work.as_ref()).await?;
                let leaves = self.recording_allowed(principal, task, work.as_ref(), &named).await?;
                (named.recording, leaves)
            }
        };
        let ear = ear_for(self.speech(), may_leave)?;
        let second = |key: &str| args.get(key).and_then(Value::as_f64).filter(|at| at.is_finite() && *at >= 0.0);
        let by_word = args.get("words").and_then(Value::as_bool).unwrap_or_default();
        let ask = Ask {
            from: second("from").unwrap_or(0.0),
            to: second("to"),
            language: text("language").and_then(crate::locale::normalize),
            letters: if by_word { LETTERS_BY_WORD } else { LETTERS },
            // The wait for a person's word is the call's time too.
            wait: self.call_time(principal).saturating_sub(begun.elapsed()).clamp(HEARS_LEAST, HEARS),
        };
        if ask.to.is_some_and(|to| to <= ask.from) {
            return Err("`to` is not after `from`".into());
        }
        // The call given up is heard no further.
        let cancel = CancellationToken::new();
        let _stop = cancel.clone().drop_guard();
        let said = said_in(&ear, &recording.file, &ask, &cancel).await;
        let said = said.map_err(|why| match own && why.contains("nothing that reads") {
            true => format!(
                "{why}: take the sound out with ffmpeg (-vn -ac 1 -ar 16000 -c:a pcm_s16le, to a .wav in \
{MACHINE_HOME}/{AGENT_FOLDER}) and name that file"
            ),
            false => why,
        })?;
        self.note_heard(principal, work.as_ref(), &said, &ask, ear.at_home, &recording.file);
        let on = |rest: f64| format!("This is not all of it: call {HEAR} again with from: {rest:.1}.");
        let mut words = said.in_words(&recording.title, &ask, by_word, on);
        if !ear.at_home {
            words.push_str("\nIt was heard in a cloud: the sound left the home.");
        }
        Ok(words)
    }

    /// Where a file of the agent's own computer goes.
    fn sound_address(&self, principal: &Principal, called: Option<&str>) -> Result<String, String> {
        let base = self.reached_at(principal).ok_or("DuoWave does not know by what address you reach it")?;
        let (name, token) = self.sounds.wait_for(&principal.id, called)?;
        Ok(format!(
            "Send the file there, once, within an hour:\ncurl -sS -T FILE {base}{SOUND_PATH}/{token}\nUp to 1 GB; of a film \
its sound alone is enough and comes sooner (ffmpeg -i FILM -vn -ac 1 -b:a 48k talk.m4a). Then call {HEAR} with \
file: {name}."
        ))
    }

    /// The file of a name, for the agent of this task.
    async fn named_recording(&self, name: &str, own: bool, work: Option<&Work>) -> Result<Named, String> {
        let files = self.files().ok_or("this home has no folders")?;
        let (name, work) = (name.to_string(), work.cloned());
        let talk = self.talk();
        let found = tokio::task::spawn_blocking(move || {
            if own && name.starts_with('/') {
                return of_machine(&files, &name);
            }
            let work = work.ok_or("name the task the file is of (dw-…), and check its id")?;
            if let Some(id) = Some(name.strip_prefix("results:").unwrap_or(&name)).filter(|id| id.starts_with("r-")) {
                let talk = talk.ok_or("results are not ready yet")?;
                return of_results(&files, &talk, &work, id);
            }
            of_home(&files, talk.as_deref(), &work, &name)
        });
        found.await.map_err(|error| error.to_string())?
    }

    /// The person's word where the folder's rule needs one: whether the sound may leave the home.
    async fn recording_allowed(
        &self,
        principal: &Principal,
        task: Option<&str>,
        work: Option<&Work>,
        named: &Named,
    ) -> Result<bool, String> {
        let at_home = self.speech().is_some_and(|speech| speech.file_ear(false).is_some());
        if named.words && (named.leaves || at_home) {
            return Ok(named.leaves);
        }
        let Some((task, work)) = task.zip(work) else {
            return Err(format!("{CLOSED}. Name the task (dw-…), and the person is asked"));
        };
        self.folder_allowed(principal, task, work, &named.folder, HEAR).await?;
        Ok(true)
    }

    /// The event log's line of it (rule 4): what was heard for whom, and whether the sound left the home.
    fn note_heard(
        &self,
        principal: &Principal,
        work: Option<&Work>,
        said: &Said,
        ask: &Ask,
        at_home: bool,
        file: &Path,
    ) {
        use crate::course::{self, kinds, Event, How};
        let course =
            course::course_or_new(work.and_then(|work| work.course.as_deref()).or(course::current().as_deref()));
        let mut event = Event::new(course, kinds::FILE_HEARD, course::agent(&principal.id), How::Seen)
            .data(said.event(ask, at_home, file));
        if let Some(work) = work {
            event = event.work(work.id.clone());
        }
        self.log_course(event);
    }
}

/// A file in the folders the agent's machine shares.
fn of_machine(files: &Files, name: &str) -> Result<Named, String> {
    let elsewhere = || {
        format!(
            "DuoWave sees only {MACHINE_HOME}/{AGENT_FOLDER} and {MACHINE_HOME}/Projects of your machine: copy the file \
there, or its sound alone, and name the copy"
        )
    };
    let address = machine_address(name).ok_or_else(elsewhere)?;
    let spot = files.places().spot(&address).ok_or_else(elsewhere)?;
    let mut named = at_spot(files, &spot)?;
    // Its own working folders: their words are the agent's already, and go where its model is.
    named.words = true;
    named.leaves |= files.leaving().1;
    Ok(named)
}

/// A result of the person's whose task this is.
fn of_results(files: &Files, talk: &crate::talk::TalkLayer, work: &Work, id: &str) -> Result<Named, String> {
    let nothing = || format!("there is no results:{id} here for this person");
    let whose = talk.chat().map(|chat| chat.owner_of_work(work));
    let known = talk.results().and_then(|results| results.get(id)).filter(|known| known.removed_at.is_none());
    let known = known.filter(|known| whose.as_deref().is_none_or(|whose| known.shown_to(whose))).ok_or_else(nothing)?;
    let thing = talk.thing_shown(&crate::talk::shown::Thing::Result { id: known.id.clone() }).ok_or_else(nothing)?;
    let own = known.work.as_deref() == Some(work.id.as_str());
    let place = home_place(files.places(), &thing.file).and_then(|place| Address::parse(&address_of(&place)).ok());
    let folder = place.and_then(|address| files.places().spot(&address)).map(|spot| spot.folder);
    let ticked = thing.open || folder.as_ref().is_some_and(|folder| files.rule(folder).model);
    Ok(Named {
        folder: folder.as_ref().map_or_else(|| thing.title.clone(), shown),
        words: ticked || own || !files.leaving().1,
        leaves: ticked || (own && files.leaving().1),
        recording: Recording { title: thing.title, file: thing.file },
    })
}

/// A file of the home folder, by its address or by its path on the hub's computer, as a task names what was sent with
/// it.
fn of_home(files: &Files, talk: Option<&crate::talk::TalkLayer>, work: &Work, name: &str) -> Result<Named, String> {
    let nothing = || format!("there is no {name} here for this person");
    let address = match name.starts_with("files/") {
        true => name.to_string(),
        false => match home_place(files.places(), Path::new(name)) {
            Some(place) => address_of(&place),
            None => {
                return Err(format!("{name} is no file of the home's. One of your own computer: send it with `send`"))
            }
        },
    };
    let address = Address::parse(&address).map_err(|_| nothing())?;
    let spot = files.places().spot(&address).ok_or_else(nothing)?;
    // Read back after a restart nobody knows the role: no more than the family's.
    let role = work.origin.role.unwrap_or(Role::Member);
    // What this work itself made is its own.
    let own = spot.kind == Kind::Work && spot.folder.as_str() == format!("files/work/{}", work.id);
    let closed = matches!(spot.kind, Kind::App | Kind::Person | Kind::Work) || !files.rule(&spot.folder).sees(role);
    if closed && !own {
        return Err(nothing());
    }
    let mut named = at_spot(files, &spot)?;
    named.words |= own;
    // The person sent it in a chat for a model to have: asked once is enough.
    if talk.and_then(|talk| talk.chat()).is_some_and(|chat| chat.sent_open(address.as_str())) {
        (named.words, named.leaves) = (true, true);
    }
    Ok(named)
}

fn at_spot(files: &Files, spot: &Spot) -> Result<Named, String> {
    let file = path::existing(&spot.root, &spot.rest).ok().filter(|file| file.is_file());
    let file = file.ok_or_else(|| format!("there is no file {}", spot.rest.join("/")))?;
    let title = file.file_name().unwrap_or_default().to_string_lossy().to_string();
    let ticked = files.rule(&spot.folder).model;
    Ok(Named {
        recording: Recording { title, file },
        folder: shown(&spot.folder),
        words: files.may_model(&spot.folder),
        leaves: ticked,
    })
}

/// A folder's address as a person reads it: `Documents`, `Projects/Ремонт`.
fn shown(folder: &Address) -> String {
    let address = folder.as_str();
    match address.strip_prefix("files/project/") {
        Some(project) => format!("Projects/{project}"),
        None => address.strip_prefix("files/home/").unwrap_or(address).to_string(),
    }
}

#[cfg(test)]
#[path = "agent_hears_tests.rs"]
mod tests;
