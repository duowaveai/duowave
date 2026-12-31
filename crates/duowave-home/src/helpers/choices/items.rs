//! What a computer has to hear and speak with, a row for each model and each voice. From its own words alone
//! (`GET /api/v1/models`, the same near and far), so all of it is plain logic. What is left out and how a voice is called
//! follows the panel's windows (panel/src/screens/speech-rows.ts).

use serde::Serialize;
use serde_json::Value;

use super::super::computer::Part;
use crate::settings::definitions::WaitingChoice;
use crate::speech::cloud_speech::Sex;

/// One voice, or one model that recognizes speech.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// `<group>:<its id there>`, only to be sent back.
    pub id: String,
    pub group: String,
    pub title: String,
    /// The model a voice belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Empty: every language of the home.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub languages: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sex: Option<Sex>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    #[serde(flatten)]
    pub state: State,
    /// What stopped it when it was chosen last: it did not come down, the memory is short, its computer refused it.
    /// A press tries again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// DuoWave advises it for this home.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub advised: bool,
    /// `character`: the voice a character came with; `own`: made at this computer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own: Option<&'static str>,
    /// «Послушать» works for it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub listen: bool,
    /// The live talk of the same service can speak with it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub live: bool,
    /// The words come while one speaks.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub words: bool,
    /// Whoever it stands under works by it now.
    #[serde(skip)]
    pub works: bool,
    /// Works there while nobody named another.
    #[serde(skip)]
    pub usual: bool,
    /// By what it is chosen: the model, and one voice of it.
    #[serde(skip)]
    pub card: String,
    #[serde(skip)]
    pub voice: Option<String>,
}

/// Whether it can work at once.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum State {
    #[default]
    Ready,
    /// Chosen, it comes down first.
    Download {
        #[serde(skip_serializing_if = "Option::is_none")]
        mb: Option<u64>,
    },
    /// On its way.
    Loading {
        #[serde(skip_serializing_if = "Option::is_none")]
        percent: Option<u64>,
    },
    /// Chosen for a computer that is away.
    Waits,
}

/// A computer as its rows are made.
pub struct Computer<'a> {
    pub group: &'a str,
    /// What it says of its models, now or last.
    pub models: &'a Value,
    /// The package of the character who answers now, when it brought a voice.
    pub character: Option<&'a str>,
    /// What was chosen for it while it is away.
    pub waits: Option<&'a WaitingChoice>,
    /// A phrase can be said by it now.
    pub up: bool,
}

pub fn of_computer(part: Part, computer: &Computer) -> Vec<Item> {
    match part {
        Part::Hearing => hearing(computer),
        Part::Voice => voices(computer),
    }
}

/// A title of the catalog without what it adds of the model after a dash: «Silero v4 — пять голосов» is «Silero v4».
pub fn plain_title(title: &str) -> &str {
    title.split(" — ").next().unwrap_or(title).trim()
}

/// A voice by its model's title and its own name in it, and the model where the title does not say it. Silero's voices are
/// people, so the name goes alone. Those of any other model with several only say what they are, and the model leads.
pub fn voice_title(id: &str, model: &str, name: Option<&str>) -> (String, Option<String>) {
    match name {
        None => (model.into(), None),
        Some(name) if id.starts_with("silero") => (name.into(), Some(model.into())),
        Some(name) => (format!("{model}, {}", lower_first(name)), None),
    }
}

/// The first sentence, without its full stop: a row says one thing.
pub fn first_sentence(text: &str) -> &str {
    let mut chars = text.char_indices().peekable();
    while let Some((at, char)) = chars.next() {
        let ends = matches!(char, '.' | '!' | '?' | '।' | '۔');
        if ends && chars.peek().is_none_or(|(_, next)| next.is_whitespace()) {
            return text[..at].trim();
        }
    }
    text.trim()
}

/// The language's own part of a code: `ru_RU` → `ru`.
fn language_of(code: &str) -> String {
    code.trim().split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase()
}

fn text(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|text| !text.is_empty())
}

fn cards<'a>(models: &'a Value, kind: &str) -> impl Iterator<Item = &'a Value> {
    models[kind].as_array().into_iter().flatten()
}

/// What was chosen while the computer was away.
fn left<'a>(computer: &Computer<'a>, id: &str) -> Option<&'a WaitingChoice> {
    computer.waits.filter(|choice| choice.model == id)
}

/// The choice that waits for the computer; one it refused waits no more.
fn waiting<'a>(computer: &Computer<'a>, id: &str) -> Option<&'a WaitingChoice> {
    left(computer, id).filter(|choice| choice.why.is_none())
}

fn hearing(computer: &Computer) -> Vec<Item> {
    let local = &computer.models["localAsr"];
    let mut advised = false;
    // Yandex has a group of its own, and a model with no file for a computer runs only on a server.
    let near = |card: &&Value| {
        card["id"] != "yandex" && (card["active"] == true || card["local"]["runsHere"].as_bool().unwrap_or(true))
    };
    cards(computer.models, "asr")
        .filter(near)
        .filter_map(|card| {
            let id = text(&card["id"])?;
            let (works, pending) = (card["active"] == true, card["pending"] == true);
            // No word on its file: a recognition server runs them all.
            let here = works || card["local"]["installed"].as_bool().unwrap_or(true);
            let phase = local["phase"].as_str().filter(|_| pending && !works);
            let failed = || text(&local["error"]).filter(|_| phase == Some("failed")).map(str::to_string);
            let state = match phase {
                _ if waiting(computer, id).is_some() => State::Waits,
                Some("downloading") => {
                    let (bytes, total) = (local["bytes"].as_u64()?, local["total"].as_u64()?);
                    State::Loading { percent: (bytes * 100).checked_div(total) }
                }
                Some("loading") => State::Loading { percent: None },
                _ if here => State::Ready,
                _ => State::Download { mb: card["local"]["size"].as_u64().map(|size| size.div_ceil(1_000_000)) },
            };
            // The catalog advises several, the best first: one of them has the word.
            let first = card["recommended"] == true && !std::mem::replace(&mut advised, true);
            Some(Item {
                id: format!("{}:{id}", computer.group),
                group: computer.group.into(),
                title: plain_title(text(&card["title"]).unwrap_or(id)).into(),
                languages: strings(&card["local"]["languages"]),
                about: text(&card["description"]).map(|text| first_sentence(text).into()),
                state,
                why: failed().or_else(|| left(computer, id)?.why.clone()),
                advised: first,
                works,
                card: id.into(),
                ..Item::default()
            })
        })
        .collect()
}

fn strings(value: &Value) -> Vec<String> {
    value.as_array().into_iter().flatten().filter_map(|one| one.as_str().map(str::to_string)).collect()
}

fn voices(computer: &Computer) -> Vec<Item> {
    let pending = &computer.models["ttsPending"];
    // On its way: one that waits for the owner's «всё равно?» or failed stands as it was.
    let coming = |id: &str| pending["modelId"] == id && !matches!(pending["state"].as_str(), Some("tight" | "failed"));
    let brought = |id: &str| computer.character.is_some_and(|package| id.starts_with(&format!("own:c-{package}-")));
    let shown = |card: &&Value| {
        let Some(id) = text(&card["id"]).filter(|_| card["engine"] != "yandex") else { return false };
        let held = card["active"] == true || coming(id) || waiting(computer, id).is_some();
        held || (card["state"] != "unsupported" && (card["group"] != "character" || brought(id)))
    };
    let cards = cards(computer.models, "tts").filter(shown);
    cards.flat_map(|card| voices_of(computer, card, pending, &coming)).collect()
}

/// A voice of the open registry has its language in its title («Amy · en») and a word on its quality in place of a
/// description («Среднее качество · en_US»).
pub fn before_dot(text: &str) -> &str {
    text.split(" · ").next().unwrap_or(text).trim()
}

fn voices_of(computer: &Computer, card: &Value, pending: &Value, coming: &dyn Fn(&str) -> bool) -> Vec<Item> {
    let id = text(&card["id"]).unwrap_or_default();
    let title = before_dot(plain_title(text(&card["title"]).unwrap_or(id)));
    let engine = card["engine"].as_str().unwrap_or_default();
    let list = card["voices"].as_array().map(Vec::as_slice).unwrap_or_default();
    let several = list.len() > 1;
    let own = match card["group"].as_str() {
        Some("character") => Some("character"),
        Some("own") => Some("own"),
        _ => None,
    };
    let (named, about) = match (several, own) {
        // Of a model with several voices the description is of the model.
        (true, _) => (None, None),
        (false, Some(_)) => (text(&card["own"]["engineTitle"]).map(str::to_string), None),
        (false, None) => {
            let about = text(&card["description"]).map(|text| before_dot(first_sentence(text)).to_string());
            ((engine == "piper").then(|| "Piper".to_string()), about)
        }
    };
    let waits = waiting(computer, id);
    let installed = card["installed"] == true;
    let (starts, fell) =
        if card["active"] == true && own.is_none() { server_of(computer.models, card) } else { Default::default() };
    let of_voice = |voice: &Value| {
        let voice_id = text(&voice["id"])?;
        let (title, its) = voice_title(id, title, several.then(|| text(&voice["name"]).unwrap_or(voice_id)));
        let this = |choice: Option<&str>| choice.is_none_or(|choice| choice == voice_id);
        let works = card["active"] == true && (!several || computer.models["ttsActive"]["voiceId"] == voice_id);
        let state = if waits.is_some_and(|choice| this(choice.voice.as_deref())) {
            State::Waits
        } else if (coming(id) && this(pending["voiceId"].as_str())) || card["state"] == "installing" {
            State::Loading { percent: pending["progress"].as_u64().or(card["progress"].as_u64()) }
        } else if let Some(starts) = starts.clone().filter(|_| works) {
            starts
        } else if installed {
            State::Ready
        } else {
            State::Download { mb: card["needs"]["downloadMb"].as_u64() }
        };
        let stopped = (pending["modelId"] == id && this(pending["voiceId"].as_str())).then_some(pending);
        let refused = || left(computer, id).filter(|choice| this(choice.voice.as_deref()))?.why.clone();
        // A voice made at the computer gives its own sample.
        let sounds = own.is_none() || card["own"]["samples"].as_u64().is_some_and(|count| count > 0);
        Some(Item {
            id: format!("{}:{voice_id}", computer.group),
            group: computer.group.into(),
            title,
            model: its.or_else(|| named.clone()),
            languages: text(&voice["language"]).or(text(&card["locale"])).map(language_of).into_iter().collect(),
            sex: serde_json::from_value(voice["sex"].clone()).ok(),
            about: about.clone(),
            listen: computer.up && installed && sounds,
            state,
            why: stopped.and_then(why_stopped).or_else(refused).or_else(|| fell.clone().filter(|_| works)),
            advised: card["recommended"] == true,
            own,
            works,
            card: id.into(),
            voice: Some(voice_id.into()),
            ..Item::default()
        })
    };
    list.iter().filter_map(of_voice).collect()
}

/// The server a computer keeps for its voices, while it does not speak with the chosen one: how far that is, or why it did
/// not come up. A press chooses a voice at once, and its server takes a while (31.12: the mark stood, and nobody could tell
/// whether the voice was changing). One's own voices have servers of their own.
fn server_of(models: &Value, card: &Value) -> (Option<State>, Option<String>) {
    let server = &models["ttsManaged"];
    if models["ttsUp"] == true && card["loaded"] == true {
        return (None, None);
    }
    match server["phase"].as_str() {
        Some("installing") => (Some(State::Loading { percent: server["percent"].as_u64() }), None),
        // The share is the installation's: how long a start takes nobody knows.
        Some("starting") => (Some(State::Loading { percent: None }), None),
        Some(_) if models["restarting"] == "tts" => (Some(State::Loading { percent: None }), None),
        Some("failed") => (None, text(&server["error"]).map(str::to_string)),
        _ => (None, None),
    }
}

/// Why a voice on its way stopped there: the memory is told as it is, of a failure only the cause is.
fn why_stopped(pending: &Value) -> Option<String> {
    let reason = text(&pending["reason"]);
    match pending["state"].as_str()? {
        "tight" => reason.map(str::to_string),
        "failed" => Some(match reason {
            Some(why) => crate::tr!(services::voice_did_not_install_why, why = why),
            None => crate::tr!(services::voice_did_not_install),
        }),
        _ => None,
    }
}

fn lower_first(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map(|first| first.to_lowercase().chain(chars).collect()).unwrap_or_default()
}
