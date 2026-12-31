//! A request is one thing asked of the household's voice — spoken after the wake word, typed, or said by the gateway
//! itself — from the first sound to the last word of the answer. Its steps say what happened, how long each took and
//! who did it: our models at home, the brain in the cloud, Yandex. The panel draws the trip as it goes and keeps
//! the history (src/requests); scenarios will start from finished requests and chain through `parent`.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::{Deserialize, Serialize};

/// What started it: the wake word, a typed text, our own speech nobody asked for (a reminder, the panel's «Сказать»).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RequestKind {
    Voice,
    Text,
    Say,
}

impl RequestKind {
    pub fn as_str(self) -> &'static str {
        match self {
            RequestKind::Voice => "voice",
            RequestKind::Text => "text",
            RequestKind::Say => "say",
        }
    }
}

/// The trip's steps, in their usual order: the ear listens and recognises, the brain thinks and looks things up,
/// the voice speaks; and what the station said of what our player started for it — playing, stopped, silent
/// (docs/plans/plugins.md, stage 5а): a note, not a phase the request goes through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RequestPhase {
    Listen,
    Recognize,
    Think,
    Tool,
    Speak,
    Play,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RequestStatus {
    Active,
    Answered,
    Silent,
    Cancelled,
    Failed,
}

impl RequestStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            RequestStatus::Active => "active",
            RequestStatus::Answered => "answered",
            RequestStatus::Silent => "silent",
            RequestStatus::Cancelled => "cancelled",
            RequestStatus::Failed => "failed",
        }
    }
}

/// Who did a step: at home (our models and skills), the cloud (a model outside the house), Yandex, a helper agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    Own,
    Cloud,
    Yandex,
    Agent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RequestStep {
    pub phase: RequestPhase,
    /// Milliseconds from the request's start.
    pub at: u64,
    /// How long it took; absent while it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<Place>,
    /// The model, the voice or the capability: «gigaam-v3», «claude-haiku-5-5», «Погода».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub what: Option<String>,
    /// The app that did this step: its phrase was heard, or the model called its tool (docs/plans/start-desk.md,
    /// «Поставить на стол?»: the panel offers that app's card). In the steps' JSON, so the journal keeps it as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// The device of the home that did it, by its id among the home's devices (`turbo:<entry>`), or `hub`: the scheme of
    /// the home shows the way of a phrase by it (docs/plans/home-scheme.md). None: a cloud, Yandex, or nobody told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
}

/// Who gives a step's work now, as the home's list knows it: a device of the home, or a cloud.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doer {
    pub by: Place,
    /// `turbo:<entry>`, or `hub`; none for a cloud.
    pub device: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestView {
    pub id: String,
    /// The station's tag, as its record names it.
    pub device: String,
    /// The station connection it came over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    pub kind: RequestKind,
    /// The panel's mode when it started: relay, gateway, own.
    pub mode: String,
    pub status: RequestStatus,
    /// The step it is in, while it goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<RequestPhase>,
    pub started_at: String,
    /// From the start to the end, once it ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ms: Option<u64>,
    /// What was asked: heard, typed, or said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The recognition so far, while it listens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partial: Option<String>,
    /// What was answered, as far as it is said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    /// What the voice said of the answer, apart from `answer` (the text a screen shows): a screen's answer says only
    /// its first part (docs: crates/duowave-brain/src/dialog/voice_part.rs). Not in the journal's table: the chat's
    /// line and the event log keep it. None — a station's, an older one's, or nothing said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    /// The answer's words are only said (core/private.rs): `answer` has the line kept for them. Not in the journal's
    /// table, whoever follows the request while it goes reads it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability: Option<String>,
    /// Who answered: our skill (own), the model, Yandex, nobody yet (unsupported).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executor: Option<String>,
    #[serde(default)]
    pub steps: Vec<RequestStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// A chain: the scenario or the request this one follows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// What the model spent on it (docs/plans/audio-interface.md, «Счёт токенов»): every round of its answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<RequestTokens>,
    /// Where the phrase came from (docs/plans/audio-interface.md, «Поля реплики»): what opened it — the wake word, the
    /// button, the answer to a question, a typed text — the character, who, the device, by voice or in text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<crate::core::origin::Origin>,
    /// How Thinking answered it (docs/plans/thinking.md, «The turn's line»): its line, once the turn ended; none for
    /// a request Thinking did not answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking: Option<serde_json::Value>,
    /// The request where Thinking thought this phrase when that is another gateway's (a Турбо's phrase thought on its
    /// hub): the ear keeps the whole trip here, and the panel folds that request into this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thought_in: Option<String>,
    /// The course it began (docs/plans/course-and-lessons.md): what it caused, works and model calls included, is
    /// in the event log under this id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course: Option<String>,
}

/// The model's spending on one request, every round of its answer summed: in, out, read from the cache, written to
/// it, the rounds, the model. Once the answer's deal is closed (src/router) — its seat, how it is paid (`key`, `plan`,
/// `local`) and its dollars at the day's price (docs/plans/router-and-works.md, «Устройство: пульт»).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestTokens {
    pub input: u64,
    pub output: u64,
    #[serde(default)]
    pub cache_read: u64,
    #[serde(default)]
    pub cache_write: u64,
    pub rounds: u32,
    pub model: String,
    /// The seat that asked; none — no deal closed yet (or a request older than the router).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seat: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub billing: Option<String>,
    /// Millionths of a dollar of its deals with a price; none — no price known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usd_micro: Option<u64>,
}

/// What a session gives to start following a request; the service adds the id, the mode and the time.
#[derive(Debug, Clone)]
pub struct RequestStart {
    pub device: String,
    pub session: Option<String>,
    pub kind: RequestKind,
    pub text: Option<String>,
    pub parent: Option<String>,
}

/// Where sessions start requests (the service, with the mode filled in).
pub trait RequestStarter: Send + Sync {
    fn begin(&self, start: RequestStart) -> Arc<RequestHandle>;
}

/// A device's request offered to the Thinking that answers its phrase (docs/plans/thinking.md, «The station behind
/// the door»): the station opens the journal's request when it hears; the brain, asked to begin one on that device,
/// goes on in it — one request per phrase, as the station's own chain keeps it.
#[derive(Default)]
pub struct RequestOffers(Mutex<std::collections::HashMap<String, Arc<RequestHandle>>>);

impl RequestOffers {
    fn lock(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<String, Arc<RequestHandle>>> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn offer(&self, device: &str, request: Arc<RequestHandle>) {
        self.lock().insert(device.to_string(), request);
    }

    /// The request offered on the device, taken once, while it goes on: one nobody took is ended by the station,
    /// and is nobody's then.
    pub fn take(&self, device: &str) -> Option<Arc<RequestHandle>> {
        self.lock().remove(device).filter(|request| request.active())
    }
}

/// A request with Thinking's line, as the journal keeps it: when it started, on which device, the line.
#[derive(Debug, Clone, PartialEq)]
pub struct LineRow {
    pub id: String,
    pub device: String,
    /// When it started, ms since the epoch.
    pub at: u64,
    pub line: serde_json::Value,
}

/// Where Thinking's lines go and come back from (docs/plans/thinking.md, «The turn's line»): the journal's.
pub trait RequestLines: Send + Sync {
    /// The line of a request that ended: written onto it, or written again (what came next).
    fn line(&self, request: &str, line: &serde_json::Value);
    /// The lines of the requests started since `since_ms` (on `device` alone, when given), oldest first, at most `limit`.
    fn lines(&self, since_ms: u64, device: Option<&str>, limit: usize) -> Vec<LineRow>;
}

/// Long texts are cut: the journal keeps what was said, not a novel the model wrote.
const MAX_TEXT: usize = 2000;

fn clip(text: &str) -> String {
    if text.chars().count() > MAX_TEXT {
        let mut cut: String = text.chars().take(MAX_TEXT - 1).collect();
        cut.push('…');
        cut
    } else {
        text.to_string()
    }
}

/// The words of a request are what people said: whoever may not read the journal sees the trip without them.
pub fn without_words(view: &RequestView) -> RequestView {
    RequestView { text: None, partial: None, answer: None, voice: None, error: None, ..view.clone() }
}

pub trait RequestHooks: Send + Sync {
    /// Something changed: the service publishes it.
    fn changed(&self, handle: &RequestHandle);
    /// The request ended: once.
    fn ended(&self, handle: &RequestHandle);
    /// Who gives the work of a step that is done at home, `what` its model. None: not known.
    fn doer(&self, _phase: RequestPhase, _what: Option<&str>) -> Option<Doer> {
        None
    }
}

/// Whoever answers a request claims it by a token of its own (`new_owner`).
pub type Owner = u64;

static OWNERS: AtomicU64 = AtomicU64::new(1);

/// A token no other claimant has.
pub fn new_owner() -> Owner {
    OWNERS.fetch_add(1, Ordering::Relaxed)
}

/// Milliseconds since some origin; tests give their own.
pub type Clock = Arc<dyn Fn() -> f64 + Send + Sync>;

pub fn monotonic_clock() -> Clock {
    let origin = Instant::now();
    Arc::new(move || origin.elapsed().as_secs_f64() * 1000.0)
}

struct State {
    view: RequestView,
    owner: Option<Owner>,
    /// The line kept in place of the answer, whose words are only said (`private`).
    private: Option<String>,
}

/// One request as it goes. A new step ends the one before; the end closes the last. Whoever answers claims the
/// request (an answer, Yandex's relay): when the answer hands over to another, only the newer one may end it.
/// Everything after the end is ignored.
pub struct RequestHandle {
    state: Mutex<State>,
    hooks: Arc<dyn RequestHooks>,
    clock: Clock,
    origin: f64,
}

impl RequestHandle {
    pub fn new(view: RequestView, hooks: Arc<dyn RequestHooks>, clock: Clock) -> RequestHandle {
        let origin = clock();
        RequestHandle { state: Mutex::new(State { view, owner: None, private: None }), hooks, clock, origin }
    }

    pub fn id(&self) -> String {
        self.state.lock().unwrap().view.id.clone()
    }

    pub fn active(&self) -> bool {
        self.state.lock().unwrap().view.status == RequestStatus::Active
    }

    pub fn phase(&self) -> Option<RequestPhase> {
        self.state.lock().unwrap().view.phase
    }

    pub fn started_at(&self) -> String {
        self.state.lock().unwrap().view.started_at.clone()
    }

    pub fn snapshot(&self) -> RequestView {
        self.state.lock().unwrap().view.clone()
    }

    /// The recognition so far.
    pub fn partial(&self, text: &str) {
        self.change(|state, _| {
            if text.is_empty() || state.view.partial.as_deref() == Some(text) {
                return false;
            }
            state.view.partial = Some(clip(text));
            true
        });
    }

    /// A step begins and the one before ends; the same step again only says more about who does it.
    pub fn step(&self, phase: RequestPhase, by: Option<Place>, what: Option<&str>) {
        self.step_of(phase, by, what, None);
    }

    /// The same, done by an app: its phrase was heard or its tool runs. The same step again keeps the app.
    pub fn app_step(&self, phase: RequestPhase, by: Option<Place>, what: Option<&str>, app: &str) {
        self.step_of(phase, by, what, Some(app));
    }

    /// Who does a step at home. The sessions call `own` whatever is not Yandex's: which device of the home hears or speaks
    /// now, or that a cloud does it, the hub knows (`RequestHooks::doer`).
    fn done_by(&self, phase: RequestPhase, by: Option<Place>, what: Option<&str>) -> (Option<Place>, Option<String>) {
        match self.hooks.doer(phase, what).filter(|_| by == Some(Place::Own)) {
            Some(doer) => (Some(doer.by), doer.device),
            None => (by, None),
        }
    }

    fn step_of(&self, phase: RequestPhase, by: Option<Place>, what: Option<&str>, app: Option<&str>) {
        let (by, device) = self.done_by(phase, by, what);
        self.change(|state, elapsed| {
            let open = state.view.steps.last_mut().filter(|step| step.ms.is_none());
            match open {
                Some(open) if open.phase == phase => {
                    if by.is_some() {
                        open.by = by;
                        open.device = device;
                    }
                    if let Some(what) = what.filter(|w| !w.is_empty()) {
                        open.what = Some(what.to_string());
                    }
                    if let Some(app) = app {
                        open.app = Some(app.to_string());
                    }
                }
                _ => {
                    close_step(&mut state.view, elapsed);
                    state.view.steps.push(RequestStep {
                        phase,
                        at: elapsed,
                        ms: None,
                        by,
                        what: what.filter(|w| !w.is_empty()).map(str::to_string),
                        app: app.map(str::to_string),
                        device,
                    });
                }
            }
            state.view.phase = Some(phase);
            true
        });
    }

    /// A note of something that happened, without changing the step it is in: what the station said of the player
    /// («колонка начала играть»). It goes before the step still open, which stays the last.
    pub fn note(&self, phase: RequestPhase, by: Option<Place>, what: &str) {
        self.change(|state, elapsed| {
            note_step(&mut state.view, phase, by, what, elapsed);
            true
        });
    }

    /// The phrase was recognized before the request began (the panel's microphone, src/talk): the ear's step, done,
    /// with the time it took there.
    pub fn heard_before(&self, by: Place, what: Option<&str>, ms: u64) {
        let (by, device) = self.done_by(RequestPhase::Recognize, Some(by), what);
        self.change(|state, _| {
            // An ear that writes its own steps (the computer's voice channel) heard it in this request already.
            if state.view.steps.iter().any(|step| step.phase == RequestPhase::Recognize) {
                return false;
            }
            let step = RequestStep {
                phase: RequestPhase::Recognize,
                at: 0,
                ms: Some(ms),
                by,
                what: what.filter(|what| !what.is_empty()).map(|what| what.chars().take(200).collect()),
                app: None,
                device,
            };
            state.view.steps.insert(0, step);
            true
        });
    }

    /// What was asked: the recognition ends, the request waits for its executor.
    pub fn heard(&self, text: &str) {
        self.change(|state, elapsed| {
            close_step(&mut state.view, elapsed);
            state.view.phase = None;
            state.view.partial = None;
            state.view.text = Some(clip(text));
            true
        });
    }

    /// Thinking thought it in another gateway's request (the hub of a Турбо): named here, the panel folds that one.
    pub fn thought_in(&self, request: &str) {
        self.change(|state, _| {
            if request.is_empty() || state.view.thought_in.as_deref() == Some(request) {
                return false;
            }
            state.view.thought_in = Some(request.to_string());
            true
        });
    }

    /// Where the router sent it: the capability and who serves it.
    pub fn routed(&self, capability: Option<&str>, executor: &str) {
        self.change(|state, _| {
            if let Some(capability) = capability {
                state.view.capability = Some(capability.to_string());
            }
            state.view.executor = Some(executor.to_string());
            true
        });
    }

    /// Where the phrase came from, once it is known (the station's wake word or not; the panel's button or text).
    pub fn set_origin(&self, origin: crate::core::origin::Origin) {
        self.change(|state, _| {
            if state.view.origin.as_ref() == Some(&origin) {
                return false;
            }
            state.view.origin = Some(origin);
            true
        });
    }

    /// The phrase's language as the hub took it (docs/plans/multilingual-speech.md, «The language of a phrase»): its
    /// origin keeps it, and the event log's `phrase` with it. Nothing before the origin is set.
    pub fn heard_in(&self, language: &str) {
        self.change(|state, _| match state.view.origin.as_mut() {
            Some(origin) if origin.language.as_deref() != Some(language) => {
                origin.language = Some(language.to_string());
                true
            }
            _ => false,
        });
    }

    /// One round of the model's answer: what it spent, summed into the request's tokens. The newest round's model names
    /// the request: the one that answered — the smart model once «Чутьё»'s `think` stopped the fast one, even when the
    /// fast one's round ended before the verdict came (the hand check of 11.12, finding 3).
    pub fn spent(&self, model: &str, usage: &crate::core::llm::LlmUsage) {
        self.change(|state, _| {
            let tokens = state.view.tokens.get_or_insert_with(RequestTokens::default);
            tokens.input += usage.input;
            tokens.output += usage.output;
            tokens.cache_read += usage.cache_read.unwrap_or(0);
            tokens.cache_write += usage.cache_write.unwrap_or(0);
            tokens.rounds += 1;
            if !model.is_empty() {
                tokens.model = model.to_string();
            }
            true
        });
    }

    /// The router's deal of the answer, once it is closed: its seat, how it is paid, its dollars. A second deal
    /// («Запасная» took over midway) adds its dollars; the seat and the way it is paid stay the first one's.
    pub fn dealt(&self, seat: &str, model: &str, billing: &str, usd_micro: Option<u64>) {
        self.change(|state, _| {
            let tokens = state.view.tokens.get_or_insert_with(RequestTokens::default);
            if tokens.model.is_empty() {
                tokens.model = model.to_string();
            }
            if tokens.seat.is_none() {
                tokens.seat = Some(seat.to_string());
                tokens.billing = Some(billing.to_string());
            }
            if let Some(usd) = usd_micro {
                tokens.usd_micro = Some(tokens.usd_micro.unwrap_or(0) + usd);
            }
            true
        });
    }

    /// The answer's words are only said (core/private.rs): from here on the trip keeps `instead` for them, so the
    /// journal, the event log and every screen that follows it do; what it kept of them already goes. Our own speech
    /// has the words as its text too.
    pub fn private(&self, instead: &str) {
        self.change(|state, _| {
            let line = clip(instead);
            if state.view.kind == RequestKind::Say {
                state.view.text = Some(line.clone());
            }
            if state.view.answer.is_some() {
                state.view.answer = Some(line.clone());
            }
            state.view.voice = None;
            state.view.private = true;
            state.private = Some(line);
            true
        });
    }

    /// What the voice has said of the answer so far (`RequestView::voice`); nothing of private words.
    pub fn voiced(&self, text: &str) {
        let trimmed = text.trim();
        self.change(|state, _| {
            if trimmed.is_empty() || state.private.is_some() || state.view.voice.as_deref() == Some(trimmed) {
                return false;
            }
            state.view.voice = Some(clip(trimmed));
            true
        });
    }

    /// The answer's text as far as it is said; of private words, the line kept for them.
    pub fn answered(&self, text: &str) {
        let trimmed = text.trim();
        self.change(|state, _| {
            if trimmed.is_empty() {
                return false;
            }
            let kept = state.private.clone().unwrap_or_else(|| clip(trimmed));
            if state.view.answer.as_ref() == Some(&kept) {
                return false;
            }
            state.view.answer = Some(kept);
            true
        });
    }

    /// Whoever answers now; only it may end the request from here on.
    pub fn claim(&self, owner: Owner) {
        let mut state = self.state.lock().unwrap();
        if state.view.status == RequestStatus::Active {
            state.owner = Some(owner);
        }
    }

    /// The end by one that never claimed it (Thinking, in a request a station opened and offered it): it ends unless
    /// another claimed it, who ends it then (the station, once its answer is spoken).
    pub fn finish_unclaimed(&self, status: RequestStatus, error: Option<&str>) {
        self.finish(status, error, Some(new_owner()));
    }

    /// The end: by its last claimant, or by anyone when nobody claimed it or no owner is named (a disconnect).
    pub fn finish(&self, status: RequestStatus, error: Option<&str>, owner: Option<Owner>) {
        let ended = {
            let mut state = self.state.lock().unwrap();
            if state.view.status != RequestStatus::Active || status == RequestStatus::Active {
                return;
            }
            if let (Some(owner), Some(claimant)) = (owner, state.owner) {
                if owner != claimant {
                    return;
                }
            }
            let elapsed = self.elapsed();
            close_step(&mut state.view, elapsed);
            state.view.status = status;
            state.view.phase = None;
            state.view.partial = None;
            state.view.ms = Some(elapsed);
            if let Some(error) = error {
                state.view.error = Some(error.chars().take(300).collect());
            }
            true
        };
        if ended {
            self.hooks.changed(self);
            self.hooks.ended(self);
        }
    }

    fn change(&self, apply: impl FnOnce(&mut State, u64) -> bool) {
        let changed = {
            let mut state = self.state.lock().unwrap();
            if state.view.status != RequestStatus::Active {
                return;
            }
            let elapsed = self.elapsed();
            apply(&mut state, elapsed)
        };
        if changed {
            self.hooks.changed(self);
        }
    }

    fn elapsed(&self) -> u64 {
        ((self.clock)() - self.origin).round().max(0.0) as u64
    }
}

/// A finished step at `elapsed`, before the step still open.
pub fn note_step(view: &mut RequestView, phase: RequestPhase, by: Option<Place>, what: &str, elapsed: u64) {
    let what = Some(what.chars().take(200).collect());
    let step = RequestStep { phase, at: elapsed, ms: Some(0), by, what, app: None, device: None };
    let open = view.steps.last().is_some_and(|step| step.ms.is_none());
    let at = if open { view.steps.len() - 1 } else { view.steps.len() };
    view.steps.insert(at, step);
}

fn close_step(view: &mut RequestView, elapsed: u64) {
    if let Some(open) = view.steps.last_mut().filter(|step| step.ms.is_none()) {
        open.ms = Some(elapsed.saturating_sub(open.at));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[derive(Default)]
    struct Hooks {
        changes: Mutex<Vec<RequestView>>,
        ended: AtomicUsize,
        doers: Mutex<Vec<(RequestPhase, Doer)>>,
    }

    impl RequestHooks for Hooks {
        fn doer(&self, phase: RequestPhase, _what: Option<&str>) -> Option<Doer> {
            self.doers.lock().unwrap().iter().find(|(known, _)| *known == phase).map(|(_, doer)| doer.clone())
        }
        fn changed(&self, handle: &RequestHandle) {
            self.changes.lock().unwrap().push(handle.snapshot());
        }
        fn ended(&self, _handle: &RequestHandle) {
            self.ended.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct Trip {
        handle: RequestHandle,
        hooks: Arc<Hooks>,
        now: Arc<Mutex<f64>>,
    }

    impl Trip {
        fn at(&self, ms: f64) {
            *self.now.lock().unwrap() = ms;
        }
    }

    fn trip(text: Option<&str>) -> Trip {
        let now = Arc::new(Mutex::new(0.0));
        let clock_now = now.clone();
        let hooks = Arc::new(Hooks::default());
        let view = RequestView {
            id: "r1".into(),
            device: "kitchen".into(),
            session: None,
            kind: RequestKind::Voice,
            mode: "gateway".into(),
            status: RequestStatus::Active,
            phase: None,
            started_at: "2026-11-05T12:00:00.000Z".into(),
            ms: None,
            text: text.map(str::to_string),
            partial: None,
            answer: None,
            voice: None,
            private: false,
            capability: None,
            executor: None,
            steps: vec![],
            error: None,
            parent: None,
            tokens: None,
            origin: None,
            thinking: None,
            thought_in: None,
            course: None,
        };
        let handle = RequestHandle::new(view, hooks.clone(), Arc::new(move || *clock_now.lock().unwrap()));
        Trip { handle, hooks, now }
    }

    fn step(phase: RequestPhase, at: u64, ms: Option<u64>, by: Option<Place>, what: Option<&str>) -> RequestStep {
        RequestStep { phase, at, ms, by, what: what.map(str::to_string), app: None, device: None }
    }

    #[test]
    fn follows_the_trip_step_by_step() {
        let t = trip(None);
        t.handle.step(RequestPhase::Listen, Some(Place::Own), Some("gigaam-v3"));
        t.at(900.0);
        t.handle.partial("какая пого");
        t.handle.step(RequestPhase::Recognize, Some(Place::Own), Some("gigaam-v3"));
        t.at(1100.0);
        t.handle.heard("Какая погода?");
        t.handle.routed(Some("weather"), "own");
        t.handle.step(RequestPhase::Think, Some(Place::Own), Some("Погода"));
        t.at(1500.0);
        t.handle.step(RequestPhase::Speak, Some(Place::Own), Some("baya"));
        t.handle.answered("Плюс десять, ясно.");
        t.at(2700.0);
        t.handle.finish(RequestStatus::Answered, None, None);

        let view = t.handle.snapshot();
        assert_eq!(view.status, RequestStatus::Answered);
        assert_eq!(view.ms, Some(2700));
        assert_eq!(view.text.as_deref(), Some("Какая погода?"));
        assert_eq!(view.answer.as_deref(), Some("Плюс десять, ясно."));
        assert_eq!(view.capability.as_deref(), Some("weather"));
        assert_eq!(view.executor.as_deref(), Some("own"));
        assert_eq!(view.partial, None);
        assert_eq!(view.phase, None);
        assert_eq!(
            view.steps,
            vec![
                step(RequestPhase::Listen, 0, Some(900), Some(Place::Own), Some("gigaam-v3")),
                step(RequestPhase::Recognize, 900, Some(200), Some(Place::Own), Some("gigaam-v3")),
                step(RequestPhase::Think, 1100, Some(400), Some(Place::Own), Some("Погода")),
                step(RequestPhase::Speak, 1500, Some(1200), Some(Place::Own), Some("baya")),
            ]
        );
        assert_eq!(t.hooks.ended.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_step_at_home_says_which_device_of_the_home_did_it() {
        let t = trip(None);
        let mac = Doer { by: Place::Own, device: Some("turbo:mac".into()) };
        let cloud = Doer { by: Place::Cloud, device: None };
        *t.hooks.doers.lock().unwrap() =
            vec![(RequestPhase::Listen, mac.clone()), (RequestPhase::Think, mac), (RequestPhase::Speak, cloud)];
        t.handle.step(RequestPhase::Listen, Some(Place::Own), Some("gigaam-v3"));
        t.handle.step(RequestPhase::Think, Some(Place::Yandex), Some("Алиса"));
        t.handle.step(RequestPhase::Tool, Some(Place::Own), Some("weather"));
        t.handle.step(RequestPhase::Think, Some(Place::Own), Some("qwen3:14b"));
        // What the sessions call «own» is a cloud's here: whatever is not Yandex's was «own» to them.
        t.handle.step(RequestPhase::Speak, Some(Place::Own), Some("nova"));
        let said: Vec<_> =
            t.handle.snapshot().steps.into_iter().map(|step| (step.phase, step.by.unwrap(), step.device)).collect();
        let mac = || Some("turbo:mac".to_string());
        assert_eq!(
            said,
            [
                (RequestPhase::Listen, Place::Own, mac()),
                (RequestPhase::Think, Place::Yandex, None),
                (RequestPhase::Tool, Place::Own, None),
                (RequestPhase::Think, Place::Own, mac()),
                (RequestPhase::Speak, Place::Cloud, None),
            ]
        );
        // Nobody to ask: no device is named, as in an older journal.
        let t = trip(None);
        t.handle.step(RequestPhase::Speak, Some(Place::Own), Some("baya"));
        let own = serde_json::to_value(&t.handle.snapshot().steps[0]).unwrap();
        assert!(own.get("device").is_none(), "{own}");
        assert_eq!(serde_json::from_value::<RequestStep>(own).unwrap().device, None);
    }

    #[test]
    fn the_same_step_again_says_more_about_who_does_it() {
        let t = trip(None);
        t.handle.step(RequestPhase::Recognize, Some(Place::Own), None);
        t.handle.step(RequestPhase::Recognize, None, Some("gigaam-v3"));
        assert_eq!(
            t.handle.snapshot().steps,
            vec![step(RequestPhase::Recognize, 0, None, Some(Place::Own), Some("gigaam-v3"))]
        );
        assert_eq!(t.handle.phase(), Some(RequestPhase::Recognize));
    }

    #[test]
    fn names_the_app_that_did_the_step_and_keeps_it_in_the_journal_json() {
        let t = trip(Some("какой курс доллара"));
        // An app's phrase: the app first, then what the step is — the same step, the app stays.
        t.handle.app_step(RequestPhase::Think, Some(Place::Own), None, "currency");
        t.handle.step(RequestPhase::Think, Some(Place::Own), Some("Плагины"));
        let steps = t.handle.snapshot().steps;
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].app.as_deref(), Some("currency"));
        assert_eq!(steps[0].what.as_deref(), Some("Плагины"));
        // The journal keeps the steps as JSON: the app goes there and comes back; a step of no app says nothing of it.
        t.handle.step(RequestPhase::Speak, Some(Place::Own), Some("baya"));
        let json = serde_json::to_string(&t.handle.snapshot().steps).unwrap();
        assert!(json.contains(r#""app":"currency""#), "{json}");
        assert_eq!(json.matches("\"app\"").count(), 1, "{json}");
        let back: Vec<RequestStep> = serde_json::from_str(&json).unwrap();
        assert_eq!(back[0].app.as_deref(), Some("currency"));
        assert_eq!(back[1].app, None);
        // Steps written before the field read as they were.
        let old: Vec<RequestStep> =
            serde_json::from_str(r#"[{"phase":"think","at":0,"ms":5,"by":"own","what":"Погода"}]"#).unwrap();
        assert_eq!(old[0].app, None);
    }

    #[test]
    fn only_the_last_claimant_ends_it() {
        let t = trip(None);
        let (answer, relay) = (new_owner(), new_owner());
        t.handle.claim(answer);
        t.handle.claim(relay);
        t.handle.finish(RequestStatus::Cancelled, Some("handed to Yandex"), Some(answer));
        assert!(t.handle.active());
        t.handle.finish(RequestStatus::Answered, None, Some(relay));
        assert_eq!(t.handle.snapshot().status, RequestStatus::Answered);
    }

    #[test]
    fn ends_without_an_owner_named_whoever_claimed_it() {
        let t = trip(None);
        t.handle.claim(new_owner());
        t.handle.finish(RequestStatus::Cancelled, Some("disconnected"), None);
        let view = t.handle.snapshot();
        assert_eq!(view.status, RequestStatus::Cancelled);
        assert_eq!(view.error.as_deref(), Some("disconnected"));
    }

    #[test]
    fn changes_nothing_after_the_end_and_ends_once() {
        let t = trip(None);
        t.handle.finish(RequestStatus::Silent, None, None);
        let count = t.hooks.changes.lock().unwrap().len();
        t.handle.step(RequestPhase::Speak, None, None);
        t.handle.answered("поздно");
        t.handle.partial("поздно");
        t.handle.finish(RequestStatus::Failed, Some("late"), None);
        assert_eq!(t.hooks.changes.lock().unwrap().len(), count);
        assert_eq!(t.handle.snapshot().status, RequestStatus::Silent);
        assert_eq!(t.hooks.ended.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn the_answers_deal_gives_the_seat_and_the_dollars() {
        let t = trip(None);
        let usage = crate::core::llm::LlmUsage {
            input: 20,
            output: 40,
            cache_read: Some(160),
            cache_write: None,
            charged: None,
        };
        t.handle.spent("claude-haiku-5-5", &usage);
        t.handle.spent("claude-haiku-5-5", &usage);
        t.handle.dealt("fast", "claude-haiku-5-5", "key", Some(700));
        // «Запасная» took over midway: its dollars add up, the seat stays the one that asked.
        t.handle.dealt("backup", "deepseek-chat", "key", Some(8));
        // A deal without a price adds nothing.
        t.handle.dealt("backup", "own-model", "key", None);
        let tokens = t.handle.snapshot().tokens.unwrap();
        assert_eq!((tokens.input, tokens.output, tokens.cache_read, tokens.rounds), (40, 80, 320, 2));
        assert_eq!(tokens.model, "claude-haiku-5-5");
        assert_eq!(
            (tokens.seat.as_deref(), tokens.billing.as_deref(), tokens.usd_micro),
            (Some("fast"), Some("key"), Some(708))
        );
        let json = serde_json::to_value(&tokens).unwrap();
        assert_eq!((json["seat"].as_str(), json["usdMicro"].as_u64()), (Some("fast"), Some(708)));

        // No price known: no dollars, yet the seat; an old request's tokens read without them.
        let t = trip(None);
        t.handle.dealt("smart", "local-model", "local", None);
        let tokens = t.handle.snapshot().tokens.unwrap();
        assert_eq!(
            (tokens.seat.as_deref(), tokens.usd_micro, tokens.model.as_str()),
            (Some("smart"), None, "local-model")
        );
        let old: RequestTokens =
            serde_json::from_value(serde_json::json!({"input": 1, "output": 2, "rounds": 1, "model": "m"})).unwrap();
        assert_eq!((old.seat, old.usd_micro), (None, None));

        // After the end nothing changes.
        t.handle.finish(RequestStatus::Answered, None, None);
        t.handle.dealt("smart", "local-model", "local", Some(5));
        assert_eq!(t.handle.snapshot().tokens.unwrap().usd_micro, None);
    }

    /// The hand check of 11.12, finding 3: the fast model's round ended, «Чутьё» said `think`, the smart one answered —
    /// the request is the smart one's, its rounds summed.
    #[test]
    fn the_newest_rounds_model_names_the_request() {
        let t = trip(None);
        let usage =
            crate::core::llm::LlmUsage { input: 10, output: 2, cache_read: None, cache_write: None, charged: None };
        t.handle.spent("fast-model", &usage);
        t.handle.spent("smart-model", &usage);
        let tokens = t.handle.snapshot().tokens.unwrap();
        assert_eq!((tokens.model.as_str(), tokens.rounds, tokens.input), ("smart-model", 2, 20));
    }

    #[test]
    fn cuts_a_novel_to_the_journal_size() {
        let t = trip(None);
        t.handle.answered(&"слово ".repeat(1000));
        assert_eq!(t.handle.snapshot().answer.unwrap().chars().count(), 2000);
    }

    /// Private words are only said: the trip keeps the line in their place, whatever was written of them before and
    /// whatever comes after, and tells each change with the line already in it.
    #[test]
    fn private_words_leave_the_trip_only_the_line_kept_for_them() {
        let t = trip(Some("прочитай от Анны"));
        t.handle.answered("Анна пишет: ключ под ковриком.");
        t.handle.voiced("Анна пишет:");
        t.handle.private("Ответ личный.");
        t.handle.voiced("Ключ под ковриком.");
        t.handle.answered("Анна пишет: ключ под ковриком. Это всё.");
        t.handle.finish(RequestStatus::Answered, None, None);
        let view = t.handle.snapshot();
        assert_eq!(view.answer.as_deref(), Some("Ответ личный."));
        assert_eq!(view.voice, None);
        assert_eq!(view.text.as_deref(), Some("прочитай от Анны"), "the person's own phrase is kept as every one");
        assert!(!format!("{view:?}").contains("ковриком"), "{view:?}");

        // Our own speech has the words as its text.
        let mut view = trip(Some("Анна пишет: ключ под ковриком.")).handle.snapshot();
        view.kind = RequestKind::Say;
        let said = RequestHandle::new(view, Arc::new(Hooks::default()), Arc::new(|| 0.0));
        said.private("Личное.");
        assert_eq!(said.snapshot().text.as_deref(), Some("Личное."));
        assert_eq!(said.snapshot().answer, None, "nothing was answered: nothing is written for it");
    }

    #[test]
    fn the_trip_without_the_words() {
        let t = trip(Some("Позвони маме"));
        t.handle.step(RequestPhase::Think, Some(Place::Cloud), Some("claude-haiku-5-5"));
        t.handle.answered("Звоню маме.");
        t.handle.finish(RequestStatus::Failed, Some("no SIP"), None);
        let bare = without_words(&t.handle.snapshot());
        assert_eq!(bare.text, None);
        assert_eq!(bare.answer, None);
        assert_eq!(bare.error, None);
        assert_eq!(
            bare.steps,
            vec![step(RequestPhase::Think, 0, Some(0), Some(Place::Cloud), Some("claude-haiku-5-5"))]
        );
        assert_eq!(t.handle.snapshot().text.as_deref(), Some("Позвони маме"));
    }

    /// An ear that writes its own steps (the computer's voice channel, 27.11) offers its trip to Thinking: Thinking's
    /// «heard before» does not add the ear's recognition a second time; Thinking on another gateway is named.
    #[test]
    fn an_ear_s_own_recognition_is_not_written_twice_and_thinking_elsewhere_is_named() {
        let t = trip(None);
        t.handle.step(RequestPhase::Listen, Some(Place::Own), None);
        t.handle.step(RequestPhase::Recognize, Some(Place::Own), None);
        t.handle.heard("который час");
        t.handle.heard_before(Place::Own, Some("gigaam-v3"), 400);
        let phases: Vec<RequestPhase> = t.handle.snapshot().steps.iter().map(|step| step.phase).collect();
        assert_eq!(phases, vec![RequestPhase::Listen, RequestPhase::Recognize]);
        t.handle.thought_in("hub-7");
        assert_eq!(t.handle.snapshot().thought_in.as_deref(), Some("hub-7"));
        // A request Thinking opened itself still gets the ear's step it was given.
        let alone = trip(Some("который час"));
        alone.handle.heard_before(Place::Own, Some("gigaam-v3"), 400);
        assert_eq!(alone.handle.snapshot().steps[0].phase, RequestPhase::Recognize);
    }

    /// A station's request offered to Thinking: taken once while it goes on; Thinking's end leaves it to the station
    /// that claimed it, which ends it once its answer is spoken; nobody's claim — Thinking ends it.
    #[test]
    fn a_request_offered_to_thinking_is_taken_once_and_ended_by_the_station_that_claimed_it() {
        let offers = RequestOffers::default();
        let station = Arc::new(trip(Some("привет")).handle);
        let answer = new_owner();
        station.claim(answer);
        offers.offer("kitchen", station.clone());
        assert!(offers.take("bedroom").is_none(), "another device's phrase does not take it");
        let taken = offers.take("kitchen").expect("the brain goes on in the station's request");
        assert_eq!(taken.id(), station.id());
        assert!(offers.take("kitchen").is_none(), "taken once");
        taken.answered("Привет.");
        taken.finish_unclaimed(RequestStatus::Answered, None);
        assert!(station.active(), "the station's claim holds: it ends the request once it has spoken");
        station.finish(RequestStatus::Answered, None, Some(answer));
        assert!(!station.active());
        assert_eq!(station.snapshot().answer.as_deref(), Some("Привет."));
        // A request nobody claimed ends by Thinking; an ended one is not offered again.
        let alone = Arc::new(trip(None).handle);
        alone.finish_unclaimed(RequestStatus::Silent, None);
        assert_eq!(alone.snapshot().status, RequestStatus::Silent);
        offers.offer("kitchen", alone);
        assert!(offers.take("kitchen").is_none(), "an ended request is nobody's to go on in");
    }
}
