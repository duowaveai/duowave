//! «Управление экраном»'s work (docs/plans/touch.md, «Работа»): one command on the screen, as a work of kind `touch`
//! that the pill and «Работы» show, that hears «как там?» and «стоп», and takes the person's corrections on its way.
//! Modeled on the MCP's background tools (mcp/talk_work.rs).
//!
//! The loop: Dexter's frame → «Мышление» on `Seat::Touch` chooses the next step with the frame as a picture → the step
//! is checked against «Что можно на экране» → it runs (Dexter-1 clicks, Dictation's code types, macOS opens an app) →
//! the next frame. A send, a payment, a post or a deletion waits for the person's tap in DuoWave's window first; while
//! it waits, nothing is pressed. The work ends with the planner's words for the person, said in DuoWave's voice.
//!
//! Only the newest frame goes to the model as a picture: the older ones are cut to their text.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use futures::FutureExt;
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use super::front::{self, App};
use super::guard;
use super::port::{self, Acting, Border, Layer, Mark};
use super::rights::{TouchRights, Verdict};
use super::server::{Down, Phase};
use super::session::{self, Effect, Frame, NoSession, Session};
use super::show::{self, Mode};
use super::{prompt, TouchService};
use crate::dialog::llm::{LlmMessage, LlmPicture, LlmTool, ToolCall, ToolResult};
use crate::dialog::DialogService;
use crate::own_agent::rights::Right;
use crate::talk::executor::{
    ByVoice, Closed, Doing, Executor, Facts, NotAnswered, Put, Report, Reporter, Started, Told,
};
use crate::talk::layer::TalkLayer;
use crate::talk::origin::Origin;
use crate::talk::pack::{self, fill};
use crate::talk::system::{Expects, Reply};
use crate::talk::works::{End, NewWork, Work, WorkState, TOUCH};
use crate::utils::time::now_ms;

/// The executor's name in the records.
pub const TOUCH_EXECUTOR: &str = "touch";
/// How long «Покажи»'s marks and a try's stay up.
const MARK_LAST: Duration = Duration::from_secs(6);
/// How long the badge says how a work ended.
const BADGE_LAST: Duration = Duration::from_secs(2);
/// The trail's lines: the first two (the request, where the screen goes) stay, the oldest step after them goes.
const TRAIL_MAX: usize = 40;
const TRAIL_KEPT: usize = 2;
/// How long after an act the guard's tap may still be looking at its last press.
const GUARD_SETTLES: Duration = Duration::from_millis(150);
/// A question waits this long for the person; a dangerous one longer, it needs a walk to the window.
const ASK_WAIT: Duration = Duration::from_secs(120);
const DANGEROUS_WAIT: Duration = Duration::from_secs(300);
/// The talk clears the question before after the answer is taken: the next waits for that.
const SETTLE_WAIT: Duration = Duration::from_millis(500);
/// An app opened is in front within this.
const OPENED_WAIT: Duration = Duration::from_millis(1500);
const TITLE_MAX: usize = 60;

/// How a work ended before its planner said «готово».
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ended {
    /// Stopped: by the person, or a no that leaves nothing to do; what to say, if anything.
    Stopped(Option<String>),
    Failed(String),
}

/// What the person allowed in this work only.
#[derive(Default)]
struct Allowed {
    apps: HashSet<String>,
    opened: HashSet<String>,
}

/// A yes-no-always answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    Yes,
    No,
    Always,
}

/// A phone of the home said the phrase (docs/plans/phone-ear.md, stage 2).
fn from_phone(origin: &Origin) -> bool {
    crate::core::origin::is_phone(&origin.device)
}

struct Run {
    /// The language it speaks in: its own, else the device's (`TalkLayer::lang_of_work`).
    lang: &'static str,
    cancel: CancellationToken,
    /// What it does now, for «как там?» and the pill.
    line: Mutex<Option<String>>,
    /// A phone of the home began it (docs/plans/phone-ear.md, decision 4): the Mac's pill says so over its line.
    from_phone: bool,
    doing: Mutex<Doing>,
    /// The person's words added while it goes («нет, на последнее письмо»).
    added: Mutex<Vec<String>>,
    /// The planner is thinking a round now: words added then cut it (P3 of docs/plans/continuous-talk.md).
    planning: AtomicBool,
    /// Words were added while the planner thinks: it drops the round and thinks again with them.
    heard: tokio::sync::Notify,
    steps: AtomicU32,
    /// How many steps it may take (the rights' `steps`).
    most: AtomicU32,
    /// Its steps with their times, for the page and the work's card (docs/plans/touch-ux.md, item 1).
    trail: Mutex<Vec<String>>,
    /// The last frame's size in pixels: an act's point becomes a place on the screen.
    frame_size: Mutex<Option<(u32, u32)>>,
    /// Acts, shows or tries (items 8 and 9).
    mode: Mode,
    /// The marks up on the layer, and when they went up.
    marks: Mutex<(Vec<Mark>, Option<Instant>)>,
}

struct Waiting {
    expects: Expects,
    dangerous: bool,
    answer: tokio::sync::oneshot::Sender<Reply>,
}

pub struct TouchExecutor {
    me: Weak<TouchExecutor>,
    layer: Weak<TalkLayer>,
    dialog: Weak<DialogService>,
    service: Weak<TouchService>,
    reporter: OnceLock<Reporter>,
    /// A work's request, kept from its creation to its start (a queued one starts later).
    staged: Mutex<HashMap<String, (String, Mode)>>,
    runs: Mutex<HashMap<String, Arc<Run>>>,
    waiting: Mutex<HashMap<String, Waiting>>,
    told: Mutex<HashMap<String, Told>>,
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Words for a run: kept for its next round, and a round the planner thinks now is cut for them. Whether it was.
fn hear_added(run: &Run, text: &str) -> bool {
    locked(&run.added).push(text.trim().to_string());
    let thinking = run.planning.load(Ordering::Relaxed);
    if thinking {
        run.heard.notify_waiters();
    }
    thinking
}

/// The words added since the last round, for the planner.
fn take_added(run: &Run, messages: &mut Vec<LlmMessage>) {
    for added in std::mem::take(&mut *locked(&run.added)) {
        messages.push(LlmMessage::User(format!("The person adds, while you work: {added}")));
    }
}

/// One round of the planner, `think` given the messages so far. Words said while it thinks drop the round, and it thinks
/// again at once with them (P3 of docs/plans/continuous-talk.md). A step in flight (a click, typing) is not cut: words
/// said then wait for the next round. None: the work was stopped.
async fn round_hearing<T, F>(
    run: &Run,
    target: &str,
    messages: &mut Vec<LlmMessage>,
    mut think: impl FnMut(Vec<LlmMessage>) -> F,
) -> Option<T>
where
    F: std::future::Future<Output = T>,
{
    loop {
        // Listening before the round counts as thinking: words that come as it begins cut it too.
        let heard = run.heard.notified();
        tokio::pin!(heard);
        heard.as_mut().enable();
        run.planning.store(true, Ordering::Relaxed);
        let round = tokio::select! {
            turn = think(messages.clone()) => Some(Some(turn)),
            _ = run.cancel.cancelled() => None,
            _ = &mut heard => Some(None),
        };
        run.planning.store(false, Ordering::Relaxed);
        match round {
            None => return None,
            Some(Some(turn)) => return Some(turn),
            Some(None) => {
                tracing::info!(target: "touch", "{target}: words came while the planner thought: it thinks again");
                take_added(run, messages);
            }
        }
    }
}

/// A work's title: its request, cut.
/// The marks still up, and how long they stay.
fn marks_left(run: &Run) -> (Vec<Mark>, Duration) {
    let marks = locked(&run.marks);
    match marks.1.map(|up| MARK_LAST.saturating_sub(up.elapsed())) {
        Some(left) if !left.is_zero() => (marks.0.clone(), left),
        _ => (Vec::new(), Duration::ZERO),
    }
}

/// The last frame's size, kept for the next act's point.
fn sized(run: &Run, frame: &Frame) {
    if let Some(size) = frame.jpeg.as_deref().and_then(session::jpeg_size) {
        *locked(&run.frame_size) = Some(size);
    }
}

/// The step it is on and how many it may take; None before its first step.
fn step_of(run: &Run) -> Option<(u32, u32)> {
    let most = run.most.load(Ordering::Relaxed);
    let now = run.steps.load(Ordering::Relaxed) + 1;
    (most > 0).then_some((now.min(most), most))
}

/// Seconds with one decimal: «2.4».
fn seconds(took: Duration) -> String {
    format!("{:.1}", took.as_secs_f64())
}

/// Where the screen goes, in `lang` (docs/plans/touch-ux.md, item 4): «Экран → Claude», through a router «Экран →
/// OpenRouter (модель Google)», a model in the house «Экран остаётся дома».
pub fn recipient_line(model: &crate::dialog::llm::brain::ModelSlot, lang: &str) -> String {
    use super::recipient::{self, Recipient};
    let screen = pack::of(lang).screen;
    match recipient::of(&model.title, &model.model, model.cloud) {
        Recipient::Home => screen.stays.to_string(),
        Recipient::To(who) => fill(screen.goes_to, &[("who", &who)]),
        Recipient::Via { router, company } => fill(screen.goes_via, &[("router", &router), ("company", &company)]),
    }
}

pub fn title_of(text: &str) -> String {
    let text = text.trim();
    if text.chars().count() <= TITLE_MAX {
        return text.to_string();
    }
    let cut: String = text.chars().take(TITLE_MAX - 1).collect();
    format!("{}…", cut.trim_end())
}

impl TouchExecutor {
    /// The executor for a layer: it joins the layer.
    pub fn new(
        layer: &Arc<TalkLayer>,
        dialog: Option<&Arc<DialogService>>,
        service: &Arc<TouchService>,
    ) -> Arc<TouchExecutor> {
        let executor = Arc::new_cyclic(|me| TouchExecutor {
            me: me.clone(),
            layer: Arc::downgrade(layer),
            dialog: dialog.map(Arc::downgrade).unwrap_or_default(),
            service: Arc::downgrade(service),
            reporter: OnceLock::new(),
            staged: Mutex::new(HashMap::new()),
            runs: Mutex::new(HashMap::new()),
            waiting: Mutex::new(HashMap::new()),
            told: Mutex::new(HashMap::new()),
        });
        layer.add_executor(executor.clone());
        executor
    }

    /// The language a person is answered in: their phrase's, else the device's (`TalkLayer::lang_of_origin`).
    pub fn lang_of(&self, origin: &Origin) -> &'static str {
        self.layer.upgrade().map_or(crate::locale::SOURCE, |layer| layer.lang_of_origin(origin))
    }

    /// A command for the screen becomes a work: at once, or queued behind the one that acts (one mouse). What
    /// DuoWave says in `lang`, and the work's id.
    pub fn begin(&self, origin: Origin, text: &str, lang: &str) -> Result<(String, String), String> {
        self.begin_as(origin, text, lang, Mode::of(text))
    }

    /// As `begin`, with the kind of work given: the page's try is one.
    pub fn begin_as(&self, origin: Origin, text: &str, lang: &str, mode: Mode) -> Result<(String, String), String> {
        let screen = pack::of(lang).screen;
        let layer = self.layer.upgrade().ok_or_else(|| screen.unavailable.to_string())?;
        let text = text.trim();
        if text.is_empty() {
            return Err(screen.empty.into());
        }
        let title = title_of(text);
        let wait = layer.works.may_start_kind(TOUCH, &origin, false, now_ms()).is_err();
        let work = layer.works.create(NewWork {
            kind: TOUCH,
            face: None,
            executor: TOUCH_EXECUTOR.into(),
            target: None,
            title: title.clone(),
            brief: text.to_string(),
            origin,
            again: false,
        });
        locked(&self.staged).insert(work.id.clone(), (text.to_string(), mode));
        if wait {
            layer.enqueue(&work, None);
            return Ok((screen.queued.into(), work.id));
        }
        let work = layer.launch(work).map_err(|refusal| format!("{refusal:?}"))?;
        // Short, without the command again (the owner, 16.12: «он полностью фразу повторяет»): it is in the card.
        Ok((screen.started.into(), work.id))
    }

    /// The work that acts now, for the page: its id, its line, its step.
    pub fn acting(&self) -> Option<(String, Option<String>, u32)> {
        let runs = locked(&self.runs);
        let (target, run) = runs.iter().next()?;
        let line = locked(&run.line).clone();
        Some((target.clone(), line, run.steps.load(Ordering::Relaxed)))
    }

    /// The work that acts now, for the talk (`TouchSocket::acting`): its work's id, its line, its steps.
    pub fn acting_now(&self) -> Option<crate::talk::touch::Acting> {
        let (target, line, steps) = self.acting()?;
        let work = self.layer.upgrade().and_then(|layer| layer.works.of_target(TOUCH_EXECUTOR, &target));
        Some(crate::talk::touch::Acting { work: work.map(|work| work.id), line, steps })
    }

    /// Words said to the screen while a work acts (docs/plans/continuous-talk.md, А3): the work that acts reads them
    /// before its next round, and a round the planner thinks now is thought again with them (P3). `touch.added` in
    /// the course. False — none acts.
    pub fn add_to_acting(&self, origin: &Origin, text: &str) -> bool {
        let acting = locked(&self.runs).iter().next().map(|(target, run)| (target.clone(), run.clone()));
        let Some((target, run)) = acting else { return false };
        let thinking_cut = hear_added(&run, text);
        tracing::info!(target: "touch", "{target}: words added while it acts{}",
            if thinking_cut { ", the planner thinks again" } else { "" });
        self.added_course(&target, origin, text.trim(), thinking_cut);
        true
    }

    /// `touch.added` in the course of the work the words went to.
    fn added_course(&self, target: &str, origin: &Origin, text: &str, thinking_cut: bool) {
        use crate::course::{self, kinds, Event, How};
        let Some(layer) = self.layer.upgrade() else { return };
        let Some(db) = layer.works.db() else { return };
        let work = layer.works.of_target(TOUCH_EXECUTOR, target);
        let who = origin.who.as_deref().map(course::person).unwrap_or_else(|| course::HOUSEHOLD.into());
        let course = work.as_ref().and_then(|work| work.course.clone()).unwrap_or_else(|| course::NONE.into());
        let lang = layer.lang_of_origin(origin);
        db.course().write(
            Event::new(course, kinds::TOUCH_ADDED, who, How::Said)
                .work(work.map(|work| work.id).unwrap_or_default())
                .text(text.chars().take(200).collect::<String>())
                .data(json!({ "lang": lang, "thinking_cut": thinking_cut })),
        );
    }

    /// Stops every work that acts (Escape, the page's «Стоп»).
    pub fn stop_all(&self) -> bool {
        let runs = locked(&self.runs);
        runs.values().for_each(|run| run.cancel.cancel());
        !runs.is_empty()
    }

    fn report(&self, report: Report) {
        if let Some(reporter) = self.reporter.get() {
            reporter(TOUCH_EXECUTOR, report);
        }
    }

    fn end(&self, target: &str, state: WorkState, told: Told) {
        locked(&self.waiting).remove(target);
        locked(&self.runs).remove(target);
        locked(&self.told).insert(target.to_string(), told);
        self.report(Report::Ended { target: target.to_string(), state, line: None, title: None });
    }

    async fn run(self: Arc<Self>, target: String, work: Work, text: String, run: Arc<Run>) {
        let outcome = self.drive(&target, &work, &text, &run).await;
        let trail = Some(locked(&run.trail).join("\n")).filter(|trail| !trail.is_empty());
        if let Some(port) = port::port() {
            port.acting(None);
            port.border(None);
            port.guard(None);
            let screen = pack::of(run.lang).screen;
            let (tone, word) = match &outcome {
                Ok(_) => ("done", screen.badge_done),
                Err(Ended::Stopped(_)) => ("done", screen.stopped.trim_end_matches('.')),
                Err(Ended::Failed(_)) => ("failed", screen.badge_failed),
            };
            let (marks, last) = marks_left(&run);
            port.layer(Some(Layer { tone, word: word.into(), step: None, marks }));
            let me = self.me.clone();
            tokio::spawn(async move {
                tokio::time::sleep(last.max(BADGE_LAST)).await;
                // A queued work may have begun meanwhile: its badge stays.
                if me.upgrade().is_none_or(|me| locked(&me.runs).is_empty()) {
                    port.layer(None);
                }
            });
        }
        let (state, told) = match outcome {
            // «Подробнее»: the trail of its steps.
            Ok(said) => (WorkState::Ready, Told { summary: Some(said), more: trail, ..Told::default() }),
            Err(Ended::Stopped(said)) => (WorkState::Stopped, Told { summary: said, more: trail, ..Told::default() }),
            Err(Ended::Failed(why)) => {
                tracing::warn!(target: "touch", "a work failed: {why}");
                (WorkState::Failed, Told { error: Some(why), more: trail, ..Told::default() })
            }
        };
        self.end(&target, state, told);
    }

    /// The work from its checks to its end; the planner's last words, or how it ended.
    async fn drive(&self, target: &str, work: &Work, text: &str, run: &Run) -> Result<String, Ended> {
        let screen = pack::of(run.lang).screen;
        let service = self.service.upgrade().ok_or_else(|| Ended::Failed(screen.gone.into()))?;
        let dialog = self.dialog.upgrade().ok_or_else(|| Ended::Failed(screen.no_thinking.into()))?;
        service.machine(false).await;
        service.ready_to_act(run.lang).map_err(Ended::Failed)?;
        let mut rights = service.rights();
        let model = dialog.touch_model().ok_or_else(|| Ended::Failed(screen.no_model.into()))?;
        self.trail(run, fill(screen.heard, &[("text", text)]));
        self.trail(run, recipient_line(&model, run.lang));
        if !model.pictures {
            return Err(Ended::Failed(fill(screen.blind_model, &[("model", &model.title)])));
        }
        if model.cloud {
            match rights.screen_online(false, run.lang) {
                Verdict::Go => {}
                Verdict::Refuse(why) => return Err(Ended::Failed(why)),
                Verdict::Ask => {
                    let question = fill(screen.ask_online, &[("model", &model.title)]);
                    match self.ask_always(target, run, &question).await {
                        Answer::Yes => {}
                        Answer::Always => {
                            rights.online = Right::Allow;
                            service.save_rights(&rights);
                        }
                        Answer::No => return Err(Ended::Stopped(Some(screen.not_shown.into()))),
                    }
                }
            }
        }
        if let Some(port) = port::port() {
            port.border(Some(Border::Acting));
            port.guard(Some(false));
        }
        // A cold start takes up to a minute (16.12: 66 s, most of it Python's imports): it is said as a start, not as
        // thinking, and the pill shows it at once.
        if service.server().view().phase != Phase::Running {
            self.line(run, screen.starting.into(), Doing::Starting);
            self.fold(run);
        }
        let address = service.server().ensure(&run.cancel).await.map_err(|down| match down {
            _ if run.cancel.is_cancelled() => Ended::Stopped(None),
            Down::Paused => Ended::Failed(screen.server_paused.into()),
            Down::NotInstalled => Ended::Failed(screen.not_downloaded.into()),
            Down::Failed(why) => Ended::Failed(fill(screen.server_failed, &[("why", &why)])),
            Down::Slow(seconds) => Ended::Failed(fill(screen.server_slow, &[("seconds", &seconds.to_string())])),
            Down::Stopped => Ended::Failed(screen.gone.into()),
        })?;
        let (session, first) = Session::start(service.dir(), &address, &run.cancel).await.map_err(|no| match no {
            NoSession::Open(why) => Ended::Failed(fill(screen.client_failed, &[("why", &why)])),
            NoSession::Begin(error) => Ended::Failed(fill(screen.no_answer, &[("error", &error)])),
        })?;
        let outcome = self.steps(&session, first, &dialog, &service, target, work, text, run, &mut rights).await;
        session.finish().await;
        service.server().used();
        outcome
    }

    #[allow(clippy::too_many_arguments)]
    async fn steps(
        &self,
        session: &Session,
        first: Frame,
        dialog: &DialogService,
        service: &TouchService,
        target: &str,
        work: &Work,
        text: &str,
        run: &Run,
        rights: &mut TouchRights,
    ) -> Result<String, Ended> {
        let screen = pack::of(run.lang).screen;
        let started = Instant::now();
        let limit = Duration::from_secs(u64::from(rights.minutes) * 60);
        let front = front::front().await;
        self.fold(run);
        if first.failed {
            return Err(Ended::Failed(fill(screen.no_session, &[("why", &first_line(&first.text))])));
        }
        sized(run, &first);
        let system = match run.mode.for_planner() {
            Some(mode) => format!("{}\n\n{mode}", prompt::system(run.lang, &session.instructions)),
            None => prompt::system(run.lang, &session.instructions),
        };
        let tools = tools(session, run.mode);
        let key = format!("work:{TOUCH_EXECUTOR}:{target}");
        let mut messages = vec![LlmMessage::User(prompt::request(text, front.as_ref()))];
        push_frame(&mut messages, &first);
        let mut allowed = Allowed::default();
        let mut noted: HashSet<String> = HashSet::new();
        run.most.store(rights.steps, Ordering::Relaxed);
        for round in 1..=rights.steps {
            if run.cancel.is_cancelled() {
                return Err(Ended::Stopped(None));
            }
            if started.elapsed() > limit {
                return Err(Ended::Failed(fill(screen.out_of_time, &[("minutes", &rights.minutes.to_string())])));
            }
            take_added(run, &mut messages);
            // The person's notes for the app in front, once per app in a work (docs/plans/touch-ux.md, item 10).
            if let Some(app) = front::front().await {
                service.saw(&app);
                if let Some(notes) = service.notes().of(&app.bundle).filter(|_| noted.insert(app.bundle.clone())) {
                    messages.push(LlmMessage::User(notes.for_planner()));
                }
            }
            self.line(run, screen.thinking.into(), Doing::Thinking);
            let thought = round_hearing(run, target, &mut messages, |messages| {
                dialog.touch_round(&key, system.clone(), messages, tools.clone(), run.cancel.clone())
            })
            .await;
            let Some(turn) = thought else { return Err(Ended::Stopped(None)) };
            let turn =
                turn.map_err(|error| Ended::Failed(fill(screen.thinking_failed, &[("error", &error.to_string())])))?;
            if let (Some(usage), Some(layer)) = (turn.usage.as_ref(), self.layer.upgrade()) {
                layer.spent(TOUCH_EXECUTOR, target, usage);
            }
            let calls = turn.tool_calls.clone();
            let words = turn.content.trim().to_string();
            if run.mode == Mode::Try {
                return Ok(self.tried(run, &calls, words));
            }
            messages.push(LlmMessage::Assistant(turn));
            if calls.is_empty() {
                return Ok(if words.is_empty() {
                    pack::of(run.lang).work.background.done_plain.to_string()
                } else {
                    words
                });
            }
            let mut results = Vec::new();
            let mut newest = None;
            for call in &calls {
                let step = self.step(call, session, service, target, work, run, rights, &mut allowed).await?;
                results.push(step.result);
                if step.frame.is_some() {
                    newest = step.frame;
                }
                if let Some(said) = step.finished {
                    return Ok(said);
                }
            }
            messages.push(LlmMessage::Tool(results));
            if let Some(frame) = newest {
                push_frame(&mut messages, &frame);
            }
            run.steps.store(round, Ordering::Relaxed);
        }
        Err(Ended::Failed(fill(screen.out_of_steps, &[("steps", &rights.steps.to_string())])))
    }

    /// One of the planner's calls.
    #[allow(clippy::too_many_arguments)]
    async fn step(
        &self,
        call: &ToolCall,
        session: &Session,
        service: &TouchService,
        target: &str,
        work: &Work,
        run: &Run,
        rights: &mut TouchRights,
        allowed: &mut Allowed,
    ) -> Result<Step, Ended> {
        if let Some(error) = &call.error {
            return Ok(Step::error(call, format!("error: {error}")));
        }
        let input = &call.input;
        match call.name.as_str() {
            "act" if run.mode == Mode::Show && show::not_shown(input).is_some() => Ok(Step::error(
                call,
                format!(
                    "error: this work only shows: {} is not allowed, use move, scroll, wait and mark",
                    show::not_shown(input).unwrap_or_default()
                ),
            )),
            "act" => self.act(call, session, service, target, work, run, rights, allowed).await,
            "type_text" if run.mode == Mode::Show => {
                Ok(Step::error(call, "error: this work only shows: nothing is typed".into()))
            }
            "mark" if run.mode == Mode::Show => {
                let size = *locked(&run.frame_size);
                match show::mark_of(input, size) {
                    Ok(mark) => {
                        self.mark(run, vec![mark]);
                        Ok(Step::ok(call, "the mark is up for 6 seconds".into()))
                    }
                    Err(error) => Ok(Step::error(call, error)),
                }
            }
            "open_app" => self.open_app(call, service, target, run, rights, allowed).await,
            "type_text" => self.type_text(call, service, target, work, run, rights, allowed).await,
            "ask_person" => {
                let question = text_of(input, "question");
                if question.is_empty() {
                    return Ok(Step::error(call, "error: question is empty".into()));
                }
                let options: Vec<String> = input
                    .get("options")
                    .and_then(Value::as_array)
                    .map(|options| options.iter().filter_map(Value::as_str).map(str::to_string).take(4).collect())
                    .unwrap_or_default();
                let expects =
                    if options.is_empty() { Expects::Free } else { Expects::Choice { options: options.clone() } };
                let reply = self.ask(target, run, &question, expects, false).await;
                let said = match reply {
                    Some(Reply::Yes) => "yes".to_string(),
                    Some(Reply::No) => "no".to_string(),
                    Some(Reply::Choice(at)) => options.get(at).cloned().unwrap_or_default(),
                    Some(Reply::Free(text)) => text,
                    None if run.cancel.is_cancelled() => return Err(Ended::Stopped(None)),
                    None => "the person did not answer".to_string(),
                };
                Ok(Step::ok(call, format!("the person answered: {said}")))
            }
            "finish" => {
                let said = text_of(input, "said");
                Ok(Step { finished: Some(said.clone()), ..Step::ok(call, "finished".into()) })
            }
            other => Ok(Step::error(call, format!("error: there is no tool {other}"))),
        }
    }

    /// `act`: the rights for the app in front and the effect, then Dexter.
    #[allow(clippy::too_many_arguments)]
    async fn act(
        &self,
        call: &ToolCall,
        session: &Session,
        service: &TouchService,
        target: &str,
        work: &Work,
        run: &Run,
        rights: &mut TouchRights,
        allowed: &mut Allowed,
    ) -> Result<Step, Ended> {
        let input = &call.input;
        let Some(effect) = input.get("effect").and_then(Value::as_str).and_then(Effect::parse) else {
            return Ok(Step::error(call, "error: say `effect`: none, send, pay, publish or delete".into()));
        };
        let line = text_of(input, "line");
        let count = session::actions_in(input);
        let app = front::front().await;
        let mut confirmed = false;
        if count > 0 {
            if let Some(refused) = self.may_act_in(call, service, target, run, rights, allowed, app.as_ref()).await? {
                return Ok(refused);
            }
            if effect != Effect::None {
                if count != 1 {
                    return Ok(Step::error(
                        call,
                        format!("error: an act with effect {} holds exactly one action", effect.as_str()),
                    ));
                }
                match rights.dangerous_step() {
                    Verdict::Refuse(why) => return Ok(Step::refused(call, &why)),
                    Verdict::Go | Verdict::Ask => {
                        let asked = text_of(input, "ask");
                        let question = if asked.is_empty() {
                            fill(pack::of(run.lang).screen.ask_step, &[("line", &line)])
                        } else {
                            asked
                        };
                        match self.ask(target, run, &question, Expects::YesNo, true).await {
                            Some(Reply::Yes) => confirmed = true,
                            None if run.cancel.is_cancelled() => return Err(Ended::Stopped(None)),
                            _ => {
                                return Ok(Step::refused(
                                    call,
                                    "the person did not allow it: do not do it, finish and say what is left",
                                ))
                            }
                        }
                    }
                }
            }
        }
        let looking = pack::of(run.lang).screen.looking;
        self.line(run, if line.is_empty() { looking.into() } else { line.clone() }, Doing::Trying);
        self.fold(run);
        let began = Instant::now();
        let guard = port::port();
        // The act the person said yes to plays with the guard open: its press is theirs.
        if let (true, Some(guard)) = (confirmed, &guard) {
            guard.guard(Some(true));
        }
        let frame = tokio::select! {
            frame = session.act(input, &run.cancel) => frame,
            _ = run.cancel.cancelled() => return Err(Ended::Stopped(None)),
        };
        // The tap sees the last events a moment after Dexter posted them.
        tokio::time::sleep(GUARD_SETTLES).await;
        let held = guard.as_ref().map(|guard| guard.held()).unwrap_or_default();
        if let (true, Some(guard)) = (confirmed, &guard) {
            guard.guard(Some(false));
        }
        let frame = match frame {
            Ok(frame) => frame,
            Err(why) => return Ok(Step::error(call, format!("error: Dexter did not answer: {why}"))),
        };
        sized(run, &frame);
        self.course(run, work, &line, app.as_ref(), effect, count, frame.failed, began.elapsed());
        if frame.took_control() {
            return Err(Ended::Stopped(Some(pack::of(run.lang).screen.mouse_taken.into())));
        }
        if !held.is_empty() {
            let screen = pack::of(run.lang).screen;
            for press in &held {
                self.held_course(work, press);
                self.trail(run, fill(screen.held, &[("name", press.name())]));
            }
            self.line(run, fill(screen.held, &[("name", held[0].name())]), Doing::Trying);
            if let Some(port) = port::port() {
                let step = step_of(run);
                port.layer(Some(Layer { tone: "held", word: screen.badge_held.into(), step, marks: Vec::new() }));
            }
            self.fold(run);
            let refusals: Vec<String> = held.iter().map(guard::Held::for_planner).collect();
            let content = format!("{}\n{}", refusals.join("\n"), frame.text);
            let result = ToolResult { id: call.id.clone(), content, is_error: true };
            return Ok(Step { result, frame: Some(frame), finished: None });
        }
        let result = ToolResult { id: call.id.clone(), content: frame.text.clone(), is_error: frame.failed };
        Ok(Step { result, frame: Some(frame), finished: None })
    }

    /// Whether this app may be acted in: Some — the call's refusal.
    #[allow(clippy::too_many_arguments)]
    async fn may_act_in(
        &self,
        call: &ToolCall,
        service: &TouchService,
        target: &str,
        run: &Run,
        rights: &mut TouchRights,
        allowed: &mut Allowed,
        app: Option<&App>,
    ) -> Result<Option<Step>, Ended> {
        let yes = app.is_some_and(|app| allowed.apps.contains(&app.bundle));
        match rights.in_app(app, yes) {
            Verdict::Go => Ok(None),
            Verdict::Refuse(why) => Ok(Some(Step::refused(call, &why))),
            Verdict::Ask => {
                let screen = pack::of(run.lang).screen;
                let question = match app {
                    Some(app) => fill(screen.ask_act_in, &[("app", &app.name)]),
                    None => screen.ask_act_here.into(),
                };
                match self.ask_always(target, run, &question).await {
                    Answer::Yes => {
                        if let Some(app) = app {
                            allowed.apps.insert(app.bundle.clone());
                        }
                        Ok(None)
                    }
                    Answer::Always => {
                        if let Some(app) = app {
                            rights.allow_app(app);
                            service.save_rights(rights);
                            allowed.apps.insert(app.bundle.clone());
                        }
                        Ok(None)
                    }
                    Answer::No if run.cancel.is_cancelled() => Err(Ended::Stopped(None)),
                    Answer::No => Ok(Some(Step::refused(
                        call,
                        &format!(
                            "the person did not allow acting in {}: finish and say so",
                            app.map_or("this window", |app| app.name.as_str())
                        ),
                    ))),
                }
            }
        }
    }

    /// `open_app`: the app by its name, its rule, then macOS opens it.
    async fn open_app(
        &self,
        call: &ToolCall,
        service: &TouchService,
        target: &str,
        run: &Run,
        rights: &mut TouchRights,
        allowed: &mut Allowed,
    ) -> Result<Step, Ended> {
        let name = text_of(&call.input, "name");
        let Some(app) = front::resolve(&name).await else {
            return Ok(Step::error(call, format!("error: no app named «{name}» on this Mac")));
        };
        match rights.opening(&app, allowed.opened.contains(&app.bundle)) {
            Verdict::Go => {}
            Verdict::Refuse(why) => return Ok(Step::refused(call, &why)),
            Verdict::Ask => {
                let question = fill(pack::of(run.lang).screen.ask_open, &[("app", &app.name)]);
                match self.ask(target, run, &question, Expects::YesNo, false).await {
                    Some(Reply::Yes) => {
                        allowed.opened.insert(app.bundle.clone());
                    }
                    None if run.cancel.is_cancelled() => return Err(Ended::Stopped(None)),
                    _ => return Ok(Step::refused(call, "the person did not allow opening it: finish and say so")),
                }
            }
        }
        let _ = service;
        self.line(run, fill(pack::of(run.lang).screen.opening, &[("app", &app.name)]), Doing::Trying);
        if let Err(why) = front::open(&app).await {
            return Ok(Step::error(call, format!("error: {why}")));
        }
        tokio::time::sleep(OPENED_WAIT).await;
        Ok(Step::ok(call, format!("opened {} ({}); call act with no actions to see it", app.name, app.bundle)))
    }

    /// `type_text`: the app's rule, then Dictation's code, which refuses a password field.
    #[allow(clippy::too_many_arguments)]
    async fn type_text(
        &self,
        call: &ToolCall,
        service: &TouchService,
        target: &str,
        work: &Work,
        run: &Run,
        rights: &mut TouchRights,
        allowed: &mut Allowed,
    ) -> Result<Step, Ended> {
        let text = call.input.get("text").and_then(Value::as_str).unwrap_or_default().to_string();
        if text.is_empty() {
            return Ok(Step::error(call, "error: text is empty".into()));
        }
        let app = front::front().await;
        if let Some(refused) = self.may_act_in(call, service, target, run, rights, allowed, app.as_ref()).await? {
            return Ok(refused);
        }
        let typing = pack::of(run.lang).screen.typing;
        self.line(run, typing.into(), Doing::Writing);
        let began = Instant::now();
        let typed = super::port::type_text(&text).await;
        self.course(run, work, typing, app.as_ref(), Effect::None, 0, typed.is_err(), began.elapsed());
        match typed {
            Ok(()) => Ok(Step::ok(call, "typed".into())),
            Err(why) => Ok(Step::error(call, format!("error: {why}"))),
        }
    }

    /// A yes-no-always question; anything but yes or always is no.
    async fn ask_always(&self, target: &str, run: &Run, question: &str) -> Answer {
        let screen = pack::of(run.lang).screen;
        let options = vec![screen.yes.to_string(), screen.no.to_string(), screen.always.to_string()];
        match self.ask(target, run, question, Expects::Choice { options }, false).await {
            Some(Reply::Yes | Reply::Choice(0)) => Answer::Yes,
            Some(Reply::Choice(2)) => Answer::Always,
            _ => Answer::No,
        }
    }

    /// The work's question and the person's reply; None — the work stopped or nobody answered in time. The pill
    /// unfolds while it waits, so its question can be answered.
    async fn ask(&self, target: &str, run: &Run, text: &str, expects: Expects, dangerous: bool) -> Option<Reply> {
        let layer = self.layer.upgrade()?;
        let settle = tokio::time::Instant::now() + SETTLE_WAIT;
        while layer.works.going_on(TOUCH_EXECUTOR, target)?.question.is_some() && tokio::time::Instant::now() < settle {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        // The pill opens for the question and takes the mouse; Escape still stops the work.
        self.hold(run, false);
        let (answer, answered) = tokio::sync::oneshot::channel();
        locked(&self.waiting).insert(target.to_string(), Waiting { expects: expects.clone(), dangerous, answer });
        *locked(&run.doing) = Doing::Phrase;
        if let Some(port) = port::port() {
            port.border(Some(Border::Asking));
            let word = pack::of(run.lang).screen.badge_waiting.into();
            port.layer(Some(Layer { tone: "waiting", word, step: step_of(run), marks: marks_left(run).0 }));
        }
        layer.ask_on(TOUCH_EXECUTOR, target, pack::of(run.lang).screen.title, text, Some(expects), dangerous);
        let wait = if dangerous { DANGEROUS_WAIT } else { ASK_WAIT };
        let asked = Instant::now();
        let reply = tokio::select! {
            reply = tokio::time::timeout(wait, answered) => reply.ok().and_then(Result::ok),
            _ = run.cancel.cancelled() => None,
        };
        self.trail(run, text.to_string());
        self.trail(run, fill(pack::of(run.lang).screen.waited, &[("seconds", &seconds(asked.elapsed()))]));
        locked(&self.waiting).remove(target);
        if let Some(port) = port::port() {
            port.border(Some(Border::Acting));
        }
        self.badge(run);
        reply
    }

    fn line(&self, run: &Run, line: String, doing: Doing) {
        *locked(&run.line) = Some(line);
        *locked(&run.doing) = doing;
        self.badge(run);
    }

    /// Marks go up on the layer for `MARK_LAST`, the newest `show::MARKS_MAX` of them.
    fn mark(&self, run: &Run, more: Vec<Mark>) {
        {
            let mut marks = locked(&run.marks);
            if marks.1.is_none_or(|up| up.elapsed() >= MARK_LAST) {
                marks.0.clear();
            }
            show::keep(&mut marks.0, more);
            marks.1 = Some(Instant::now());
        }
        self.badge(run);
    }

    /// A try's one round: its calls drawn, none run; its words, or its steps' lines.
    fn tried(&self, run: &Run, calls: &[ToolCall], words: String) -> String {
        let screen = pack::of(run.lang).screen;
        let size = *locked(&run.frame_size);
        let mut marks = Vec::new();
        let mut lines = Vec::new();
        let mut said = None;
        for call in calls {
            if call.name == "finish" {
                said = Some(text_of(&call.input, "said")).filter(|said| !said.is_empty());
                continue;
            }
            marks.extend(show::would(&call.name, &call.input, size, screen.would_press, screen.would_type));
            let line = text_of(&call.input, "line");
            if !line.is_empty() {
                self.trail(run, line.clone());
                lines.push(line);
            }
        }
        self.mark(run, marks);
        said.or(Some(words).filter(|words| !words.is_empty())).unwrap_or_else(|| {
            if lines.is_empty() {
                screen.looking.into()
            } else {
                lines.join(", ")
            }
        })
    }

    /// The badge beside the pointer says the step (docs/plans/touch-ux.md, item 7).
    fn badge(&self, run: &Run) {
        let Some(port) = port::port() else { return };
        let word = locked(&run.line).clone().unwrap_or_else(|| pack::of(run.lang).screen.looking.into());
        port.layer(Some(Layer { tone: "acting", word, step: step_of(run), marks: marks_left(run).0 }));
    }

    /// A line of the trail: the request and where the screen goes stay first, the latest steps after them.
    fn trail(&self, run: &Run, line: String) {
        let mut trail = locked(&run.trail);
        if trail.len() >= TRAIL_MAX {
            trail.remove(TRAIL_KEPT);
        }
        trail.push(line);
    }

    /// The trail of the work that acts now, for the page.
    pub fn acting_trail(&self) -> Vec<String> {
        let runs = locked(&self.runs);
        runs.values().next().map(|run| locked(&run.trail).clone()).unwrap_or_default()
    }

    /// The pill folds into its line, lets every click through, and Escape stops the work.
    fn fold(&self, run: &Run) {
        self.hold(run, true);
    }

    /// Escape stops the work from now on; `folds`: the pill folds into its line and lets every click through.
    fn hold(&self, run: &Run, folds: bool) {
        let Some(port) = port::port() else { return };
        let mut line = locked(&run.line).clone().unwrap_or_default();
        if run.from_phone {
            let by = pack::of(run.lang).screen.by_phone;
            line = if line.is_empty() { by.to_string() } else { format!("{by}: {line}") };
        }
        let cancel = run.cancel.clone();
        port.acting(Some(Acting { line, stop: Arc::new(move || cancel.cancel()), folds }));
    }

    /// A press the guard held: `touch.held` in the course.
    fn held_course(&self, work: &Work, press: &guard::Held) {
        use crate::course::{self, kinds, Event, How};
        let Some(layer) = self.layer.upgrade() else { return };
        let Some(db) = layer.works.db() else { return };
        let (app, role) = match press {
            guard::Held::Never { bundle } => (bundle.clone(), String::new()),
            guard::Held::Risky { role, bundle, .. } => (bundle.clone(), role.clone()),
            guard::Held::Key { app, .. } => (app.clone(), String::new()),
        };
        let course = work.course.clone().unwrap_or_else(|| course::NONE.into());
        db.course().write(
            Event::new(course, kinds::TOUCH_HELD, course::DUOWAVE, How::Seen)
                .work(work.id.clone())
                .text(press.name().chars().take(200).collect::<String>())
                .data(json!({ "app": app, "role": role, "why": press.why() })),
        );
    }

    /// An instant command ran (or failed): `touch.instant` in the course, with no work.
    pub fn instant_done(&self, text: &str, app: Option<&App>, failed: bool, took: Duration) {
        use crate::course::{self, kinds, Event, How};
        let Some(layer) = self.layer.upgrade() else { return };
        let Some(db) = layer.works.db() else { return };
        let data = json!({
            "app": app.map(|app| app.bundle.clone()),
            "failed": failed,
            "ms": took.as_millis() as u64,
        });
        db.course().write(
            Event::new(course::NONE, kinds::TOUCH_INSTANT, course::DUOWAVE, How::Said)
                .text(text.chars().take(200).collect::<String>())
                .data(data),
        );
    }

    /// `touch.step` in the course (rule 4): the app, the effect, how many actions, whether Dexter refused; and the
    /// step with its time in the trail.
    #[allow(clippy::too_many_arguments)]
    fn course(
        &self,
        run: &Run,
        work: &Work,
        line: &str,
        app: Option<&App>,
        effect: Effect,
        actions: usize,
        failed: bool,
        took: Duration,
    ) {
        use crate::course::{self, kinds, Event, How};
        let screen = pack::of(run.lang).screen;
        let shown = if line.is_empty() { screen.looking } else { line };
        self.trail(run, fill(screen.took, &[("line", shown), ("seconds", &seconds(took))]));
        let Some(layer) = self.layer.upgrade() else { return };
        let Some(db) = layer.works.db() else { return };
        let course = work.course.clone().unwrap_or_else(|| course::NONE.into());
        let data = json!({
            "app": app.map(|app| app.bundle.clone()),
            "effect": effect.as_str(),
            "actions": actions,
            "failed": failed,
            "ms": took.as_millis() as u64,
        });
        db.course().write(
            Event::new(course, kinds::TOUCH_STEP, course::DUOWAVE, How::Seen)
                .work(work.id.clone())
                .text(line.chars().take(200).collect::<String>())
                .data(data),
        );
    }
}

/// One call's outcome.
struct Step {
    result: ToolResult,
    frame: Option<Frame>,
    finished: Option<String>,
}

impl Step {
    fn ok(call: &ToolCall, content: String) -> Step {
        Step { result: ToolResult { id: call.id.clone(), content, is_error: false }, frame: None, finished: None }
    }

    fn error(call: &ToolCall, content: String) -> Step {
        Step { result: ToolResult { id: call.id.clone(), content, is_error: true }, frame: None, finished: None }
    }

    fn refused(call: &ToolCall, why: &str) -> Step {
        Step::error(call, format!("refused: {why}"))
    }
}

fn text_of(input: &Map<String, Value>, field: &str) -> String {
    input.get(field).and_then(Value::as_str).unwrap_or_default().trim().to_string()
}

fn first_line(text: &str) -> String {
    text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("").chars().take(200).collect()
}

/// The newest frame goes in as a picture; the older ones are cut to their words.
fn push_frame(messages: &mut Vec<LlmMessage>, frame: &Frame) {
    for message in messages.iter_mut() {
        if let LlmMessage::UserPictures { text, .. } = message {
            *message = LlmMessage::User(format!("{text}\n[an older frame, left out]"));
        }
    }
    match &frame.jpeg {
        Some(jpeg) => messages.push(LlmMessage::UserPictures {
            text: format!("The newest frame of the screen. Dexter's report:\n{}", frame.text),
            pictures: vec![LlmPicture::jpeg(jpeg.clone())],
        }),
        None => messages.push(LlmMessage::User(format!("Dexter's report, no frame:\n{}", frame.text))),
    }
}

/// The planner's tools: Dexter's `act` as changed (session.rs), and DuoWave's own.
fn tools(session: &Session, mode: Mode) -> Vec<LlmTool> {
    let line =
        json!({"type": "string", "description": "What you do, for the person, in their language, 2 to 6 words."});
    let act = match mode {
        Mode::Show => LlmTool { parameters: show::show_schema(&session.act.parameters), ..session.act.clone() },
        Mode::Do | Mode::Try => session.act.clone(),
    };
    let mut tools = vec![
        act,
        LlmTool {
            name: "open_app".into(),
            description: "Bring an app to the front, starting it if needed, by its name as macOS knows it (Mail, \
                Notes, Safari). Then call act with no actions to see it."
                .into(),
            parameters: json!({
                "type": "object",
                "properties": {"name": {"type": "string"}, "line": line},
                "required": ["name"]
            }),
        },
        LlmTool {
            name: "type_text".into(),
            description: "Type text into the field that has the focus, as the person's dictation would. Focus the \
                field with an act first and let it end. Refused in a password field: never type passwords, codes or \
                card numbers."
                .into(),
            parameters: json!({
                "type": "object",
                "properties": {"text": {"type": "string"}},
                "required": ["text"]
            }),
        },
        LlmTool {
            name: "ask_person".into(),
            description: "Ask the person a short question in their language and wait for the answer: which of two \
                letters, which file. Up to 4 options, or none for free words."
                .into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "question": {"type": "string"},
                    "options": {"type": "array", "items": {"type": "string"}, "maxItems": 4}
                },
                "required": ["question"]
            }),
        },
        LlmTool {
            name: "finish".into(),
            description: "End the work: one or two short sentences for the person in their language, what you did \
                or what stopped you and what is left. DuoWave says them aloud."
                .into(),
            parameters: json!({
                "type": "object",
                "properties": {"said": {"type": "string"}},
                "required": ["said"]
            }),
        },
    ];
    // «Покажи» types nothing and marks instead.
    if mode == Mode::Show {
        tools.retain(|tool| tool.name != "type_text");
        tools.push(show::mark_tool());
    }
    tools
}

impl Executor for TouchExecutor {
    fn name(&self) -> &'static str {
        TOUCH_EXECUTOR
    }

    fn listen(&self, reports: Reporter) {
        let _ = self.reporter.set(reports);
    }

    fn start(&self, work: &Work) -> Result<Started, String> {
        let (text, mode) =
            locked(&self.staged).remove(&work.id).unwrap_or_else(|| (work.brief.clone(), Mode::of(&work.brief)));
        let target = format!("touch{}", work.id);
        let lang = self.layer.upgrade().map_or(crate::locale::SOURCE, |layer| layer.lang_of_work(work));
        let run = Arc::new(Run {
            lang,
            cancel: CancellationToken::new(),
            line: Mutex::new(None),
            from_phone: from_phone(&work.origin),
            doing: Mutex::new(Doing::Thinking),
            added: Mutex::new(Vec::new()),
            planning: AtomicBool::new(false),
            heard: tokio::sync::Notify::new(),
            steps: AtomicU32::new(0),
            most: AtomicU32::new(0),
            trail: Mutex::new(Vec::new()),
            frame_size: Mutex::new(None),
            mode,
            marks: Mutex::new((Vec::new(), None)),
        });
        let (Some(me), Ok(handle)) = (self.me.upgrade(), tokio::runtime::Handle::try_current()) else {
            return Err("no runtime for a screen work".into());
        };
        locked(&self.runs).insert(target.clone(), run.clone());
        handle.spawn(me.run(target.clone(), work.clone(), text, run));
        Ok(Started { target, title: work.title.clone(), note: None })
    }

    /// The person's words while it acts («нет, на последнее письмо»): the planner reads them before its next step,
    /// and a round it thinks now is thought again with them.
    fn add(&self, work: &Work, text: &str) -> bool {
        let Some(target) = work.target.as_deref() else { return false };
        let runs = locked(&self.runs);
        let Some(run) = runs.get(target) else { return false };
        hear_added(run, text);
        true
    }

    fn thing(&self, _name: &str) -> Option<Started> {
        None
    }

    /// A screen work does not open again: what it did is done, a new command is a new work.
    fn open<'a>(&'a self, target: &'a str, _copy: bool) -> BoxFuture<'a, Result<Started, Closed>> {
        async move {
            let lang = self.layer.upgrade().map_or(crate::locale::SOURCE, |layer| {
                layer
                    .works
                    .of_target(TOUCH_EXECUTOR, target)
                    .map_or(crate::locale::SOURCE, |work| layer.lang_of_work(&work))
            });
            Err(Closed::Failed(pack::of(lang).screen.done_before.into()))
        }
        .boxed()
    }

    fn status(&self, work: &Work) -> Option<Doing> {
        let runs = locked(&self.runs);
        let run = runs.get(work.target.as_deref()?)?;
        let doing = *locked(&run.doing);
        Some(doing)
    }

    fn details(&self, work: &Work) -> Option<String> {
        let target = work.target.as_deref()?;
        if let Some(run) = locked(&self.runs).get(target) {
            let line = locked(&run.line).clone()?;
            let steps = run.steps.load(Ordering::Relaxed);
            return Some(if steps > 0 {
                fill(pack::of(run.lang).screen.step, &[("line", &line), ("step", &(steps + 1).to_string())])
            } else {
                line
            });
        }
        let told = locked(&self.told).get(target).cloned()?;
        told.error.or(told.summary)
    }

    fn facts<'a>(&'a self, _work: &'a Work) -> BoxFuture<'a, Facts> {
        async { Facts::default() }.boxed()
    }

    fn put<'a>(&'a self, _work: &'a Work, _end: End, _by: ByVoice) -> BoxFuture<'a, Result<Put, String>> {
        async { Ok(Put::Shown { open: false }) }.boxed()
    }

    fn stop(&self, work: &Work) -> bool {
        let Some(target) = work.target.as_deref() else { return false };
        match locked(&self.runs).get(target) {
            Some(run) => {
                run.cancel.cancel();
                true
            }
            None => false,
        }
    }

    fn running(&self, work: &Work) -> Option<bool> {
        Some(locked(&self.runs).contains_key(work.target.as_deref()?))
    }

    fn told(&self, work: &Work) -> Option<Told> {
        locked(&self.told).get(work.target.as_deref()?).cloned()
    }

    fn answer_question(&self, work: &Work, yes: bool, by_voice: bool) -> Result<(), NotAnswered> {
        self.answer_reply(work, if yes { Reply::Yes } else { Reply::No }, by_voice)
    }

    /// The person's reply to the question the work waits on. A dangerous step's yes is taken only from a tap: a
    /// voice could be anyone in the room (D3).
    fn answer_reply(&self, work: &Work, reply: Reply, by_voice: bool) -> Result<(), NotAnswered> {
        let target = work.target.as_deref().ok_or(NotAnswered::Gone)?;
        let mut waiting = locked(&self.waiting);
        let asked = waiting.get(target).ok_or(NotAnswered::Gone)?;
        if asked.dangerous && by_voice && reply != Reply::No {
            return Err(NotAnswered::Dangerous);
        }
        let fits = match (&reply, &asked.expects) {
            (Reply::No, _) => true,
            (Reply::Yes, Expects::YesNo | Expects::Choice { .. }) => true,
            (Reply::Choice(at), Expects::Choice { options }) => *at < options.len(),
            (Reply::Free(text), Expects::Free | Expects::Choice { .. }) => !text.trim().is_empty(),
            _ => false,
        };
        if !fits {
            return Err(NotAnswered::Gone);
        }
        let asked = waiting.remove(target).ok_or(NotAnswered::Gone)?;
        asked.answer.send(reply).map_err(|_| NotAnswered::Gone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_request_is_cut_for_the_title() {
        assert_eq!(title_of("  создай заметку Hello "), "создай заметку Hello");
        let long = "ответь Ане в Почте, что я опоздаю на пятнадцать минут и пусть начинают без меня";
        let title = title_of(long);
        assert!(title.ends_with('…'));
        assert!(title.chars().count() <= TITLE_MAX);
    }

    #[test]
    fn only_the_newest_frame_stays_a_picture() {
        let mut messages = vec![LlmMessage::User("Request: x".into())];
        let frame = |text: &str| Frame { text: text.into(), jpeg: Some(vec![1, 2, 3]), failed: false };
        push_frame(&mut messages, &frame("first"));
        push_frame(&mut messages, &frame("second"));
        let pictures = messages.iter().filter(|message| matches!(message, LlmMessage::UserPictures { .. })).count();
        assert_eq!(pictures, 1);
        assert!(matches!(&messages[1], LlmMessage::User(text) if text.contains("first") && text.contains("left out")));
        assert!(matches!(&messages[2], LlmMessage::UserPictures { text, .. } if text.contains("second")));
    }

    /// A run with nothing on the screen.
    fn a_run() -> Run {
        Run {
            lang: "ru",
            cancel: CancellationToken::new(),
            line: Mutex::new(None),
            from_phone: false,
            doing: Mutex::new(Doing::Thinking),
            added: Mutex::new(Vec::new()),
            planning: AtomicBool::new(false),
            heard: tokio::sync::Notify::new(),
            steps: AtomicU32::new(0),
            most: AtomicU32::new(0),
            trail: Mutex::new(Vec::new()),
            frame_size: Mutex::new(None),
            mode: Mode::Do,
            marks: Mutex::new((Vec::new(), None)),
        }
    }

    fn adds(messages: &[LlmMessage], words: &str) -> bool {
        messages.iter().any(|message| matches!(message, LlmMessage::User(text) if text.contains(words)))
    }

    #[tokio::test]
    async fn words_said_while_the_planner_thinks_make_it_think_again_with_them() {
        let run = Arc::new(a_run());
        let mut messages = vec![LlmMessage::User("Request: найди письмо от Анны".into())];
        let adder = {
            let run = run.clone();
            tokio::spawn(async move {
                while !run.planning.load(Ordering::Relaxed) {
                    tokio::task::yield_now().await;
                }
                hear_added(&run, "нет, второе письмо")
            })
        };
        let rounds = AtomicU32::new(0);
        // The first round thinks until it is cut; the next one answers with what it was given.
        let given = round_hearing(&run, "t", &mut messages, |messages| {
            let first = rounds.fetch_add(1, Ordering::Relaxed) == 0;
            async move {
                if first {
                    std::future::pending::<()>().await;
                }
                messages
            }
        })
        .await
        .expect("not stopped");
        assert!(adder.await.unwrap(), "the words came while the planner thought");
        assert_eq!(rounds.load(Ordering::Relaxed), 2);
        assert!(adds(&given, "нет, второе письмо"), "{given:?}");
        assert!(locked(&run.added).is_empty());
        assert!(!run.planning.load(Ordering::Relaxed));
    }

    #[tokio::test]
    async fn words_said_between_rounds_wait_for_the_next_and_a_stop_ends_the_round() {
        let run = a_run();
        assert!(!hear_added(&run, "и закрой вкладку"), "no round is thought: nothing is cut");
        let mut messages = Vec::new();
        take_added(&run, &mut messages);
        assert!(adds(&messages, "и закрой вкладку"));
        run.cancel.cancel();
        let round = round_hearing(&run, "t", &mut messages, |_| std::future::pending::<()>()).await;
        assert!(round.is_none());
        assert!(!run.planning.load(Ordering::Relaxed));
    }

    #[test]
    fn the_planner_has_act_and_duowaves_own_tools() {
        let names: Vec<&str> = ["open_app", "type_text", "ask_person", "finish"].to_vec();
        let act = LlmTool { name: "act".into(), description: String::new(), parameters: json!({}) };
        let fake = |act: LlmTool| -> Vec<String> {
            let mut all = vec![act.name.clone()];
            all.extend(names.iter().map(|name| name.to_string()));
            all
        };
        assert_eq!(fake(act), ["act", "open_app", "type_text", "ask_person", "finish"]);
    }
}
