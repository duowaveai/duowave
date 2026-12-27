//! The voice channel's routes (docs/plans/audio-interface-3.md, «К2», «API»):
//!
//! - `GET /api/v1/talk/voice` — whether this gateway has the computer's ear (`port`), whether this panel is on this
//!   computer (`here`), what the channel does, its switches, the key and whether another program holds it, the echo
//!   check's result, the microphone's access and whether a call holds it.
//! - `PUT /api/v1/talk/voice` — the switches (`sounds`, `marks`, `bargeIn`, `strip`, `word`), the volume of
//!   the sounds and of a call's marks (`soundVolume`, `marksVolume`, percent) and the key (`key`); the admin's
//!   (`station.mode`), as the choice of «Как говорить».
//! - `POST /api/v1/talk/voice/press`, `…/release` (`{heldMs}`), `…/stop`, `…/hush` (the pill's «Хватит»: the talk
//!   stops, the strip stays) — only from this computer (zone `Local`) and with the panel's microphone right
//!   (`station.say`): a phone cannot open the computer's microphone.
//! - `POST /api/v1/talk/voice/check` — the echo check: from this computer, the admin's.
//! - `POST /api/v1/talk/voice/session` — the call in the panel on this computer (docs/plans/simpler-hub.md, stage 1):
//!   the talk's own session (`TALK`) begins, as a phone's talk does — the channel listens again after each answer, until
//!   a minute of quiet, «хватит» or `DELETE …/session`, which ends it (`talk.session` in the event log, both ways).
//!   `PUT …/session {muted}` turns the session's microphone off and on again; the session stands. All three answer
//!   `{state}` (the channel's view: `session`, `muted`, `over`), from this computer only, with the panel's microphone
//!   right (`station.say`), as `…/press`.
//! - `POST /api/v1/talk/voice/timers/stop` — the pill's «Стоп» of a timer ringing on this computer (stage 6 of
//!   docs/plans/agent-first-decisions.md): from this computer, whoever is at it; works without the ear too.
//! - `POST /api/v1/talk/voice/panel {work?, place?}` — the strip asks for the panel's window (from this computer); with
//!   a work, the window opens at that work's card in the chat («Показать», docs/plans/own-agent/result-cards.md); with
//!   a place, where a tool's window stands, `chat` or a project's thread («Открыть», docs/plans/mcp-apps.md), or a
//!   settings page, `settings:<page>` (the island's «Экран» before «Управление экраном» is set up,
//!   docs/plans/touch-voice.md).
//! - `POST /api/v1/talk/voice/strip` (`{width, height, shown}`) — the strip's page says how big its pill is and whether
//!   it shows anything (from this computer); the app sizes and hides the strip's window by it (docs/plans/voice-pill.md).
//!   This, `…/panel` and `…/stop` work without the ear too: works' questions and results come over the windows of a
//!   computer that has no ear of its own.
//!
//! The person who presses «Сказать» on this computer's panel, or opens its settings, is who speaks into its microphone
//! from then on (decision 3): their talk and their memory. Nobody — the household's voice.

use std::sync::Arc;

use axum::routing::{get, post};
use axum::Router;
use serde::Serialize;
use serde_json::Value;

use super::{State, View, VoiceChannel};
use crate::core::events::{EventBus, GatewayEvent};
use crate::core::identity::permissions::{STATION_MODE, STATION_SAY, STATION_VIEW};
use crate::core::identity::PrincipalKind;
use crate::ear::port::{Access, Canceller, Echo};
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses, Zone};
use crate::settings::definitions::{
    talk_key, EchoCheck, KeyActivation, TalkVoice, LONE_TALK_KEYS, TALK_KEY, TALK_VOICE,
};
use crate::settings::SettingsService;
use crate::skills::SkillsService;

/// The gateway's voice channel, when its app gave it an ear.
#[derive(Clone, Default)]
pub struct VoiceHandle(pub Option<Arc<VoiceChannel>>);

crate::route_needs!(VoiceHandle, Arc<SettingsService>, EventBus, Arc<SkillsService>);

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/talk/voice", get(view).put(set))
        .route("/api/v1/talk/voice/press", post(press))
        .route("/api/v1/talk/voice/release", post(release))
        .route("/api/v1/talk/voice/stop", post(stop))
        .route("/api/v1/talk/voice/hush", post(hush))
        .route("/api/v1/talk/voice/check", post(check))
        .route("/api/v1/talk/voice/chime", post(chime))
        .route("/api/v1/talk/voice/panel", post(panel))
        .route("/api/v1/talk/voice/strip", post(strip))
        .route("/api/v1/talk/voice/timers/stop", post(stop_timers))
        .route("/api/v1/talk/voice/session", post(session_begin).put(session_mute).delete(session_end))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceView {
    /// The gateway has the computer's ear (the app's port).
    pub port: bool,
    /// This panel is on this computer: the ear and the voice are the app's, the panel only shows.
    pub here: bool,
    pub state: View,
    pub key: String,
    /// Another program holds the key: another one is chosen.
    pub key_taken: bool,
    /// The app hears the key in every program, this computer's panel windows too: they leave it to the app.
    pub key_everywhere: bool,
    /// A modifier alone is heard in other programs only with Accessibility (macOS), and it is not allowed yet.
    pub key_needs_access: bool,
    /// The second key that works now beside it: ⌥Space, until a key is chosen and while the lone one is not heard.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_spare: Option<&'static str>,
    pub sounds: bool,
    /// The talk's sounds' loudness, in percent.
    pub sound_volume: u8,
    /// «Метки в звонке» (docs/plans/call-sounds.md): a call's turns are marked with a soft sound.
    pub marks: bool,
    /// The marks' loudness, in percent.
    pub marks_volume: u8,
    pub barge_in: bool,
    pub strip: bool,
    pub word: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub echo: Option<EchoCheck>,
    /// The computer's own sound is taken out of the capture, by the system or by the app.
    pub cancels_echo: bool,
    /// The app's own canceller, where it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canceller: Option<CancellerView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access: Option<Access>,
    /// Another program holds the microphone: a call.
    pub busy: bool,
    /// An activator app stands on this computer: «Слушать слово» can be switched on.
    pub word_app: bool,
    /// How the key drives a thought.
    pub activation: KeyActivation,
    /// A thought the key does not hold ends when the person is done.
    pub auto_end: bool,
    /// This computer's microphones by name, as the port lists them; empty without an ear.
    pub inputs: Vec<String>,
    /// The microphone chosen to listen with; none — the system's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    /// This computer's speakers and headphones by name, as the port lists them; empty without an ear.
    pub outputs: Vec<String>,
    /// The output chosen for the voice; none — the system's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// «Отвечать голосом» (docs/plans/continuous-talk.md, P1): off, the computer says nothing and shows it.
    pub aloud: bool,
    /// «Разговор после ответа» (docs/plans/continuous-talk-b.md, Б2): an answer begins «Разговор».
    pub after_answer: bool,
    /// «Новости шагов» (docs/plans/continuous-talk-b9.md, step 5): a work's news said outside «Разговор» too.
    pub step_news: bool,
    /// «Вопросы программ вслух».
    pub program_questions: bool,
    /// «Различать голоса» (docs/plans/voices-apart.md): others' words and a TV are kept out of tasks.
    pub voices: bool,
}

/// «Подавлять эхо» (docs/plans/echo-canceller.md): the app's canceller, for the microphones where the system has none.
#[derive(Debug, Serialize)]
pub struct CancellerView {
    pub on: bool,
    /// Off until switched on, and told as experimental.
    pub trial: bool,
    /// It is the one at work: the system does not cancel with this microphone.
    pub works: bool,
}

fn no_ear() -> ApiError {
    ApiError::conflict(crate::tr!(devices::this_gateway_has))
}

fn channel_of(handle: &VoiceHandle) -> Result<&Arc<VoiceChannel>, ApiError> {
    handle.0.as_ref().ok_or_else(no_ear)
}

/// A person signed in on this computer's panel is who speaks into its microphone from now on.
fn note_person(channel: &VoiceChannel, caller: &Caller) {
    if caller.zone != Zone::Local {
        return;
    }
    if let Some(principal) = caller.principal().filter(|principal| principal.kind == PrincipalKind::User) {
        channel.set_person(&principal.id, &principal.name);
    }
}

fn view_of(handle: &VoiceHandle, settings: &SettingsService, caller: &Caller) -> VoiceView {
    let voice: TalkVoice = settings.get(&TALK_VOICE, None).unwrap_or_default();
    let key = talk_key(settings);
    match &handle.0 {
        Some(channel) => VoiceView {
            port: true,
            here: caller.zone == Zone::Local,
            state: channel.view(),
            key,
            key_taken: channel.key_heard().taken,
            key_everywhere: channel.key_heard().everywhere,
            key_needs_access: channel.key_heard().needs_access,
            key_spare: channel.key_heard().spare,
            sounds: voice.sounds,
            sound_volume: voice.sound_volume,
            marks: voice.marks,
            marks_volume: voice.marks_volume,
            barge_in: voice.barge_in,
            strip: voice.strip,
            word: voice.word,
            echo: voice.echo,
            cancels_echo: channel.port().echo() != Echo::Nobody,
            canceller: channel.port().canceller().map(|canceller| CancellerView {
                on: canceller.on(voice.canceller),
                trial: canceller == Canceller::Trial,
                works: channel.port().echo() == Echo::Software,
            }),
            access: Some(channel.port().access()),
            busy: channel.port().mic_busy(),
            word_app: channel.word_app(),
            activation: voice.activation,
            auto_end: voice.auto_end,
            inputs: channel.port().inputs(),
            input: voice.input,
            outputs: channel.port().outputs(),
            output: voice.output,
            aloud: voice.aloud,
            after_answer: voice.after_answer,
            step_news: voice.step_news,
            program_questions: voice.program_questions,
            voices: voice.voices,
        },
        None => VoiceView {
            port: false,
            here: false,
            state: View { state: State::Quiet, ..View::default() },
            key,
            key_taken: false,
            key_everywhere: false,
            key_needs_access: false,
            key_spare: None,
            sounds: voice.sounds,
            sound_volume: voice.sound_volume,
            marks: voice.marks,
            marks_volume: voice.marks_volume,
            barge_in: voice.barge_in,
            strip: voice.strip,
            word: voice.word,
            echo: voice.echo,
            cancels_echo: false,
            canceller: None,
            access: None,
            busy: false,
            word_app: false,
            activation: voice.activation,
            auto_end: voice.auto_end,
            inputs: Vec::new(),
            input: voice.input,
            outputs: Vec::new(),
            output: voice.output,
            aloud: voice.aloud,
            after_answer: voice.after_answer,
            step_news: voice.step_news,
            program_questions: voice.program_questions,
            voices: voice.voices,
        },
    }
}

async fn view(
    Uses(handle): Uses<VoiceHandle>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
) -> ApiResult<VoiceView> {
    caller.permitted(STATION_VIEW)?;
    if let Some(channel) = &handle.0 {
        note_person(channel, &caller);
    }
    let mut view = view_of(&handle, &settings, &caller);
    if caller.zone != Zone::Local {
        // What is being said is for this computer's own panel and strip.
        view.state.heard = None;
        view.state.saying = None;
        view.state.shown = None;
    }
    Ok(ok(view))
}

/// What a key may be called: a modifier or more and a key, `+` between (`Alt+Space`, `Control+Alt+K`), or a right
/// modifier alone (`AltRight`).
pub fn valid_key(key: &str) -> bool {
    if LONE_TALK_KEYS.contains(&key) {
        return true;
    }
    let parts: Vec<&str> = key.split('+').map(str::trim).collect();
    let modifiers = ["Alt", "Option", "Control", "Ctrl", "Shift", "Command", "Cmd", "Super", "CommandOrControl"];
    parts.len() >= 2
        && parts.len() <= 4
        && parts[..parts.len() - 1].iter().all(|part| modifiers.contains(part))
        && parts.last().is_some_and(|last| {
            !last.is_empty() && !modifiers.contains(last) && last.chars().all(|c| c.is_ascii_alphanumeric())
        })
}

async fn set(
    Uses(handle): Uses<VoiceHandle>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<VoiceView> {
    caller.permitted(STATION_MODE)?;
    let mut voice: TalkVoice = settings.get(&TALK_VOICE, None).unwrap_or_default();
    let flag = |name: &str| body.get(name).and_then(Value::as_bool);
    if let Some(sounds) = flag("sounds") {
        voice.sounds = sounds;
    }
    if let Some(volume) = body.get("soundVolume").and_then(Value::as_u64) {
        voice.sound_volume = volume.min(100) as u8;
    }
    if let Some(marks) = flag("marks") {
        voice.marks = marks;
    }
    if let Some(volume) = body.get("marksVolume").and_then(Value::as_u64) {
        voice.marks_volume = volume.min(100) as u8;
    }
    if let Some(barge_in) = flag("bargeIn") {
        voice.barge_in = barge_in;
    }
    if let Some(strip) = flag("strip") {
        voice.strip = strip;
    }
    if let Some(word) = flag("word") {
        voice.word = word;
    }
    if let Some(auto_end) = flag("autoEnd") {
        voice.auto_end = auto_end;
    }
    if let Some(aloud) = flag("aloud") {
        voice.aloud = aloud;
    }
    if let Some(after_answer) = flag("afterAnswer") {
        voice.after_answer = after_answer;
    }
    if let Some(step_news) = flag("stepNews") {
        voice.step_news = step_news;
    }
    if let Some(program_questions) = flag("programQuestions") {
        voice.program_questions = program_questions;
    }
    if let Some(voices) = flag("voices") {
        voice.voices = voices;
    }
    let canceller_given = flag("canceller").is_some();
    if let Some(canceller) = flag("canceller") {
        voice.canceller = Some(canceller);
    }
    if let Some(activation) = body.get("activation") {
        voice.activation = serde_json::from_value(activation.clone())
            .map_err(|_| ApiError::bad_request(crate::tr!(devices::there_is_no_such)))?;
    }
    // The microphone: a name from the port's list, or null / "" for the system's.
    let input_given = body.get("input").is_some();
    if let Some(input) = body.get("input") {
        voice.input = input.as_str().map(str::trim).filter(|name| !name.is_empty()).map(str::to_string);
    }
    // The output: a name from the port's list, or null / "" for the system's.
    let output_given = body.get("output").is_some();
    if let Some(output) = body.get("output") {
        voice.output = output.as_str().map(str::trim).filter(|name| !name.is_empty()).map(str::to_string);
    }
    // The echo check told of the devices as they were.
    if input_given || output_given || canceller_given {
        voice.echo = None;
    }
    settings.set(&TALK_VOICE, &voice, caller.actor())?;
    if let Some(channel) = handle.0.as_ref() {
        if input_given {
            channel.port().set_input(voice.input.as_deref());
        }
        if output_given {
            channel.port().set_output(voice.output.as_deref());
        }
        if let Some(canceller) = channel.port().canceller().filter(|_| canceller_given) {
            channel.port().set_canceller(canceller.on(voice.canceller));
        }
    }
    if let Some(key) = body.get("key").and_then(Value::as_str).map(str::trim) {
        if !valid_key(key) {
            return Err(ApiError::bad_request(crate::tr!(devices::this_key_cannot)));
        }
        settings.set(&TALK_KEY, &key.to_string(), caller.actor())?;
        if let Some(channel) = &handle.0 {
            channel.key_changed(key);
        }
    }
    if let Some(channel) = &handle.0 {
        channel.settings_changed();
    }
    Ok(ok(view_of(&handle, &settings, &caller)))
}

/// The computer's microphone is opened from this computer only, with the panel's microphone right.
fn local_say<'a>(handle: &'a VoiceHandle, caller: &Caller) -> Result<&'a Arc<VoiceChannel>, ApiError> {
    caller.zone_at_least(Zone::Local)?;
    caller.permitted(STATION_SAY)?;
    let channel = channel_of(handle)?;
    note_person(channel, caller);
    Ok(channel)
}

#[derive(Debug, Serialize)]
pub struct Done {
    pub state: View,
}

async fn press(Uses(handle): Uses<VoiceHandle>, caller: Caller) -> ApiResult<Done> {
    let channel = local_say(&handle, &caller)?;
    channel.press();
    Ok(ok(Done { state: channel.view() }))
}

async fn release(Uses(handle): Uses<VoiceHandle>, caller: Caller, Body(body): Body<Value>) -> ApiResult<Done> {
    let channel = local_say(&handle, &caller)?;
    channel.release(body.get("heldMs").and_then(Value::as_u64).unwrap_or(0));
    Ok(ok(Done { state: channel.view() }))
}

async fn stop(Uses(handle): Uses<VoiceHandle>, caller: Caller) -> ApiResult<Done> {
    if handle.0.is_none() {
        // No ear: nothing to silence (the strip's page folds its pill itself).
        caller.zone_at_least(Zone::Local)?;
        caller.permitted(STATION_VIEW)?;
        return Ok(ok(Done { state: View::default() }));
    }
    let channel = local_say(&handle, &caller)?;
    channel.stop();
    Ok(ok(Done { state: channel.view() }))
}

/// The pill's «Хватит»: silence, the pill stays.
async fn hush(Uses(handle): Uses<VoiceHandle>, caller: Caller) -> ApiResult<Done> {
    let channel = local_say(&handle, &caller)?;
    channel.hush();
    Ok(ok(Done { state: channel.view() }))
}

/// How long a session's route waits for the channel to take it: the answer shows the session as it stands then.
const SETTLES: std::time::Duration = std::time::Duration::from_secs(1);

/// The channel's view once `settled` holds, or as it is after `SETTLES`: the channel takes a command on its own task.
async fn settled(channel: &VoiceChannel, settled: impl Fn(&View) -> bool) -> View {
    let mut watch = channel.watch();
    let wait = async {
        loop {
            if settled(&watch.borrow_and_update()) {
                return;
            }
            if watch.changed().await.is_err() {
                return;
            }
        }
    };
    let _ = tokio::time::timeout(SETTLES, wait).await;
    channel.view()
}

/// The call in the panel begins: the talk's own session on this computer.
async fn session_begin(Uses(handle): Uses<VoiceHandle>, caller: Caller) -> ApiResult<Done> {
    let channel = local_say(&handle, &caller)?;
    channel.session(super::TALK);
    // Begun, or refused with its problem said (no microphone, no hearing).
    let state = settled(channel, |view| {
        view.session.as_deref() == Some(super::TALK) || view.problem.is_some() || view.state == State::Speaking
    })
    .await;
    Ok(ok(Done { state }))
}

#[derive(Debug, serde::Deserialize)]
struct MuteInput {
    muted: bool,
}

/// The call's «Выключить микрофон»: the session's ear closes or opens again, the session stands.
async fn session_mute(
    Uses(handle): Uses<VoiceHandle>,
    caller: Caller,
    Body(input): Body<MuteInput>,
) -> ApiResult<Done> {
    let channel = local_say(&handle, &caller)?;
    if channel.view().session.is_none() {
        return Err(ApiError::conflict(crate::tr!(devices::no_talk_session)));
    }
    channel.mute_session(input.muted);
    let state = settled(channel, |view| view.muted == input.muted || view.session.is_none()).await;
    Ok(ok(Done { state }))
}

/// «Закончить разговор»: the session ends; what was already said goes on.
async fn session_end(Uses(handle): Uses<VoiceHandle>, caller: Caller) -> ApiResult<Done> {
    let channel = local_say(&handle, &caller)?;
    channel.end_session();
    let state = settled(channel, |view| view.session.is_none()).await;
    Ok(ok(Done { state }))
}

/// How many timers the pill's «Стоп» stopped.
#[derive(Debug, Serialize)]
pub struct Stopped {
    pub stopped: usize,
}

/// The pill's «Стоп» of a ringing timer: what rings on this computer stops, by whoever is at it.
async fn stop_timers(Uses(skills): Uses<Arc<SkillsService>>, caller: Caller) -> ApiResult<Stopped> {
    caller.zone_at_least(Zone::Local)?;
    caller.permitted(STATION_VIEW)?;
    let stopped = skills.timers.hush(super::DEVICE, caller.principal(), crate::utils::time::now_ms());
    Ok(ok(Stopped { stopped }))
}

async fn check(Uses(handle): Uses<VoiceHandle>, caller: Caller) -> ApiResult<super::Checked> {
    caller.zone_at_least(Zone::Local)?;
    caller.permitted(STATION_MODE)?;
    let channel = channel_of(&handle)?;
    let checked = channel.check().await.map_err(ApiError::conflict)?;
    Ok(ok(checked))
}

/// A short chime on the chosen speakers or headphones: the output is checked before any voice is there (owner, 19.12,
/// the step «Доступы»). True once it played to the end.
async fn chime(Uses(handle): Uses<VoiceHandle>, caller: Caller) -> ApiResult<Value> {
    caller.zone_at_least(Zone::Local)?;
    caller.permitted(STATION_MODE)?;
    let channel = channel_of(&handle)?;
    let played = channel.port().play(chime_samples(), CHIME_RATE).await;
    Ok(ok(serde_json::json!({ "played": played })))
}

const CHIME_RATE: u32 = 24_000;

/// Two soft notes, up a fifth, each fading out: about 0.6 s.
fn chime_samples() -> Vec<i16> {
    let note = |hz: f32, length: f32| {
        let count = (CHIME_RATE as f32 * length) as usize;
        (0..count).map(move |at| {
            let time = at as f32 / CHIME_RATE as f32;
            let rise = (time / 0.01).min(1.0);
            let fall = (-time * 7.0).exp();
            (2.0 * std::f32::consts::PI * hz * time).sin() * rise * fall * 0.35
        })
    };
    note(660.0, 0.25).chain(note(990.0, 0.4)).map(|value| (value * f32::from(i16::MAX)) as i16).collect()
}

/// Where the panel's window opens: at a work's card, where a tool's window stands, or as it was.
#[derive(Debug, Default, serde::Deserialize)]
struct OpenAt {
    #[serde(default)]
    work: Option<String>,
    #[serde(default)]
    place: Option<String>,
}

/// An id the pill passes on: trimmed, not empty, at most 64 characters.
fn id_of(given: Option<String>) -> Option<String> {
    given.map(|id| id.trim().to_string()).filter(|id| !id.is_empty() && id.len() <= 64)
}

async fn panel(
    Uses(handle): Uses<VoiceHandle>,
    Uses(events): Uses<EventBus>,
    caller: Caller,
    Body(at): Body<OpenAt>,
) -> ApiResult<Done> {
    caller.zone_at_least(Zone::Local)?;
    super::strip::bus().open_panel();
    if let Some(work) = id_of(at.work) {
        events.emit(GatewayEvent::TalkOpen { kind: "work".into(), id: work });
    } else if let Some(page) = id_of(at.place.clone()).filter(|place| place.starts_with("settings:")) {
        // A settings page: the panels go there as when a voice asked for it (`talk.place`).
        events.emit(GatewayEvent::TalkPlace { place: page, device: crate::channel::DEVICE.to_string() });
    } else if let Some(place) = id_of(at.place) {
        events.emit(GatewayEvent::TalkOpen { kind: "place".into(), id: place });
    }
    Ok(ok(Done { state: handle.0.as_ref().map(|channel| channel.view()).unwrap_or_default() }))
}

/// The strip's page: its pill's size and whether it shows anything; the app follows it.
async fn strip(caller: Caller, Body(fit): Body<super::strip::Fit>) -> ApiResult<super::strip::Fit> {
    caller.zone_at_least(Zone::Local)?;
    caller.permitted(STATION_VIEW)?;
    super::strip::bus().fit(fit);
    Ok(ok(fit.bounded()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_a_modifier_and_a_key_or_a_right_modifier_alone() {
        for key in ["Alt+Space", "Control+Alt+K", "CommandOrControl+Shift+1", "AltRight", "MetaRight", "ControlRight"] {
            assert!(valid_key(key), "{key}");
        }
        for key in ["Space", "Alt", "AltLeft", "ShiftRight", "Alt+", "Alt+Shift", "Alt+Пробел", "Alt+Space+X+Y+Z", ""]
        {
            assert!(!valid_key(key), "{key}");
        }
    }
    /// The chime is short, soft and ends quiet: no click at its end.
    #[test]
    fn the_chime_is_short_soft_and_fades() {
        let samples = chime_samples();
        let seconds = samples.len() as f32 / CHIME_RATE as f32;
        assert!((0.5..1.0).contains(&seconds), "{seconds}");
        let loudest = samples.iter().map(|sample| sample.unsigned_abs()).max().unwrap();
        assert!(loudest < i16::MAX as u16 / 2, "{loudest}");
        assert!(samples.last().unwrap().unsigned_abs() < 2_000);
    }
}
