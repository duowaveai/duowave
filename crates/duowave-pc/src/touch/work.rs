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
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use futures::FutureExt;
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use super::front::{self, App};
use super::guard;
use super::port::{self, Acting, Border, Count, Layer, Mark, Typed};
use super::rights::{TouchRights, Verdict};
use super::server::Down;
use super::session::{self, Effect, Frame, NoSession, Session};
use super::show::{self, Mode};
use super::{prompt, TouchService};
use crate::core::danger::Danger;
use crate::dialog::llm::{LlmMessage, LlmPicture, LlmTool, ToolCall, ToolResult};
use crate::dialog::DialogService;
use crate::own_agent::rights::Right;
use crate::talk::acts::ActBy;
use crate::talk::executor::{
    ByVoice, Closed, Doing, Executor, Facts, NotAnswered, Put, Report, Reporter, Started, Told,
};
use crate::talk::layer::TalkLayer;
use crate::talk::origin::Origin;
use crate::talk::pack::{self, fill};
use crate::talk::plans::{added_words, number_of, ADDED};
use crate::talk::system::{Expects, Reply};
use crate::talk::works::{End, NewWork, Work, WorkState, TOUCH};
use crate::utils::time::now_ms;

/// The executor's name in the records.
pub const TOUCH_EXECUTOR: &str = "touch";
/// How long «Покажи»'s marks and a try's stay up.
const MARK_LAST: Duration = Duration::from_secs(6);
/// How long the badge says how a work ended.
const BADGE_LAST: Duration = Duration::from_secs(2);
/// How long a held work's edge stays grey (the owner, 21.12): then only the island says «Пауза», up to the hold's end.
const GREY_FOR: Duration = Duration::from_secs(60);
/// The trail's lines: the first two (the request, where the screen goes) stay, the oldest step after them goes.
const TRAIL_MAX: usize = 40;
const TRAIL_KEPT: usize = 2;
/// To an act with an effect that came while the acts before it still played.
const TOO_EARLY: &str = "not played, and the person was not asked: an act with an effect plays alone, and the actions \
                         before it had not ended. Here is their news and the screen now. Once nothing plays, send it \
                         again if it is still right.\n";
/// How long after an act the guard's tap may still be looking at its last press.
const GUARD_SETTLES: Duration = Duration::from_millis(150);
/// A question waits this long for the person; a dangerous one longer, it needs a walk to the window.
const ASK_WAIT: Duration = Duration::from_secs(120);
const DANGEROUS_WAIT: Duration = Duration::from_secs(300);
/// The talk clears the question before after the answer is taken: the next waits for that.
const SETTLE_WAIT: Duration = Duration::from_millis(500);
/// An app opened is in front within this.
const OPENED_WAIT: Duration = Duration::from_millis(1500);

/// How a work ended before its planner said «готово».
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ended {
    /// Stopped by its planner — at the person's words, or a no that leaves nothing to do —; what to say, if anything.
    Stopped(Option<String>),
    /// Cut by a stop from outside its planner: the island's «Стоп», Escape twice, a switch (the run's `stop_by`), or an
    /// act of the talk layer, which writes its own (fix 27 of docs/plans/continuous-talk-b9-fixes.md).
    Cut,
    /// Held by the planner at the person's words (docs/plans/continuous-talk-b9.md, step 1): it goes on later from
    /// where it stopped; what it said.
    Held(Option<String>),
    /// The person took the mouse (ScreenWave, docs/plans/screenwave-look.md, decision 2): held as a «стоп» holds it —
    /// one pause, one state —, and «продолжай» or the island's «Продолжить» goes on from its next step.
    Taken,
    /// Dexter's session ended with no sign of the person's mouse (fix 24): held as the mouse holds it.
    SessionOver,
    /// It reached a limit of its rights, its acts or its minutes: why, in words. It fails, by the limit (fix 28).
    Limit(String),
    Failed(String),
}

/// What the person allowed in this work only: kept while it is held, so going on asks none of it again.
#[derive(Default)]
struct Allowed {
    apps: HashSet<String>,
    opened: HashSet<String>,
    /// The screen goes to the cloud model, said yes to once.
    online: bool,
}

/// The layer of a run: the badge's tone and words, and the island's command and work.
fn layer_of(run: &Run, tone: &'static str, word: String, count: Count, marks: Vec<Mark>) -> Layer {
    Layer { command: Some(run.command.clone()), work: Some(run.work.clone()), tone, word, count, marks, folded: false }
}

/// The limit of acts reached (fix 28 of docs/plans/continuous-talk-b9-fixes.md): the next act is not done, and the work
/// ends by the limit, in acts. Looks, plans and questions are free: the minutes limit bounds them.
fn out_of_acts(run: &Run) -> Option<Ended> {
    let most = run.most.load(Ordering::Relaxed);
    let most_words = most.to_string();
    let words = || fill(pack::of(run.lang).screen.out_of_steps, &[("acts", &most_words), ("steps", &most_words)]);
    (most > 0 && run.acts.load(Ordering::Relaxed) >= most).then(|| Ended::Limit(words()))
}

/// Why Dexter's session did not open, in the work's words. Cut while it opened, the work was stopped, it did not fail
/// (finding 47 of docs/plans/continuous-talk-b9-fixes.md: «Dexter не ответил: cancelled»).
fn no_session(no: NoSession, run: &Run) -> Ended {
    if run.cancel.is_cancelled() {
        return Ended::Cut;
    }
    let screen = pack::of(run.lang).screen;
    match no {
        NoSession::Open(why) => Ended::Failed(fill(screen.client_failed, &[("why", &why)])),
        NoSession::Begin(error) => Ended::Failed(fill(screen.no_answer, &[("error", &error)])),
    }
}

/// Who held a run: one pause, whoever made it (Б9, step 1; ScreenWave, docs/plans/screenwave-look.md, decision 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeldBy {
    /// A person's act through the talk layer (`Executor::pause`): the work is held there already.
    Person,
    /// The planner, at the person's words (its `stop`).
    Doer,
    /// The person took the mouse.
    Mouse,
    /// Dexter's session ended with no sign of the mouse.
    Session,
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
    /// Who cut it from outside its planner and the talk layer's acts (the island's «Стоп», Escape twice, a switch):
    /// its end writes the act by them (fix 27). Shared with the app's Escape (`hold`).
    stop_by: Arc<Mutex<Option<ActBy>>>,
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
    /// The person's words went into the planner's messages: after its round they are read (`Report::Read`, layer 3
    /// of docs/plans/continuous-talk-b9-fixes.md), and the work's next plan places them.
    read: AtomicBool,
    /// The planner's rounds, its runs' before a hold too: «как там?» says the step.
    steps: AtomicU32,
    /// The acts done (fix 28): an act that played actions, text typed, an app opened; its runs' before a hold too. The
    /// limit and the plan's reminder count them; looks are free.
    acts: AtomicU32,
    /// How many acts it may do (the rights' `steps`, its stored name).
    most: AtomicU32,
    /// Its steps with their times, for the page and the work's card (docs/plans/touch-ux.md, item 1).
    trail: Mutex<Vec<String>>,
    /// The last frame's size in pixels: an act's point becomes a place on the screen.
    frame_size: Mutex<Option<(u32, u32)>>,
    /// The newest screenshot, for the run's card at its end (docs/plans/show-in-chat.md, section 8). None: there was
    /// none, or a password could be on it.
    frame: Mutex<Option<Vec<u8>>>,
    /// The command as the person said it: the island's second line (ScreenWave, docs/plans/screenwave-look.md).
    command: String,
    /// The work's id: the island's «Шаги» opens its card.
    work: String,
    /// Acts, shows or tries (items 8 and 9).
    mode: Mode,
    /// The marks up on the layer, and when they went up.
    marks: Mutex<(Vec<Mark>, Option<Instant>)>,
    /// A person held it (`Executor::pause`, docs/plans/continuous-talk-b9.md, step 1): its end keeps what goes on with
    /// it, and the work stays held.
    held: AtomicBool,
    /// The steps its runs before this one took, when it goes on after a hold: its own count from there.
    first: u32,
    /// What the person allowed in this work, between its steps.
    allowed: Mutex<Allowed>,
    /// What its runs before this one did, when it goes on after a hold: for the planner's first message.
    before: Option<String>,
}

/// A held work's run as it was when it stopped (Б9, step 1): what it goes on with.
struct Kept {
    /// The request, as the work began.
    text: String,
    lang: &'static str,
    mode: Mode,
    from_phone: bool,
    trail: Vec<String>,
    steps: u32,
    acts: u32,
    /// The person's words not read yet, and those said to it while it was held.
    added: Vec<String>,
    allowed: Allowed,
}

impl Run {
    fn new(lang: &'static str, mode: Mode, from_phone: bool, command: String, work: String) -> Run {
        Run {
            lang,
            cancel: CancellationToken::new(),
            stop_by: Arc::new(Mutex::new(None)),
            line: Mutex::new(None),
            from_phone,
            command,
            work,
            doing: Mutex::new(Doing::Thinking),
            added: Mutex::new(Vec::new()),
            planning: AtomicBool::new(false),
            heard: tokio::sync::Notify::new(),
            read: AtomicBool::new(false),
            steps: AtomicU32::new(0),
            acts: AtomicU32::new(0),
            most: AtomicU32::new(0),
            trail: Mutex::new(Vec::new()),
            frame_size: Mutex::new(None),
            frame: Mutex::new(None),
            mode,
            marks: Mutex::new((Vec::new(), None)),
            held: AtomicBool::new(false),
            first: 0,
            allowed: Mutex::new(Allowed::default()),
            before: None,
        }
    }

    /// A run that goes on with a held work: its steps, trail and words carried, what was done and its plan told.
    fn going_on(kept: Kept, work: &Work) -> Run {
        let before = prompt::went_on(kept.steps, &kept.trail, &plan_lines(work));
        let run = Run::new(kept.lang, kept.mode, kept.from_phone, kept.text, work.id.clone());
        *locked(&run.trail) = kept.trail;
        *locked(&run.added) = kept.added;
        *locked(&run.allowed) = kept.allowed;
        run.steps.store(kept.steps, Ordering::Relaxed);
        run.acts.store(kept.acts, Ordering::Relaxed);
        Run { first: kept.steps, before: Some(before), ..run }
    }
}

struct Waiting {
    expects: Expects,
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
    /// The held works' runs, by target (Б9, step 1): what each goes on with.
    kept: Mutex<HashMap<String, Kept>>,
    waiting: Mutex<HashMap<String, Waiting>>,
    told: Mutex<HashMap<String, Told>>,
    /// Counts the looks `idle_look` set: the grey edge goes after `GREY_FOR` only when no look came since.
    looks: AtomicU64,
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A run cut from outside its planner, by `by` (the first who did it is kept): its end writes the act by them. None —
/// the gateway stops, nobody acted.
fn cut(cancel: &CancellationToken, stop_by: &Mutex<Option<ActBy>>, by: Option<ActBy>) {
    if let Some(by) = by {
        locked(stop_by).get_or_insert(by);
    }
    cancel.cancel();
}

/// How a run ends when its Dexter session is over (fix 24 of docs/plans/continuous-talk-b9-fixes.md): the person's
/// mouse holds it by any sign — Dexter's words, or the session's end with the pointer moved by the person since the last
/// act —, and a session over with no sign of the mouse holds it too, by the session. Never a stop. None — the session
/// goes on. `frame`: the act's answer, if one came; `closed`: Dexter's program or its connection ended by itself.
fn session_end(frame: Option<&Frame>, closed: bool, moved: impl FnOnce() -> bool) -> Option<Ended> {
    if frame.is_some_and(Frame::took_control) {
        return Some(Ended::Taken);
    }
    let over = closed || frame.is_some_and(Frame::session_ended);
    over.then(|| if moved() { Ended::Taken } else { Ended::SessionOver })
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

/// The words added since the last round, for the planner: all of them in one message, at a step's boundary (step 4
/// of docs/plans/continuous-talk-b9.md), for it to place in its plan. Whether there were any: they are read now.
fn take_added(run: &Run, messages: &mut Vec<LlmMessage>) -> bool {
    let added = std::mem::take(&mut *locked(&run.added));
    let Some(words) = added_words(&added) else { return false };
    messages.push(LlmMessage::User(format!("{ADDED} {words}")));
    run.read.store(true, Ordering::Relaxed);
    true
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

/// The marks still up, and how long they stay.
fn marks_left(run: &Run) -> (Vec<Mark>, Duration) {
    let marks = locked(&run.marks);
    match marks.1.map(|up| MARK_LAST.saturating_sub(up.elapsed())) {
        Some(left) if !left.is_zero() => (marks.0.clone(), left),
        _ => (Vec::new(), Duration::ZERO),
    }
}

/// The newest screenshot is kept for the run's card, unless the keys were in a password field or a keeper of passwords
/// was in front when it came: then neither it nor an older one.
async fn remember(run: &Run, frame: &Frame) {
    let Some(jpeg) = &frame.jpeg else { return };
    let front = front::front().await;
    let secret = port::secret_in_front(front.as_ref()).await;
    *locked(&run.frame) = (!secret).then(|| jpeg.clone());
}

/// The last frame's size, kept for the next act's point.
fn sized(run: &Run, frame: &Frame) {
    if let Some(size) = frame.jpeg.as_deref().and_then(session::jpeg_size) {
        *locked(&run.frame_size) = Some(size);
    }
}

/// A work's plan, entries done and all of them.
fn plan_of(work: &Work) -> Option<(usize, usize)> {
    work.plan.as_ref().map(|plan| (plan.done, plan.total))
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
            kept: Mutex::new(HashMap::new()),
            looks: AtomicU64::new(0),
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
        // The request's words, until the planner names the work (the tool `plan`).
        let title = crate::talk::folder::title_of(text);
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
            return Ok((layer.said_waiting(&work, None, lang), work.id));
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

    /// The screen work held last, for the talk (`TouchSocket::held`, docs/plans/continuous-talk-b9.md, step 1): its
    /// work's id, its last line, its steps. None — none is held.
    pub fn held_now(&self) -> Option<crate::talk::touch::Acting> {
        self.newest_held(|work, kept| crate::talk::touch::Acting {
            work: Some(work.id),
            line: kept.trail.last().cloned(),
            steps: kept.steps,
        })
    }

    /// The screen work held last, as `read` takes it with what it keeps: the work the talk and the island name.
    fn newest_held<T>(&self, read: impl FnOnce(Work, &Kept) -> T) -> Option<T> {
        let layer = self.layer.upgrade()?;
        let kept = locked(&self.kept);
        kept.iter()
            .filter_map(|(target, kept)| {
                let work = layer.works.of_target(TOUCH_EXECUTOR, target).filter(|work| work.state.paused())?;
                Some((work, kept))
            })
            .max_by_key(|(work, _)| work.updated_at)
            .map(|(work, kept)| read(work, kept))
    }

    /// The screen while no run acts (ScreenWave, docs/plans/screenwave-look.md, decision 2): the newest held work's
    /// pause — a grey edge for `GREY_FOR`, and «Пауза» on the island with «Продолжить» and «Стоп» —, else nothing. A
    /// hold is one state whoever made it (a «стоп», the planner, the person's mouse), and its look comes from that
    /// state: the island's stays while the work is held and goes when it goes on or ends.
    fn idle_look(&self) {
        let Some(port) = port::port() else { return };
        if !locked(&self.runs).is_empty() {
            return;
        }
        // Held, it shows what is done of its plan, as the voice says it («сделано 2 из 4»); the limit's edge waits for it
        // to go on.
        let paused = self.newest_held(|work, kept| Layer {
            count: Count::of(plan_of(&work), 0, 0),
            command: Some(kept.text.clone()),
            work: Some(work.id),
            tone: "paused",
            word: pack::of(kept.lang).screen.badge_paused.into(),
            marks: Vec::new(),
            folded: false,
        });
        let look = self.looks.fetch_add(1, Ordering::Relaxed) + 1;
        let grey = paused.is_some();
        port.border(grey.then_some(Border::Paused));
        port.layer(paused.clone());
        if let Some(paused) = paused {
            let me = self.me.clone();
            tokio::spawn(async move {
                tokio::time::sleep(GREY_FOR).await;
                let Some(me) = me.upgrade() else { return };
                // The grey goes, and the island folds into the pill with «Пауза» (fix 29), unless a look came since.
                if me.looks.load(Ordering::Relaxed) == look && locked(&me.runs).is_empty() {
                    port.border(None);
                    port.layer(Some(Layer { folded: true, ..paused }));
                }
            });
        }
    }

    /// A held work goes on (Б9, step 1): a new run of the same work from its next step, with what was done and the
    /// words said since. One mouse: while another work acts on the screen it does not, and says why.
    fn go_on_with(&self, work: &Work, words: Option<&str>) -> Result<(), String> {
        let lang = self.layer.upgrade().map_or(crate::locale::SOURCE, |layer| layer.lang_of_work(work));
        let screen = pack::of(lang).screen;
        let target = work.target.clone().ok_or_else(|| screen.done_before.to_string())?;
        if locked(&self.runs).keys().any(|acting| *acting != target) {
            return Err(screen.busy.into());
        }
        let (Some(me), Ok(handle)) = (self.me.upgrade(), tokio::runtime::Handle::try_current()) else {
            return Err("no runtime for a screen work".into());
        };
        let mut kept = locked(&self.kept).remove(&target).ok_or_else(|| screen.done_before.to_string())?;
        if let Some(words) = words.map(str::trim).filter(|words| !words.is_empty()) {
            kept.added.push(words.to_string());
        }
        let text = kept.text.clone();
        let run = Arc::new(Run::going_on(kept, work));
        tracing::info!(target: "touch", "{target}: goes on after a hold from step {}", run.first + 1);
        locked(&self.runs).insert(target.clone(), run.clone());
        handle.spawn(me.run(target, work.clone(), text, run));
        Ok(())
    }

    /// Stops every work that acts (the island's and the page's «Стоп», the switch, the talk's «стоп» when no act of the
    /// talk layer took it), by `by`: their ends write the act by them (fix 27). None — the gateway stops.
    pub fn stop_all(&self, by: Option<ActBy>) -> bool {
        let runs = locked(&self.runs);
        runs.values().for_each(|run| cut(&run.cancel, &run.stop_by, by));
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
        self.finish(&target, &work, &text, &run, outcome);
    }

    /// How a run ended, told. Held — by a person's act, by the planner at their words, by the person's mouse or its
    /// session's end — it is kept to go on and does not end: one pause, whoever made it. Else the work ends, and an end
    /// that no act of the talk layer made — the island's «Стоп», Escape twice, the planner's own stop, a limit — writes
    /// its act with who made it (fix 27 of docs/plans/continuous-talk-b9-fixes.md).
    fn finish(&self, target: &str, work: &Work, text: &str, run: &Run, outcome: Result<String, Ended>) {
        let trail = Some(locked(&run.trail).join("\n")).filter(|trail| !trail.is_empty());
        let held = match &outcome {
            Err(Ended::Held(said)) => Some((said.clone(), HeldBy::Doer)),
            Err(Ended::Taken) => Some((None, HeldBy::Mouse)),
            Err(Ended::SessionOver) => Some((None, HeldBy::Session)),
            _ if run.held.load(Ordering::Relaxed) => Some((None, HeldBy::Person)),
            _ => None,
        };
        if let Some(port) = port::port() {
            port.acting(None);
            port.border(None);
            port.guard(None);
        }
        self.show_frame(work, run);
        if let Some((said, by)) = held {
            self.keep_held(target, work, text, run, said, trail, by);
            return;
        }
        if let Some(port) = port::port() {
            let screen = pack::of(run.lang).screen;
            let (tone, word) = match &outcome {
                Ok(_) => ("done", screen.badge_done),
                Err(Ended::Stopped(_) | Ended::Cut | Ended::Held(_) | Ended::Taken | Ended::SessionOver) => {
                    ("done", screen.stopped.trim_end_matches('.'))
                }
                Err(Ended::Limit(_) | Ended::Failed(_)) => ("failed", screen.badge_failed),
            };
            let (marks, last) = marks_left(run);
            port.layer(Some(layer_of(run, tone, word.into(), Count::default(), marks)));
            let me = self.me.clone();
            tokio::spawn(async move {
                tokio::time::sleep(last.max(BADGE_LAST)).await;
                // A queued work may have begun meanwhile: its badge stays. Else what stands: a held work's pause, or
                // nothing.
                if let Some(me) = me.upgrade() {
                    me.idle_look();
                } else {
                    port.layer(None);
                }
            });
        }
        // Who ended it, when no act of the talk layer did (that one wrote its own): the act is written after the end.
        let by = match &outcome {
            Err(Ended::Cut) => locked(&run.stop_by).map(|by| (by, String::new())),
            Err(Ended::Stopped(said)) => Some((ActBy::Doer, said.clone().unwrap_or_default())),
            Err(Ended::Limit(why)) => Some((ActBy::Limit, why.clone())),
            _ => None,
        };
        if matches!(outcome, Err(Ended::Cut)) && by.is_none() {
            tracing::info!(target: "touch", "{target}: stopped by an act of the talk layer, or the gateway stops");
        }
        let before = self.layer.upgrade().and_then(|layer| layer.works.get(&work.id));
        let (state, told) = match outcome {
            // «Подробнее»: the trail of its steps.
            Ok(said) => (WorkState::Ready, Told { summary: Some(said), more: trail, ..Told::default() }),
            Err(Ended::Held(said) | Ended::Stopped(said)) => {
                (WorkState::Stopped, Told { summary: said, more: trail, ..Told::default() })
            }
            Err(Ended::Cut | Ended::Taken | Ended::SessionOver) => {
                (WorkState::Stopped, Told { more: trail, ..Told::default() })
            }
            Err(Ended::Limit(why) | Ended::Failed(why)) => {
                tracing::warn!(target: "touch", "a work failed: {why}");
                (WorkState::Failed, Told { error: Some(why), more: trail, ..Told::default() })
            }
        };
        self.end(target, state, told);
        if let (Some((by, words)), Some(before), Some(layer)) = (by, before, self.layer.upgrade()) {
            // The island's «Стоп» and Escape are pressed at this computer; the planner and the limit act for the work.
            let origin = match by {
                ActBy::Button | ActBy::Escape => Origin::computer(crate::talk::origin::Activator::Button),
                _ => before.origin.clone(),
            };
            layer.acted_by(&origin, &before, duowave_brain::sense::Act::Cancel, &words, by);
        }
    }

    /// The run's last screenshot, held for the chat till the work's end is told: it stands in the run's card.
    fn show_frame(&self, work: &Work, run: &Run) {
        let Some(chat) = self.layer.upgrade().and_then(|layer| layer.chat()) else { return };
        let taken = locked(&run.frame).take().filter(|_| run.mode != Mode::Try);
        let whose = crate::talk::given::Whose {
            owner: chat.owner_of_work(work),
            thread: None,
            from: Some("ScreenWave".into()),
        };
        let named = crate::tr!(touch::last_screenshot);
        let piece = taken.and_then(|jpeg| chat.given()?.hold(&jpeg, Some(&named), &whose));
        chat.note_frame(&work.id, piece.as_ref());
    }

    /// A run cut by a hold: what it did and the words said to it are kept for its going on, and the work stays held.
    /// A person's act held it already (`pause`); the planner's own hold, at the person's words, and the person's mouse
    /// are told to the talk layer now, with their words (Б9, step 1; ScreenWave, decision 2). Then the island shows the
    /// pause.
    #[allow(clippy::too_many_arguments)]
    fn keep_held(
        &self,
        target: &str,
        work: &Work,
        text: &str,
        run: &Run,
        said: Option<String>,
        trail: Option<String>,
        by: HeldBy,
    ) {
        let kept = Kept {
            text: text.to_string(),
            lang: run.lang,
            mode: run.mode,
            from_phone: run.from_phone,
            trail: locked(&run.trail).clone(),
            steps: run.steps.load(Ordering::Relaxed),
            acts: run.acts.load(Ordering::Relaxed),
            added: std::mem::take(&mut *locked(&run.added)),
            allowed: std::mem::take(&mut *locked(&run.allowed)),
        };
        // A question it asked goes with the run: going on, it asks again if it still needs to.
        if let Some(layer) = self.layer.upgrade() {
            layer.works.update(&work.id, |work| work.question = None);
        }
        tracing::info!(target: "touch", "{target}: held after {} steps{}", kept.steps, match by {
            HeldBy::Person => "",
            HeldBy::Doer => ", by the planner at the person's words",
            HeldBy::Mouse => ", the person took the mouse",
            HeldBy::Session => ", Dexter's session ended",
        });
        locked(&self.kept).insert(target.to_string(), kept);
        locked(&self.waiting).remove(target);
        locked(&self.runs).remove(target);
        let summary = said.clone().or_else(|| Some(pack::of(run.lang).screen.stopped.to_string()));
        locked(&self.told).insert(target.to_string(), Told { summary, more: trail, ..Told::default() });
        let acted = match by {
            HeldBy::Person => None,
            HeldBy::Doer => Some(ActBy::Doer),
            HeldBy::Mouse => Some(ActBy::Mouse),
            HeldBy::Session => Some(ActBy::Session),
        };
        if let (Some(acted), Some(layer)) = (acted, self.layer.upgrade()) {
            if let Err(why) = layer.held_by_doer(&work.id, said.as_deref(), acted) {
                // It could not be held: it ends stopped, as a stop always did.
                tracing::warn!(target: "touch", "{target}: not held ({why}): it ends stopped");
                locked(&self.kept).remove(target);
                self.report(Report::Ended {
                    target: target.to_string(),
                    state: WorkState::Stopped,
                    line: None,
                    title: None,
                });
            }
        }
        self.idle_look();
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
        if run.before.is_none() {
            self.trail(run, fill(screen.heard, &[("text", text)]));
        }
        self.trail(run, recipient_line(&model, run.lang));
        if !model.pictures {
            return Err(Ended::Failed(fill(screen.blind_model, &[("model", &model.title)])));
        }
        if model.cloud && !locked(&run.allowed).online {
            match rights.screen_online(false, run.lang) {
                Verdict::Go => {}
                Verdict::Refuse(why) => return Err(Ended::Failed(why)),
                Verdict::Ask => {
                    let question = fill(screen.ask_online, &[("model", &model.title)]);
                    match self.ask_always(target, run, &question).await {
                        Answer::Yes => locked(&run.allowed).online = true,
                        Answer::Always => {
                            rights.online = Right::Allow;
                            service.save_rights(&rights);
                        }
                        Answer::No if run.cancel.is_cancelled() => return Err(Ended::Cut),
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
        if service.sleeps().await {
            self.line(run, screen.starting.into(), Doing::Starting);
            self.fold(run);
        }
        let name = service.model_name().await;
        let address = service.address(&run.cancel).await.map_err(|down| match down {
            _ if run.cancel.is_cancelled() => Ended::Cut,
            Down::Paused => Ended::Failed(fill(screen.server_paused, &[("model", name)])),
            Down::NotInstalled => Ended::Failed(fill(screen.not_downloaded, &[("model", name)])),
            Down::Failed(why) => Ended::Failed(fill(screen.server_failed, &[("model", name), ("why", &why)])),
            Down::Slow(seconds) => {
                let seconds = seconds.to_string();
                Ended::Failed(fill(screen.server_slow, &[("model", name), ("seconds", &seconds)]))
            }
            Down::Stopped => Ended::Failed(screen.gone.into()),
        })?;
        let (session, first) =
            Session::start(service.dir(), &address, &run.cancel).await.map_err(|no| no_session(no, run))?;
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
        remember(run, &first).await;
        let system = match run.mode.for_planner() {
            Some(mode) => format!("{}\n\n{mode}", prompt::system(run.lang, &session.instructions)),
            None => prompt::system(run.lang, &session.instructions),
        };
        let tools = tools(session, run.mode);
        let key = format!("work:{TOUCH_EXECUTOR}:{target}");
        let mut messages = vec![LlmMessage::User(prompt::request(text, front.as_ref()))];
        // Going on after a hold: what was done, before the screen as it is now.
        if let Some(before) = &run.before {
            messages.push(LlmMessage::User(before.clone()));
        }
        push_frame(&mut messages, &first);
        let mut noted: HashSet<String> = HashSet::new();
        // The rights' `steps` is the limit of acts (fix 28): it ends the run at its next act (`out_of_acts`), and the
        // minutes bound the rounds. The rounds and the acts of the runs before a hold count on.
        run.most.store(rights.steps, Ordering::Relaxed);
        let mut round = run.first;
        loop {
            round += 1;
            if run.cancel.is_cancelled() {
                return Err(Ended::Cut);
            }
            // Dexter's program may end between two acts: its session is over, and the run is held (fix 24).
            if let Some(ended) = self.ended_session(target, session, None) {
                return Err(ended);
            }
            if started.elapsed() > limit {
                return Err(Ended::Limit(fill(screen.out_of_time, &[("minutes", &rights.minutes.to_string())])));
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
            let Some(turn) = thought else { return Err(Ended::Cut) };
            // The planner thought a round with the person's words: they are read.
            if run.read.swap(false, Ordering::Relaxed) {
                self.report(Report::Read { target: target.to_string() });
            }
            // «Стоп» while the planner thinks aborts its call: the work was stopped, it did not fail (the owner's
            // check 72 of 19.12: «Мышление не ответило: This operation was aborted»).
            let turn = turn.map_err(|error| match () {
                _ if run.cancel.is_cancelled() => Ended::Cut,
                _ => Ended::Failed(fill(screen.thinking_failed, &[("error", &error.to_string())])),
            })?;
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
            // The person's mouse ends the run held (`act`: `Ended::Taken`): the rest of this turn is not done.
            for call in &calls {
                let mut allowed = std::mem::take(&mut *locked(&run.allowed));
                let step = self.step(call, session, service, target, work, run, rights, &mut allowed).await;
                *locked(&run.allowed) = allowed;
                let step = step?;
                results.push(step.result);
                if let Some(frame) = step.frame {
                    remember(run, &frame).await;
                    newest = Some(frame);
                }
                if let Some(said) = step.finished {
                    return Ok(said);
                }
                // The person asked to stop or to drop it: held, or ended when they cancelled (Б9, step 1).
                if let Some((said, cancel)) = step.stopped {
                    let said = Some(said).filter(|said| !said.is_empty());
                    return Err(if cancel { Ended::Stopped(said) } else { Ended::Held(said) });
                }
            }
            messages.push(LlmMessage::Tool(results));
            if let Some(frame) = newest {
                push_frame(&mut messages, &frame);
            }
            run.steps.store(round, Ordering::Relaxed);
        }
    }

    /// Whether Dexter's session is over, and how the run ends then (`session_end`, fix 24): the sign it showed is
    /// logged.
    fn ended_session(&self, target: &str, session: &Session, frame: Option<&Frame>) -> Option<Ended> {
        let closed = session.over();
        let mut moved = false;
        let ended = session_end(frame, closed, || {
            moved = port::port().is_some_and(|port| port.pointer_moved());
            moved
        })?;
        let sign = match (&ended, frame) {
            (Ended::Taken, Some(frame)) if frame.took_control() => "Dexter says the person took the mouse".to_string(),
            _ => format!(
                "Dexter's session is over ({}){}",
                if closed { "its program ended" } else { "Dexter refused the act" },
                if moved { ", and the person moved the pointer" } else { ", no sign of the person's mouse" }
            ),
        };
        tracing::info!(target: "touch", "{target}: {sign}");
        Some(ended)
    }

    /// One of the planner's calls. An act — actions to play, text to type, an app to open — past the limit of acts is not
    /// done: the run ends by the limit (fix 28).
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
        let acts = match call.name.as_str() {
            "act" => session::actions_in(input) > 0,
            "type_text" => run.mode != Mode::Show,
            "open_app" => true,
            _ => false,
        };
        if let Some(limit) = acts.then(|| out_of_acts(run)).flatten() {
            return Err(limit);
        }
        self.plan_goes_on(input, work);
        match call.name.as_str() {
            "act" if run.mode == Mode::Show && show::not_shown(input).is_some() => Ok(Step::error(
                call,
                format!(
                    "error: this work only shows: {} is not allowed, use move, scroll, wait and mark",
                    show::not_shown(input).unwrap_or_default()
                ),
            )),
            "act" => {
                let step = self.act(call, session, service, target, work, run, rights, allowed).await?;
                Ok(self.plan_reminded(step, call, work, run))
            }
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
            "open_app" => self.open_app(call, service, target, work, run, rights, allowed).await,
            "type_text" => self.type_text(call, session, service, target, work, run, rights, allowed).await,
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
                let reply = self.ask(target, run, &question, expects, None).await;
                let said = match reply {
                    Some(Reply::Yes) => "yes".to_string(),
                    Some(Reply::No) => "no".to_string(),
                    Some(Reply::Choice(at)) => options.get(at).cloned().unwrap_or_default(),
                    Some(Reply::Free(text)) => text,
                    None if run.cancel.is_cancelled() => return Err(Ended::Cut),
                    None => "the person did not answer".to_string(),
                };
                Ok(Step::ok(call, format!("the person answered: {said}")))
            }
            // Its plan at the layer, as every work's (step 4 of docs/plans/continuous-talk-b9.md).
            "plan" => {
                let entries = crate::talk::plans::entries_of(input.get("steps").unwrap_or(&Value::Null));
                let Some(layer) = self.layer.upgrade() else {
                    return Ok(Step::error(call, "error: the plan is not kept now".into()));
                };
                layer.name_work(&work.id, &text_of(input, "title"));
                match layer.plan_set(&work.id, entries, None, crate::talk::plans::PlanFrom::Tool) {
                    Some(work) => Ok(Step::ok(call, format!("the plan:\n{}", plan_lines(&work)))),
                    None => Ok(Step::error(call, "error: say the steps' words in steps".into())),
                }
            }
            "place" => {
                let place = crate::talk::plans::Place::of(&Value::Object(input.clone()));
                let Some(layer) = self.layer.upgrade() else {
                    return Ok(Step::error(call, "error: the plan is not kept now".into()));
                };
                match layer.plan_place(&work.id, &place) {
                    Ok((work, n)) => {
                        Ok(Step::ok(call, format!("placed as step {n}; the plan:\n{}", plan_lines(&work))))
                    }
                    Err(why) => Ok(Step::error(call, format!("error: {why}"))),
                }
            }
            "finish" => {
                self.plan_ends(input, work);
                Ok(Step { finished: Some(text_of(input, "said")), ..Step::ok(call, "finished".into()) })
            }
            "stop" => {
                let said = text_of(input, "said");
                let cancel = input.get("cancel").and_then(Value::as_bool).unwrap_or(false);
                Ok(Step { stopped: Some((said, cancel)), ..Step::ok(call, "stopped".into()) })
            }
            other => Ok(Step::error(call, format!("error: there is no tool {other}"))),
        }
    }

    /// The plan goes on to the step a call names, before the call is played: what it does stands in that step on the
    /// run's card (docs/plans/screen-path.md).
    fn plan_goes_on(&self, input: &Map<String, Value>, work: &Work) {
        let step = input.get("step").and_then(number_of).filter(|step| *step > 0);
        if let (Some(step), Some(layer)) = (step, self.layer.upgrade()) {
            layer.plan_at(&work.id, step);
        }
    }

    /// The planner's own word on its plan at the end: the steps it names in `left` are not done, the others are. With no
    /// word the work's end ticks the step it was at alone (`Plan::close_done`).
    fn plan_ends(&self, input: &Map<String, Value>, work: &Work) {
        if let (Some(left), Some(layer)) = (input.get("left").and_then(Value::as_array), self.layer.upgrade()) {
            let left: Vec<u32> = left.iter().filter_map(number_of).collect();
            layer.plan_ended(&work.id, &left);
        }
    }

    /// An act done, the third or later of a run whose work keeps no plan: its answer reminds the planner to send one
    /// (layer 4 of docs/plans/continuous-talk-b9-fixes.md: a task of two steps or more keeps a plan, and the news of
    /// its steps come from it).
    fn plan_reminded(&self, mut step: Step, call: &ToolCall, work: &Work, run: &Run) -> Step {
        if step.frame.is_none() || session::actions_in(&call.input) == 0 {
            return step;
        }
        let acted = run.acts.load(Ordering::Relaxed);
        let planned = self
            .layer
            .upgrade()
            .and_then(|layer| layer.works.get(&work.id))
            .and_then(|work| work.plan)
            .is_some_and(|plan| !plan.entries.is_empty());
        if let Some(reminder) = plan_reminder(acted, planned) {
            step.result.content.push_str(reminder);
        }
        step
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
        let guard = port::port();
        let mut confirmed = false;
        // An act with an effect plays alone, so that the person's yes goes to no other press: what the acts before it
        // still play ends first, and the planner sends it again, its pixels being those of an older frame.
        let mut too_early = false;
        if count > 0 {
            // The last act's batch played on after it returned: of a press held since then the planner hears first.
            let held = guard.as_ref().map(|guard| guard.held()).unwrap_or_default();
            if !held.is_empty() {
                let step = self.held_step(call, session, run, work, &held, None).await;
                return self.ended_session(target, session, step.frame.as_ref()).map_or(Ok(step), Err);
            }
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
                too_early = session.plays();
                match rights.dangerous_step() {
                    Verdict::Refuse(why) => return Ok(Step::refused(call, &why)),
                    Verdict::Go | Verdict::Ask if too_early => {}
                    Verdict::Go | Verdict::Ask => {
                        let asked = text_of(input, "ask");
                        let question = if asked.is_empty() {
                            fill(pack::of(run.lang).screen.ask_step, &[("line", &line)])
                        } else {
                            asked
                        };
                        match self.ask(target, run, &question, Expects::YesNo, effect.danger()).await {
                            Some(Reply::Yes) => confirmed = true,
                            None if run.cancel.is_cancelled() => return Err(Ended::Cut),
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
        let now = if too_early || line.is_empty() { looking.into() } else { line.clone() };
        self.line(run, now, Doing::Trying);
        self.fold(run);
        let began = Instant::now();
        // The act the person said yes to plays with the guard open: its press is theirs.
        if let (true, Some(guard)) = (confirmed, &guard) {
            guard.guard(Some(true));
        }
        if let Some(port) = &guard {
            // The person's pointer counts from this act on (fix 24): a take is known by it if the session ends.
            port.pointer_moved();
            port.dexter_acts(true);
        }
        let playing = async {
            match (too_early, confirmed) {
                (true, _) => session.play_out(&run.cancel).await,
                (_, true) => session.act(&session::to_the_end(input), &run.cancel).await,
                _ => session.act(input, &run.cancel).await,
            }
        };
        let frame = tokio::select! {
            frame = playing => Some(frame),
            _ = run.cancel.cancelled() => None,
        };
        if let Some(port) = &guard {
            port.dexter_acts(false);
        }
        let Some(frame) = frame else { return Err(Ended::Cut) };
        // Dexter took the act: one act, however many actions it holds (fix 28).
        if count > 0 && !too_early && frame.is_ok() {
            run.acts.fetch_add(1, Ordering::Relaxed);
        }
        // The tap sees the last events a moment after Dexter posted them.
        tokio::time::sleep(GUARD_SETTLES).await;
        let held = guard.as_ref().map(|guard| guard.held()).unwrap_or_default();
        if let (true, Some(guard)) = (confirmed, &guard) {
            guard.guard(Some(false));
        }
        let frame = match frame {
            Ok(frame) => frame,
            // No answer because the session is over (its program ended): held, as the mouse holds it (fix 24).
            Err(why) => {
                if let Some(ended) = self.ended_session(target, session, None) {
                    return Err(ended);
                }
                return Ok(Step::error(call, format!("error: Dexter did not answer: {why}")));
            }
        };
        sized(run, &frame);
        if !too_early {
            let what = if count > 0 { "act" } else { "look" };
            self.course(run, work, what, &line, app.as_ref(), effect, count, frame.failed, began.elapsed());
        }
        // The person took the mouse, by any sign (Dexter's words, its session's end and the pointer moved): the work is
        // held as a «стоп» holds it, with its line («На паузе: …»), and goes on from its next step by «продолжай» or the
        // island's «Продолжить» (ScreenWave, decision 2; Б9, step 1; fix 24). It never stops here.
        if let Some(ended) = self.ended_session(target, session, Some(&frame)) {
            return Err(ended);
        }
        if !held.is_empty() {
            return Ok(self.held_step(call, session, run, work, &held, Some(frame)).await);
        }
        let mut content = frame.text.clone();
        if too_early {
            content.insert_str(0, TOO_EARLY);
        }
        let result =
            ToolResult { id: call.id.clone(), content, is_error: too_early || frame.failed, ..ToolResult::default() };
        Ok(Step { result, frame: Some(frame), finished: None, stopped: None })
    }

    /// What the planner gets of presses the guard held: their names, why, and the newest frame. `frame` — of the act they
    /// were in; None — they came after it, and the act the planner sent now is not played.
    async fn held_step(
        &self,
        call: &ToolCall,
        session: &Session,
        run: &Run,
        work: &Work,
        held: &[guard::Held],
        frame: Option<Frame>,
    ) -> Step {
        let mut content = self.tell_held(run, work, held);
        match &frame {
            Some(frame) => content = format!("{content}\n{}", frame.text),
            None => content.push_str("\nIt was in an act before this one, and nothing of this one was played."),
        }
        let mut after = session.drop_queue(&run.cancel).await;
        if let Some(after) = &after {
            content = format!("{content}\nThe queue was emptied after the refusal:\n{}", after.text);
        } else if frame.is_none() {
            after = session.look(Duration::ZERO, &run.cancel).await.ok();
            content.extend(after.iter().flat_map(|after| ["\n", &after.text]));
        }
        let frame = after.or(frame);
        if let Some(frame) = &frame {
            sized(run, frame);
        }
        let result = ToolResult { id: call.id.clone(), content, is_error: true, ..ToolResult::default() };
        Step { result, frame, finished: None, stopped: None }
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
                    Answer::No if run.cancel.is_cancelled() => Err(Ended::Cut),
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

    /// `open_app`: the app by its name, its rule, then the system opens it.
    #[allow(clippy::too_many_arguments)]
    async fn open_app(
        &self,
        call: &ToolCall,
        service: &TouchService,
        target: &str,
        work: &Work,
        run: &Run,
        rights: &mut TouchRights,
        allowed: &mut Allowed,
    ) -> Result<Step, Ended> {
        let name = text_of(&call.input, "name");
        let Some(app) = front::resolve(&name).await else {
            return Ok(Step::error(call, format!("error: no app named «{name}» on this computer")));
        };
        match rights.opening(&app, allowed.opened.contains(&app.bundle)) {
            Verdict::Go => {}
            Verdict::Refuse(why) => return Ok(Step::refused(call, &why)),
            Verdict::Ask => {
                let question = fill(pack::of(run.lang).screen.ask_open, &[("app", &app.name)]);
                match self.ask(target, run, &question, Expects::YesNo, None).await {
                    Some(Reply::Yes) => {
                        allowed.opened.insert(app.bundle.clone());
                    }
                    None if run.cancel.is_cancelled() => return Err(Ended::Cut),
                    _ => return Ok(Step::refused(call, "the person did not allow opening it: finish and say so")),
                }
            }
        }
        let _ = service;
        let opening = fill(pack::of(run.lang).screen.opening, &[("app", &app.name)]);
        self.line(run, opening.clone(), Doing::Trying);
        let began = Instant::now();
        let opened = front::open(&app).await;
        self.course(run, work, "open", &opening, Some(&app), Effect::None, 0, opened.is_err(), began.elapsed());
        if let Err(why) = opened {
            return Ok(Step::error(call, format!("error: {why}")));
        }
        run.acts.fetch_add(1, Ordering::Relaxed);
        tokio::time::sleep(OPENED_WAIT).await;
        Ok(Step::ok(call, format!("opened {} ({}); call act with no actions to see it", app.name, app.bundle)))
    }

    /// `type_text`: the app's rule, then Dictation's code, which refuses a password field.
    #[allow(clippy::too_many_arguments)]
    async fn type_text(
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
        let typed = match port::type_text(&text).await {
            Ok(Typed::InField) => Ok(()),
            // Dexter pastes by an act like any other: the door, the person's mouse and the course are the same.
            Ok(Typed::ToPaste(keys)) => {
                let paste = ToolCall { input: session::keys_act(keys, typing), ..call.clone() };
                let mut step = self.act(&paste, session, service, target, work, run, rights, allowed).await?;
                if !step.result.is_error {
                    step.result.content.insert_str(0, "typed\n");
                }
                return Ok(step);
            }
            Err(why) => Err(why),
        };
        self.course(run, work, "type", typing, app.as_ref(), Effect::None, 0, typed.is_err(), began.elapsed());
        match typed {
            Ok(()) => {
                run.acts.fetch_add(1, Ordering::Relaxed);
                Ok(Step::ok(call, "typed".into()))
            }
            Err(why) => Ok(Step::error(call, format!("error: {why}"))),
        }
    }

    /// A yes-no-always question; anything but yes or always is no.
    async fn ask_always(&self, target: &str, run: &Run, question: &str) -> Answer {
        let screen = pack::of(run.lang).screen;
        let options = vec![screen.yes.to_string(), screen.no.to_string(), screen.always.to_string()];
        match self.ask(target, run, question, Expects::Choice { options }, None).await {
            Some(Reply::Yes | Reply::Choice(0)) => Answer::Yes,
            Some(Reply::Choice(2)) => Answer::Always,
            _ => Answer::No,
        }
    }

    /// The work's question and the person's reply; None — the work stopped or nobody answered in time. The pill
    /// unfolds while it waits, so its question can be answered.
    async fn ask(
        &self,
        target: &str,
        run: &Run,
        text: &str,
        expects: Expects,
        danger: Option<Danger>,
    ) -> Option<Reply> {
        let layer = self.layer.upgrade()?;
        let settle = tokio::time::Instant::now() + SETTLE_WAIT;
        while layer.works.going_on(TOUCH_EXECUTOR, target)?.question.is_some() && tokio::time::Instant::now() < settle {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        // The pill opens for the question and takes the mouse; Escape twice still stops the work.
        self.hold(run, false);
        let (answer, answered) = tokio::sync::oneshot::channel();
        locked(&self.waiting).insert(target.to_string(), Waiting { expects: expects.clone(), answer });
        *locked(&run.doing) = Doing::Phrase;
        if let Some(port) = port::port() {
            port.border(Some(Border::Asking));
            let word = pack::of(run.lang).screen.badge_waiting.into();
            port.layer(Some(layer_of(run, "waiting", word, self.count_of(run), marks_left(run).0)));
        }
        let wait = if danger.is_some() { DANGEROUS_WAIT } else { ASK_WAIT };
        layer.ask_on(TOUCH_EXECUTOR, target, pack::of(run.lang).screen.title, text, Some(expects), danger, wait);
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
        if let Some(layer) = self.layer.upgrade() {
            layer.path_moved(&run.work);
        }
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

    /// How far a run's work is, for the island: its plan's entries as the layer keeps them, and the limit's edge.
    fn count_of(&self, run: &Run) -> Count {
        let plan = self.layer.upgrade().and_then(|layer| layer.works.get(&run.work)).as_ref().and_then(plan_of);
        Count::of(plan, run.acts.load(Ordering::Relaxed), run.most.load(Ordering::Relaxed))
    }

    /// The badge beside the pointer says the step (docs/plans/touch-ux.md, item 7).
    fn badge(&self, run: &Run) {
        let Some(port) = port::port() else { return };
        let word = locked(&run.line).clone().unwrap_or_else(|| pack::of(run.lang).screen.looking.into());
        port.layer(Some(layer_of(run, "acting", word, self.count_of(run), marks_left(run).0)));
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

    /// The pill folds into its line, lets every click through, and Escape twice stops the work.
    fn fold(&self, run: &Run) {
        self.hold(run, true);
    }

    /// Escape twice stops the work from now on; `folds`: the pill folds into its line and lets every click through. A
    /// held work has no run here, so Escape is the person's then.
    fn hold(&self, run: &Run, folds: bool) {
        let Some(port) = port::port() else { return };
        let mut line = locked(&run.line).clone().unwrap_or_default();
        if run.from_phone {
            let by = pack::of(run.lang).screen.by_phone;
            line = if line.is_empty() { by.to_string() } else { format!("{by}: {line}") };
        }
        let (cancel, stop_by) = (run.cancel.clone(), run.stop_by.clone());
        port.acting(Some(Acting { line, stop: Arc::new(move |by| cut(&cancel, &stop_by, Some(by))), folds }));
    }

    /// The held presses in the course, in the trail, on the pill and the badge; what the planner is told of them.
    fn tell_held(&self, run: &Run, work: &Work, held: &[guard::Held]) -> String {
        let screen = pack::of(run.lang).screen;
        for press in held {
            self.held_course(work, press);
            self.trail(run, fill(screen.held, &[("name", press.name())]));
        }
        if let Some(first) = held.first() {
            self.line(run, fill(screen.held, &[("name", first.name())]), Doing::Trying);
        }
        if let Some(port) = port::port() {
            port.layer(Some(layer_of(run, "held", screen.badge_held.into(), self.count_of(run), Vec::new())));
        }
        self.fold(run);
        held.iter().map(guard::Held::for_planner).collect::<Vec<_>>().join("\n")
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

    /// `touch.step` in the course (rule 4): what was done, the app, the effect, how many actions, whether Dexter
    /// refused; and the step with its time in the trail.
    #[allow(clippy::too_many_arguments)]
    fn course(
        &self,
        run: &Run,
        work: &Work,
        what: &str,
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
            "what": what,
            "app": app.map(|app| app.bundle.clone()),
            "name": app.map(|app| app.name.clone()),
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
        layer.path_moved(&work.id);
    }
}

/// One call's outcome.
struct Step {
    result: ToolResult,
    frame: Option<Frame>,
    finished: Option<String>,
    /// The planner stopped at the person's words: what it said, and whether they cancelled (Б9, step 1).
    stopped: Option<(String, bool)>,
}

impl Step {
    fn ok(call: &ToolCall, content: String) -> Step {
        let result = ToolResult { id: call.id.clone(), content, is_error: false, ..ToolResult::default() };
        Step { result, frame: None, finished: None, stopped: None }
    }

    fn error(call: &ToolCall, content: String) -> Step {
        let result = ToolResult { id: call.id.clone(), content, is_error: true, ..ToolResult::default() };
        Step { result, frame: None, finished: None, stopped: None }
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

/// A work's plan for the planner: its steps with their numbers.
fn plan_lines(work: &Work) -> String {
    work.plan.as_ref().map(|plan| plan.lines()).unwrap_or_default()
}

/// The acts a run may do with no plan: a task of two steps or more sends its plan first (prompt.rs).
const PLAN_FREE_ACTS: u32 = 2;

/// What an act's answer adds when the run acted more than `PLAN_FREE_ACTS` times and its work keeps no plan.
const PLAN_REMINDER: &str =
    "\nreminder: this task has more than two steps and no plan: send your plan with plan now, then go on.";

/// The reminder of the plan for the `acted`-th act of a run: from the third, while the work keeps none.
fn plan_reminder(acted: u32, planned: bool) -> Option<&'static str> {
    (acted > PLAN_FREE_ACTS && !planned).then_some(PLAN_REMINDER)
}

/// The planner's tools: Dexter's `act` as changed (session.rs), and DuoWave's own.
fn tools(session: &Session, mode: Mode) -> Vec<LlmTool> {
    let act = match mode {
        Mode::Show => LlmTool { parameters: show::show_schema(&session.act.parameters), ..session.act.clone() },
        Mode::Do | Mode::Try => session.act.clone(),
    };
    let mut tools = vec![act];
    tools.extend(own_tools(mode));
    tools
}

/// DuoWave's own tools of the planner, after Dexter's `act`.
fn own_tools(mode: Mode) -> Vec<LlmTool> {
    let line =
        json!({"type": "string", "description": "What you do, for the person, in their language, 2 to 6 words."});
    let mut tools = vec![
        LlmTool {
            name: "open_app".into(),
            description: format!(
                "Bring an app to the front, starting it if needed, by its name as {}. Then call act with no actions \
                 to see it.",
                prompt::HERE.names
            ),
            parameters: json!({
                "type": "object",
                "properties": {"name": {"type": "string"}, "line": line, "step": session::step_field()},
                "required": ["name", "step"]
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
                "properties": {"text": {"type": "string"}, "step": session::step_field()},
                "required": ["text", "step"]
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
            name: "plan".into(),
            description: "Your plan of the work, whole each time: its steps in order with their states, each a few \
                words in the person's language. Send it first for a task of two steps or more, and again only when the \
                steps change: the `step` of your calls ticks them. The person sees it; the answer gives each step its \
                number. `title`: the whole work's name in the person's language, 2 to 5 words, said aloud when it is \
                held or ends."
                .into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "title": {"type": "string"},
                    "steps": {
                        "type": "array",
                        "maxItems": crate::talk::plans::ENTRIES,
                        "items": {
                            "type": "object",
                            "properties": {
                                "text": {"type": "string"},
                                "state": {"type": "string", "enum": ["pending", "working", "done", "skipped"]}
                            },
                            "required": ["text"]
                        }
                    }
                },
                "required": ["title", "steps"]
            }),
        },
        LlmTool {
            name: "place".into(),
            description: "Put the person's added words into your plan as a step of theirs: after the step numbered \
                `after` (0: first), in place of step `change` (their words change it), the removal of step `remove` \
                (they no longer want it), or, none of these, at the end. `request`: the step in their language, a few \
                words. Then go on with the plan."
                .into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "request": {"type": "string"},
                    "after": {"type": "integer", "minimum": 0},
                    "change": {"type": "integer", "minimum": 1},
                    "remove": {"type": "integer", "minimum": 1}
                },
                "required": ["request"]
            }),
        },
        LlmTool {
            name: "finish".into(),
            description: "End the work. `said`: one or two short sentences for the person in their language, what you \
                did or what stopped you and what is left. DuoWave says them aloud. `left`: the numbers of your plan's \
                steps that are not done, or done only in part; [] when all are done or there is no plan."
                .into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "said": {"type": "string"},
                    "left": {"type": "array", "items": {"type": "integer", "minimum": 1}}
                },
                "required": ["said", "left"]
            }),
        },
        LlmTool {
            name: "stop".into(),
            description: "The person asked you to stop, wait or drop the task, in any words: stop here. The work is \
                held where it is and can go on later from this step; cancel: true only when they clearly cancel it. \
                One short sentence for the person in their language: where you stopped."
                .into(),
            parameters: json!({
                "type": "object",
                "properties": {"said": {"type": "string"}, "cancel": {"type": "boolean"}},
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
        let run = Arc::new(Run::new(lang, mode, from_phone(&work.origin), text.clone(), work.id.clone()));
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
        let thinking_cut = hear_added(run, text);
        tracing::info!(target: "touch", "{target}: words added while it acts{}",
            if thinking_cut { ", the planner thinks again" } else { "" });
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

    fn says(&self, work: &Work) -> Option<String> {
        locked(&locked(&self.runs).get(work.target.as_deref()?)?.line).clone()
    }

    fn facts<'a>(&'a self, _work: &'a Work) -> BoxFuture<'a, Facts> {
        async { Facts::default() }.boxed()
    }

    fn put<'a>(&'a self, _work: &'a Work, _end: End, _by: ByVoice) -> BoxFuture<'a, Result<Put, String>> {
        async { Ok(Put::Shown { open: false }) }.boxed()
    }

    fn stop(&self, work: &Work) -> bool {
        let Some(target) = work.target.as_deref() else { return false };
        if let Some(run) = locked(&self.runs).get(target) {
            run.cancel.cancel();
            return true;
        }
        // A held one, cancelled or ended by itself: what it kept to go on is let go, and its pause leaves the screen.
        let held = locked(&self.kept).remove(target).is_some();
        if held {
            self.idle_look();
        }
        held
    }

    /// A screen work holds and goes on later where it was (docs/plans/continuous-talk-b9.md, step 1): one that acts
    /// now, or one held already. A try of the page does not.
    fn pausable(&self, work: &Work) -> bool {
        let Some(target) = work.target.as_deref() else { return false };
        let acting = locked(&self.runs).get(target).is_some_and(|run| run.mode != Mode::Try);
        acting || locked(&self.kept).contains_key(target)
    }

    /// Holds the work that acts: its run is cut where it is, and its end keeps what it goes on with.
    fn pause(&self, work: &Work) -> bool {
        let Some(target) = work.target.as_deref() else { return false };
        if let Some(run) = locked(&self.runs).get(target) {
            run.held.store(true, Ordering::Relaxed);
            run.cancel.cancel();
            return true;
        }
        locked(&self.kept).contains_key(target)
    }

    fn go_on(&self, work: &Work) -> Result<(), String> {
        self.go_on_with(work, None)
    }

    fn go_on_saying(&self, work: &Work, text: &str) -> Result<(), String> {
        self.go_on_with(work, Some(text))
    }

    fn running(&self, work: &Work) -> Option<bool> {
        Some(locked(&self.runs).contains_key(work.target.as_deref()?))
    }

    fn told(&self, work: &Work) -> Option<Told> {
        locked(&self.told).get(work.target.as_deref()?).cloned()
    }

    fn answer_question(&self, work: &Work, yes: bool) -> Result<(), NotAnswered> {
        self.answer_reply(work, if yes { Reply::Yes } else { Reply::No })
    }

    /// The person's reply to the question the work waits on. Whether a dangerous step's yes counts from where it came
    /// was asked before (`core::danger`, by the talk layer).
    fn answer_reply(&self, work: &Work, reply: Reply) -> Result<(), NotAnswered> {
        let target = work.target.as_deref().ok_or(NotAnswered::Gone)?;
        let mut waiting = locked(&self.waiting);
        let asked = waiting.get(target).ok_or(NotAnswered::Gone)?;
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

    /// Step 4 of Б9: the words said since the last step go to the planner at once, in one message, for it to place.
    #[test]
    fn the_words_since_the_last_step_go_as_one_message() {
        let run = a_run();
        hear_added(&run, "и сравни завтраки");
        hear_added(&run, "  ");
        hear_added(&run, "только без такси");
        let mut messages = Vec::new();
        take_added(&run, &mut messages);
        assert_eq!(messages.len(), 1);
        assert!(adds(&messages, "«и сравни завтраки», then «только без такси»"), "{messages:?}");
        take_added(&run, &mut messages);
        assert_eq!(messages.len(), 1, "nothing new: no message");
        assert_eq!(added_words(&["одно".into()]).as_deref(), Some("одно"));
        let names: Vec<String> = own_tools(Mode::Do).into_iter().map(|tool| tool.name).collect();
        assert!(names.iter().any(|name| name == "plan") && names.iter().any(|name| name == "place"), "{names:?}");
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
        Run::new("ru", Mode::Do, false, "ответь Ане".into(), String::new())
    }

    /// Finding 47: a command stopped while Dexter's session opens is stopped, not failed.
    #[test]
    fn a_session_cut_while_it_opens_is_a_stop() {
        let run = a_run();
        let failed = || NoSession::Begin("cancelled".into());
        assert!(matches!(no_session(failed(), &run), Ended::Failed(_)), "nobody stopped it");
        run.cancel.cancel();
        assert!(matches!(no_session(failed(), &run), Ended::Cut));
        assert!(matches!(no_session(NoSession::Open("closed".into()), &run), Ended::Cut));
    }

    /// The executor in a talk layer of its own, with no screen server and no model: a run it begins fails at once.
    fn an_executor() -> (Arc<TalkLayer>, Arc<TouchExecutor>) {
        executor_in(TalkLayer::new(None, crate::core::events::EventBus::new()))
    }

    /// The executor in a talk layer whose event log is written.
    fn a_written_executor() -> (Arc<TalkLayer>, Arc<TouchExecutor>, Arc<crate::storage::Db>) {
        let db = Arc::new(crate::storage::Db::memory());
        let (layer, executor) = executor_in(TalkLayer::new(Some(db.clone()), crate::core::events::EventBus::new()));
        (layer, executor, db)
    }

    /// `work.acted` as written, in order: the act and who made it.
    fn acts_written(db: &crate::storage::Db) -> Vec<(String, String)> {
        let filter =
            crate::course::Filter { kinds: vec![crate::course::kinds::WORK_ACTED.into()], ..Default::default() };
        let mut rows = crate::course::read(db, &filter).unwrap();
        rows.sort_by_key(|row| row.id);
        rows.into_iter()
            .map(|row| {
                let data = row.event.data.unwrap_or_default();
                let word = |key: &str| data.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
                (word("act"), word("by"))
            })
            .collect()
    }

    fn executor_in(layer: Arc<TalkLayer>) -> (Arc<TalkLayer>, Arc<TouchExecutor>) {
        let executor = Arc::new_cyclic(|me| TouchExecutor {
            me: me.clone(),
            layer: Arc::downgrade(&layer),
            dialog: Weak::new(),
            service: Weak::new(),
            reporter: OnceLock::new(),
            staged: Mutex::new(HashMap::new()),
            runs: Mutex::new(HashMap::new()),
            waiting: Mutex::new(HashMap::new()),
            told: Mutex::new(HashMap::new()),
            kept: Mutex::new(HashMap::new()),
            looks: AtomicU64::new(0),
        });
        layer.add_executor(executor.clone());
        (layer, executor)
    }

    /// A screen work the layer keeps going, its run on `touch<id>`.
    fn a_screen_work(layer: &TalkLayer) -> Work {
        let work = layer.works.create(NewWork {
            kind: TOUCH,
            face: None,
            executor: TOUCH_EXECUTOR.into(),
            target: None,
            title: "Ответить Ане".into(),
            brief: "ответь Ане".into(),
            origin: Origin::computer(crate::talk::origin::Activator::Button),
            again: false,
        });
        layer
            .works
            .update(&work.id, |work| {
                work.state = WorkState::Working;
                work.target = Some(format!("touch{}", work.id));
            })
            .unwrap()
    }

    fn kept(steps: u32) -> Kept {
        Kept {
            text: "ответь Ане".into(),
            lang: "ru",
            mode: Mode::Do,
            from_phone: false,
            trail: vec!["Открываю «Почта»".into(), "Открываю письмо · 3 с".into()],
            steps,
            acts: steps + 2,
            added: vec!["и закрой вкладку".into()],
            allowed: Allowed { online: true, ..Allowed::default() },
        }
    }

    /// Б9, step 1: a held work goes on from its next step, with what was done, the words since and what was allowed;
    /// while another work acts on the screen it does not, and says why.
    #[tokio::test]
    async fn a_held_work_goes_on_from_its_next_step_with_what_was_done() {
        let (layer, executor) = an_executor();
        let work = a_screen_work(&layer);
        let target = work.target.clone().unwrap();
        locked(&executor.kept).insert(target.clone(), kept(3));
        assert!(executor.pausable(&work), "a held one goes on");
        locked(&executor.runs).insert("touch-other".into(), Arc::new(a_run()));
        let busy = executor.go_on_saying(&work, "нет, второе письмо");
        assert_eq!(busy, Err(pack::of("ru").screen.busy.to_string()));
        assert!(locked(&executor.kept).contains_key(&target), "kept for later");
        locked(&executor.runs).remove("touch-other");
        executor.go_on_saying(&work, "нет, второе письмо").unwrap();
        let run = locked(&executor.runs).get(&target).cloned().expect("a run goes on");
        assert_eq!(run.first, 3);
        assert_eq!(run.steps.load(Ordering::Relaxed), 3);
        assert_eq!(run.acts.load(Ordering::Relaxed), 5, "the acts before the hold count on to the limit");
        assert_eq!(*locked(&run.added), ["и закрой вкладку", "нет, второе письмо"]);
        assert!(locked(&run.allowed).online, "the cloud model is not asked again");
        let before = run.before.clone().unwrap();
        assert!(before.contains("after 3 steps") && before.contains("- Открываю письмо · 3 с"), "{before}");
        assert!(!locked(&executor.kept).contains_key(&target));
    }

    #[tokio::test]
    async fn a_person_holds_the_run_and_a_cancel_lets_the_kept_one_go() {
        let (layer, executor) = an_executor();
        let work = a_screen_work(&layer);
        let target = work.target.clone().unwrap();
        let run = Arc::new(a_run());
        locked(&executor.runs).insert(target.clone(), run.clone());
        assert!(executor.pausable(&work));
        assert!(executor.pause(&work));
        assert!(run.held.load(Ordering::Relaxed) && run.cancel.is_cancelled(), "cut where it is, to be kept");
        locked(&executor.runs).remove(&target);
        locked(&executor.kept).insert(target.clone(), kept(2));
        assert!(executor.stop(&work), "a held one is cancelled");
        assert!(!locked(&executor.kept).contains_key(&target));
        assert!(!executor.pausable(&work), "nothing left to go on with");
        let tried = Arc::new(Run::new("ru", Mode::Try, false, String::new(), String::new()));
        locked(&executor.runs).insert(target.clone(), tried);
        assert!(!executor.pausable(&work), "a try of the page is not held");
    }

    /// Layer 4 of docs/plans/continuous-talk-b9-fixes.md (the owner's check 100 of 20.12: no screen work kept a plan,
    /// so none told its steps): a task of two steps or more sends its plan first, and from the third act with none, the
    /// act's answer reminds the planner.
    #[test]
    fn a_task_of_two_steps_keeps_a_plan_and_the_third_act_with_none_is_reminded() {
        assert_eq!(plan_reminder(1, false), None);
        assert_eq!(plan_reminder(2, false), None);
        assert_eq!(plan_reminder(3, false), Some(PLAN_REMINDER));
        assert_eq!(plan_reminder(7, false), Some(PLAN_REMINDER));
        assert_eq!(plan_reminder(3, true), None, "a plan kept");
        let rules = prompt::system("ru", "");
        assert!(rules.contains("For a task of two steps or more, send your plan with plan first"), "{rules}");
        let plan = own_tools(Mode::Do).into_iter().find(|tool| tool.name == "plan").expect("the plan tool");
        assert!(plan.description.contains("first for a task of two steps or more"), "{}", plan.description);
    }

    /// «Готово» with one step of three ticked (24.12): the planner sends its plan once. Every call that acts names its
    /// step, the plan goes on by it before the call is played, and the end names what is left.
    #[test]
    fn the_plan_goes_on_by_the_calls_and_the_end_names_what_is_left() {
        use crate::talk::plans::{EntryState, Plan, PlanEntry, PlanFrom};
        let (layer, executor) = an_executor();
        let begun = || {
            let work = a_screen_work(&layer);
            let steps = ["Открыть Blender", "Добавить чайник", "Показать камеру"];
            let steps = steps.map(|text| PlanEntry::new(text, EntryState::Pending));
            layer.plan_set(&work.id, steps.to_vec(), None, PlanFrom::Tool).unwrap();
            work
        };
        let input = |value: Value| value.as_object().cloned().unwrap();
        let plan = |work: &Work| -> Plan { layer.works.get(&work.id).unwrap().plan.unwrap() };
        let done = |work: &Work| layer.works.update(&work.id, |work| work.state = WorkState::Done).unwrap();
        let states = |plan: Plan| plan.entries.iter().map(|entry| entry.state.as_str()).collect::<Vec<_>>();

        let work = begun();
        executor.plan_goes_on(&input(json!({"name": "Blender", "step": 1})), &work);
        executor.plan_goes_on(&input(json!({"actions": [], "effect": "none", "line": "Смотрю", "step": 2})), &work);
        assert_eq!(states(plan(&work)), ["done", "working", "pending"]);
        executor.plan_goes_on(&input(json!({"text": "чайник"})), &work);
        executor.plan_goes_on(&input(json!({"text": "чайник", "step": 0})), &work);
        assert_eq!(states(plan(&work)), ["done", "working", "pending"], "no step named: the plan stays");
        executor.plan_ends(&input(json!({"said": "Готово.", "left": []})), &work);
        done(&work);
        assert_eq!((plan(&work).done, plan(&work).total), (3, 3));

        let work = begun();
        executor.plan_goes_on(&input(json!({"line": "Открываю", "step": 1})), &work);
        executor.plan_ends(&input(json!({"said": "Чайника нет, поставила сферу.", "left": [2]})), &work);
        done(&work);
        assert_eq!(states(plan(&work)), ["done", "pending", "done"], "the card says «Не сделано» of it");

        // It ended in plain words: the step it was at is done, as before.
        let work = begun();
        executor.plan_goes_on(&input(json!({"line": "Открываю", "step": 1})), &work);
        executor.plan_ends(&input(json!({"said": "Готово."})), &work);
        done(&work);
        assert_eq!(states(plan(&work)), ["done", "pending", "pending"]);
    }

    /// The calls that act ask for their step, and the end for what is left: a planner is not left to remember it.
    #[test]
    fn the_calls_that_act_ask_for_their_step_and_the_end_for_what_is_left() {
        for mode in [Mode::Do, Mode::Show] {
            for tool in own_tools(mode) {
                let asks = |field: &str| {
                    let named = |fields: &Value| fields.as_array().is_some_and(|names| names.contains(&json!(field)));
                    tool.parameters.get("required").is_some_and(named)
                };
                assert_eq!(asks("step"), matches!(tool.name.as_str(), "open_app" | "type_text"), "{}", tool.name);
                assert_eq!(asks("left"), tool.name == "finish", "{}", tool.name);
            }
        }
    }

    /// The planner stopped at the person's words: the work is held, its words are its line, and what it did is kept.
    #[tokio::test]
    async fn the_planners_stop_holds_the_work_with_its_words() {
        let (layer, executor) = an_executor();
        let work = a_screen_work(&layer);
        let target = work.target.clone().unwrap();
        let run = a_run();
        locked(&run.trail).push("Открываю «Почта»".into());
        run.steps.store(1, Ordering::Relaxed);
        let said = Some("Остановилась на письме Ане.".to_string());
        executor.keep_held(&target, &work, "ответь Ане", &run, said, None, HeldBy::Doer);
        let held = layer.works.get(&work.id).unwrap();
        assert_eq!(held.state, WorkState::Paused);
        assert_eq!(held.result.as_ref().map(|result| result.line.as_str()), Some("Остановилась на письме Ане."));
        assert_eq!(locked(&executor.kept).get(&target).map(|kept| kept.steps), Some(1));
        let now = executor.held_now().expect("held");
        assert_eq!(now.work.as_deref(), Some(work.id.as_str()));
        assert_eq!(now.line.as_deref(), Some("Открываю «Почта»"));
    }

    /// The person took the mouse (ScreenWave, decision 2): the work is held as a «стоп» holds it — the same state, the
    /// same line, what it did kept to go on —, and «продолжай» or «отмени» act on it as on any held work. One pause.
    #[tokio::test]
    async fn the_persons_mouse_holds_the_work_as_a_stop_does() {
        let (layer, executor) = an_executor();
        let work = a_screen_work(&layer);
        let target = work.target.clone().unwrap();
        let run = a_run();
        locked(&run.trail).push("Открываю «Почта»".into());
        run.steps.store(2, Ordering::Relaxed);
        executor.keep_held(&target, &work, "ответь Ане", &run, None, None, HeldBy::Mouse);
        let held = layer.works.get(&work.id).unwrap();
        assert_eq!(held.state, WorkState::Paused);
        assert_eq!(held.result.as_ref().map(|result| result.line.as_str()), Some("На паузе: Ответить Ане."));
        assert_eq!(locked(&executor.kept).get(&target).map(|kept| kept.steps), Some(2));
        assert_eq!(executor.held_now().and_then(|now| now.work).as_deref(), Some(work.id.as_str()));
        // «Отмени»: it ends, and what it kept to go on is let go.
        assert!(executor.stop(&held));
        assert!(locked(&executor.kept).is_empty());
    }

    /// A run of `work` that acts now, as the executor keeps it.
    fn acting_run(executor: &TouchExecutor, work: &Work) -> Arc<Run> {
        let run = Arc::new(Run::new("ru", Mode::Do, false, "ответь Ане".into(), work.id.clone()));
        locked(&executor.runs).insert(work.target.clone().unwrap(), run.clone());
        run
    }

    /// Fix 24 (recheck 119: the owner moved the mouse and the work ended `stopped`): Dexter's session closed before any
    /// frame said the person took the mouse. With the pointer moved by the person since the last act the work is held by
    /// the mouse, with no sign of it by the session; never stopped. Dexter's own words hold it by the mouse whatever
    /// the pointer did.
    #[tokio::test]
    async fn a_session_closed_before_a_frame_says_it_holds_the_work_by_the_mouse() {
        let frame = |text: &str, failed: bool| Frame { text: text.into(), jpeg: None, failed };
        assert_eq!(session_end(None, false, || true), None, "an open session goes on, whatever the pointer did");
        assert_eq!(session_end(Some(&frame("clicked at (10, 20)", false)), false, || true), None);
        assert_eq!(session_end(None, true, || true), Some(Ended::Taken), "closed, and the pointer moved");
        assert_eq!(session_end(None, true, || false), Some(Ended::SessionOver), "closed, no sign of the mouse");
        let refused =
            frame("the session ended (session failed: server gone). Call close, then act to start a new session", true);
        assert_eq!(session_end(Some(&refused), false, || true), Some(Ended::Taken));
        assert_eq!(session_end(Some(&refused), false, || false), Some(Ended::SessionOver));
        let lost = frame(
            "news: session failed: Dexter can no longer see the user's mouse, so it stopped. Ask the user before you \
             go on. Then call close, and the next act opens a new session",
            false,
        );
        assert_eq!(session_end(Some(&lost), false, || false), Some(Ended::Taken), "Dexter's words are enough");

        let (layer, executor, db) = a_written_executor();
        let work = a_screen_work(&layer);
        let run = acting_run(&executor, &work);
        let ended = session_end(None, true, || true).unwrap();
        executor.finish(&work.target.clone().unwrap(), &work, "ответь Ане", &run, Err(ended));
        assert_eq!(layer.works.get(&work.id).unwrap().state, WorkState::Paused, "held, not stopped");
        assert!(executor.held_now().is_some(), "kept to go on");
        let other = a_screen_work(&layer);
        let run = acting_run(&executor, &other);
        executor.finish(&other.target.clone().unwrap(), &other, "ответь Ане", &run, Err(Ended::SessionOver));
        assert_eq!(layer.works.get(&other.id).unwrap().state, WorkState::Paused);
        assert_eq!(acts_written(&db), [("pause".into(), "mouse".into()), ("pause".into(), "session".into())]);
    }

    /// Fix 27: every way a screen work ends writes its act with who made it — the island's «Стоп» (a button), Escape
    /// twice, the planner's own stop, the limit —; an act of the talk layer writes its own, so a cut with nobody named
    /// writes none.
    #[tokio::test]
    async fn every_end_of_a_screen_work_names_its_cause() {
        let (layer, executor, db) = a_written_executor();
        let end = |outcome: Result<String, Ended>, how: &dyn Fn(&Run)| {
            let work = a_screen_work(&layer);
            let run = acting_run(&executor, &work);
            how(&run);
            executor.finish(&work.target.clone().unwrap(), &work, "ответь Ане", &run, outcome);
            layer.works.get(&work.id).unwrap().state
        };
        // The island's «Стоп»: `POST /api/v1/touch/stop`.
        let stopped = end(Err(Ended::Cut), &|_| {
            assert!(executor.stop_all(Some(ActBy::Button)));
        });
        assert_eq!(stopped, WorkState::Stopped);
        // Escape twice: the app calls the acting work's stop by Escape.
        let escaped = end(Err(Ended::Cut), &|run| cut(&run.cancel, &run.stop_by, Some(ActBy::Escape)));
        assert_eq!(escaped, WorkState::Stopped);
        // The talk layer's act (it writes its own), or the gateway stops: nothing more.
        end(Err(Ended::Cut), &|run| run.cancel.cancel());
        end(Err(Ended::Stopped(Some("Хорошо, не отвечаю.".into()))), &|_| {});
        let limit = end(Err(Ended::Limit("Команда дошла до предела в 10 действий.".into())), &|_| {});
        assert_eq!(limit, WorkState::Failed);
        assert_eq!(
            acts_written(&db),
            [
                ("cancel".into(), "button".into()),
                ("cancel".into(), "escape".into()),
                ("cancel".into(), "doer".into()),
                ("cancel".into(), "limit".into())
            ]
        );
    }

    /// Fix 28 (recheck 126: at a limit of 10 a work made 13 acts, the limit counted the planner's rounds): the limit
    /// counts acts, and the act past it is not done; the end says it in acts.
    #[test]
    fn the_limit_counts_acts_and_the_one_past_it_ends_the_work() {
        let run = a_run();
        run.most.store(10, Ordering::Relaxed);
        run.steps.store(25, Ordering::Relaxed);
        run.acts.store(9, Ordering::Relaxed);
        assert_eq!(out_of_acts(&run), None, "looks are free: 25 rounds, 9 acts");
        run.acts.store(10, Ordering::Relaxed);
        let Some(Ended::Limit(why)) = out_of_acts(&run) else { panic!("the eleventh act is past the limit") };
        assert!(why.contains("действий") && why.contains("10"), "{why}");
        run.most.store(0, Ordering::Relaxed);
        assert_eq!(out_of_acts(&run), None, "no limit known yet");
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
        let names: Vec<&str> = ["open_app", "type_text", "ask_person", "finish", "stop"].to_vec();
        let act = LlmTool { name: "act".into(), description: String::new(), parameters: json!({}) };
        let fake = |act: LlmTool| -> Vec<String> {
            let mut all = vec![act.name.clone()];
            all.extend(names.iter().map(|name| name.to_string()));
            all
        };
        assert_eq!(fake(act), ["act", "open_app", "type_text", "ask_person", "finish", "stop"]);
    }

    /// The owner's choice of 21.12: the island counts the plan's entries, «шаг 2 из 4», never the acts a work may take,
    /// and shows the limit only from three acts left.
    #[test]
    fn the_island_counts_by_the_plan_and_shows_the_limit_only_at_its_edge() {
        assert_eq!(Count::of(Some((1, 4)), 7, 30), Count { plan: Some((1, 4)), left: None });
        assert_eq!(Count::of(Some((0, 1)), 0, 30), Count::default(), "one entry: no number");
        assert_eq!(Count::of(None, 3, 30), Count::default(), "before its plan: no number");
        assert_eq!(Count::of(None, 27, 30), Count { plan: None, left: Some(3) });
        assert_eq!(Count::of(Some((5, 4)), 29, 30), Count { plan: Some((4, 4)), left: Some(1) });
        assert_eq!(Count::of(None, 26, 30).left, None, "four left: far from the edge");
        assert_eq!(Count::of(None, 30, 30).left, None);
        assert_eq!(Count::of(None, 5, 0).left, None, "no limit");
    }
}
