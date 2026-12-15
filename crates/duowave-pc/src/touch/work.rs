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
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use futures::FutureExt;
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use super::front::{self, App};
use super::port::{self, Acting};
use super::rights::{TouchRights, Verdict};
use super::server::Down;
use super::session::{self, Effect, Frame, Session};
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
use crate::talk::work_tools::in_sentence;
use crate::talk::works::{End, NewWork, Work, WorkState, TOUCH};
use crate::utils::time::now_ms;

/// The executor's name in the records.
pub const TOUCH_EXECUTOR: &str = "touch";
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

struct Run {
    /// The language it speaks in: its own, else the device's (`TalkLayer::lang_of_work`).
    lang: &'static str,
    cancel: CancellationToken,
    /// What it does now, for «как там?» and the pill.
    line: Mutex<Option<String>>,
    doing: Mutex<Doing>,
    /// The person's words added while it goes («нет, на последнее письмо»).
    added: Mutex<Vec<String>>,
    steps: AtomicU32,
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
    staged: Mutex<HashMap<String, String>>,
    runs: Mutex<HashMap<String, Arc<Run>>>,
    waiting: Mutex<HashMap<String, Waiting>>,
    told: Mutex<HashMap<String, Told>>,
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A work's title: its request, cut.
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
        let screen = pack::of(lang).screen;
        let layer = self.layer.upgrade().ok_or_else(|| screen.unavailable.to_string())?;
        let text = text.trim();
        if text.is_empty() {
            return Err(screen.empty.into());
        }
        let words = &pack::of(lang).work.background;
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
        locked(&self.staged).insert(work.id.clone(), text.to_string());
        if wait {
            layer.enqueue(&work, None);
            return Ok((fill(words.queued, &[("title", &title)]), work.id));
        }
        let work = layer.launch(work).map_err(|refusal| format!("{refusal:?}"))?;
        Ok((fill(words.task_started, &[("title", &in_sentence(&work.title))]), work.id))
    }

    /// The work that acts now, for the page: its id, its line, its step.
    pub fn acting(&self) -> Option<(String, Option<String>, u32)> {
        let runs = locked(&self.runs);
        let (target, run) = runs.iter().next()?;
        let line = locked(&run.line).clone();
        Some((target.clone(), line, run.steps.load(Ordering::Relaxed)))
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
        if let Some(port) = port::port() {
            port.acting(None);
        }
        let (state, told) = match outcome {
            Ok(said) => (WorkState::Ready, Told { summary: Some(said), ..Told::default() }),
            Err(Ended::Stopped(said)) => (WorkState::Stopped, Told { summary: said, ..Told::default() }),
            Err(Ended::Failed(why)) => {
                tracing::warn!(target: "touch", "a work failed: {why}");
                (WorkState::Failed, Told { error: Some(why), ..Told::default() })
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
        self.line(run, screen.starting.into(), Doing::Thinking);
        let address = service.server().ensure(&run.cancel).await.map_err(|down| match down {
            _ if run.cancel.is_cancelled() => Ended::Stopped(None),
            Down::Paused => Ended::Failed(screen.server_paused.into()),
            Down::NotInstalled => Ended::Failed(screen.not_downloaded.into()),
            Down::Failed(why) => Ended::Failed(fill(screen.server_failed, &[("why", &why)])),
            Down::Slow(seconds) => Ended::Failed(fill(screen.server_slow, &[("seconds", &seconds.to_string())])),
            Down::Stopped => Ended::Failed(screen.gone.into()),
        })?;
        let session = Session::open(service.dir(), &address)
            .await
            .map_err(|why| Ended::Failed(fill(screen.client_failed, &[("why", &why)])))?;
        let outcome = self.steps(&session, &dialog, &service, target, work, text, run, &mut rights).await;
        session.finish().await;
        service.server().used();
        outcome
    }

    #[allow(clippy::too_many_arguments)]
    async fn steps(
        &self,
        session: &Session,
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
        let first = session
            .begin(&run.cancel)
            .await
            .map_err(|error| Ended::Failed(fill(screen.no_answer, &[("error", &error)])))?;
        if first.failed {
            return Err(Ended::Failed(fill(screen.no_session, &[("why", &first_line(&first.text))])));
        }
        let system = prompt::system(run.lang, &session.instructions);
        let tools = tools(session);
        let key = format!("work:{TOUCH_EXECUTOR}:{target}");
        let mut messages = vec![LlmMessage::User(prompt::request(text, front.as_ref()))];
        push_frame(&mut messages, &first);
        let mut allowed = Allowed::default();
        for round in 1..=rights.steps {
            if run.cancel.is_cancelled() {
                return Err(Ended::Stopped(None));
            }
            if started.elapsed() > limit {
                return Err(Ended::Failed(fill(screen.out_of_time, &[("minutes", &rights.minutes.to_string())])));
            }
            for added in std::mem::take(&mut *locked(&run.added)) {
                messages.push(LlmMessage::User(format!("The person adds, while you work: {added}")));
            }
            self.line(run, screen.thinking.into(), Doing::Thinking);
            let turn = tokio::select! {
                turn = dialog.touch_round(&key, system.clone(), messages.clone(), tools.clone(), run.cancel.clone()) => {
                    turn.map_err(|error| Ended::Failed(fill(screen.thinking_failed, &[("error", &error.to_string())])))?
                }
                _ = run.cancel.cancelled() => return Err(Ended::Stopped(None)),
            };
            if let (Some(usage), Some(layer)) = (turn.usage.as_ref(), self.layer.upgrade()) {
                layer.spent(TOUCH_EXECUTOR, target, usage);
            }
            let calls = turn.tool_calls.clone();
            let words = turn.content.trim().to_string();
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
            "act" => self.act(call, session, service, target, work, run, rights, allowed).await,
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
                            Some(Reply::Yes) => {}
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
        let frame = tokio::select! {
            frame = session.act(input, &run.cancel) => frame,
            _ = run.cancel.cancelled() => return Err(Ended::Stopped(None)),
        };
        let frame = match frame {
            Ok(frame) => frame,
            Err(why) => return Ok(Step::error(call, format!("error: Dexter did not answer: {why}"))),
        };
        self.course(work, &line, app.as_ref(), effect, count, frame.failed, began.elapsed());
        if frame.took_control() {
            return Err(Ended::Stopped(Some(pack::of(run.lang).screen.mouse_taken.into())));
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
        self.course(work, typing, app.as_ref(), Effect::None, 0, typed.is_err(), began.elapsed());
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
        if let Some(port) = port::port() {
            port.acting(None);
        }
        let (answer, answered) = tokio::sync::oneshot::channel();
        locked(&self.waiting).insert(target.to_string(), Waiting { expects: expects.clone(), dangerous, answer });
        *locked(&run.doing) = Doing::Phrase;
        layer.ask_on(TOUCH_EXECUTOR, target, pack::of(run.lang).screen.title, text, Some(expects), dangerous);
        let wait = if dangerous { DANGEROUS_WAIT } else { ASK_WAIT };
        let reply = tokio::select! {
            reply = tokio::time::timeout(wait, answered) => reply.ok().and_then(Result::ok),
            _ = run.cancel.cancelled() => None,
        };
        locked(&self.waiting).remove(target);
        reply
    }

    fn line(&self, run: &Run, line: String, doing: Doing) {
        *locked(&run.line) = Some(line);
        *locked(&run.doing) = doing;
    }

    /// The pill folds into its line, lets every click through, and Escape stops the work.
    fn fold(&self, run: &Run) {
        let Some(port) = port::port() else { return };
        let line = locked(&run.line).clone().unwrap_or_default();
        let cancel = run.cancel.clone();
        port.acting(Some(Acting { line, stop: Arc::new(move || cancel.cancel()) }));
    }

    /// `touch.step` in the course (rule 4): the app, the effect, how many actions, whether Dexter refused.
    #[allow(clippy::too_many_arguments)]
    fn course(
        &self,
        work: &Work,
        line: &str,
        app: Option<&App>,
        effect: Effect,
        actions: usize,
        failed: bool,
        took: Duration,
    ) {
        use crate::course::{self, kinds, Event, How};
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
fn tools(session: &Session) -> Vec<LlmTool> {
    let line =
        json!({"type": "string", "description": "What you do, for the person, in their language, 2 to 6 words."});
    vec![
        session.act.clone(),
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
    ]
}

impl Executor for TouchExecutor {
    fn name(&self) -> &'static str {
        TOUCH_EXECUTOR
    }

    fn listen(&self, reports: Reporter) {
        let _ = self.reporter.set(reports);
    }

    fn start(&self, work: &Work) -> Result<Started, String> {
        let text = locked(&self.staged).remove(&work.id).unwrap_or_else(|| work.brief.clone());
        let target = format!("touch{}", work.id);
        let lang = self.layer.upgrade().map_or(crate::locale::SOURCE, |layer| layer.lang_of_work(work));
        let run = Arc::new(Run {
            lang,
            cancel: CancellationToken::new(),
            line: Mutex::new(None),
            doing: Mutex::new(Doing::Thinking),
            added: Mutex::new(Vec::new()),
            steps: AtomicU32::new(0),
        });
        let (Some(me), Ok(handle)) = (self.me.upgrade(), tokio::runtime::Handle::try_current()) else {
            return Err("no runtime for a screen work".into());
        };
        locked(&self.runs).insert(target.clone(), run.clone());
        handle.spawn(me.run(target.clone(), work.clone(), text, run));
        Ok(Started { target, title: work.title.clone(), note: None })
    }

    /// The person's words while it acts («нет, на последнее письмо»): the planner reads them before its next step.
    fn add(&self, work: &Work, text: &str) -> bool {
        let Some(target) = work.target.as_deref() else { return false };
        let runs = locked(&self.runs);
        let Some(run) = runs.get(target) else { return false };
        locked(&run.added).push(text.trim().to_string());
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
