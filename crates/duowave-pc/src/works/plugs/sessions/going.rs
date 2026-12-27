//! The person's words to a session that is not in a turn (docs/plans/agent-sessions.md, stage 1): an open one is woken
//! by the hook that waits in it, a closed one goes on in the background, in its own folder. One still open where it
//! began that no hook waits in is not touched: a second copy would write the same folder.

use std::path::Path;
use std::time::Duration;

use serde_json::Value;
use tokio::sync::oneshot;

use super::card::filled;
use super::{locked, now_ms, said, text, SessionSystem};
use crate::course::{self, kinds, Filter};
use crate::talk::system::{Refusal, SystemEvent, SystemState};
use crate::works::harness;

/// One wait of the hook inside a session; then it asks again.
const WAIT: Duration = Duration::from_secs(570);
/// The hook's words for «ask again».
const AGAIN: &str = "again";
/// Between two waits the hook is away for a moment: words told then are held this long for it.
const BACK_IN: Duration = Duration::from_secs(3);
/// Claude Code takes no more than this many wakes in a row: its guard against a loop.
const WAKES: u32 = 8;
/// How long the program may take to go on in its service.
const GO_ON_WAIT: Duration = Duration::from_secs(45);
/// A program whose command stays for the whole turn: one that fails does so at once.
const FAILS_IN: Duration = Duration::from_secs(4);
/// The person's words sent to a session are known in its prompt this long.
const EXPECTED: u64 = 10 * 60_000;

/// Words sent to a session, to be known when they come back as its prompt.
pub(super) struct Expected {
    prompt: String,
    work: String,
    at: u64,
}

impl SessionSystem {
    /// The hook that waits in a session: it answers with the person's words when there are some, with `again` when it
    /// is time to ask anew, with nothing when another hook of the session waits.
    pub async fn waits(&self, input: &Value, plugin: Option<&str>) -> String {
        let Some(raw) = text(input, "session_id") else { return String::new() };
        if self.is_ours(text(input, "cwd")) {
            return String::new();
        }
        let session = self.known_as(raw);
        self.note(&session, input, plugin);
        let (wake, woken) = oneshot::channel();
        if let Some(heard) = locked(&self.sessions).get_mut(&session) {
            // The one that waited before is let go: its sender is dropped here.
            heard.waiter = Some(wake);
            heard.waited_at = now_ms();
        }
        match tokio::time::timeout(self.at_most(WAIT), woken).await {
            Ok(Ok(words)) => words,
            Ok(Err(_)) => String::new(),
            Err(_) => {
                if let Some(heard) = locked(&self.sessions).get_mut(&session) {
                    heard.waited_at = now_ms();
                }
                AGAIN.to_string()
            }
        }
    }

    /// Wakes an open session that a hook waits in. False: none waits.
    async fn wake(&self, session: &str, words: &str) -> bool {
        let from = tokio::time::Instant::now();
        loop {
            let away = {
                let mut sessions = locked(&self.sessions);
                let Some(heard) = sessions.get_mut(session) else { return false };
                if let Some(waiter) = heard.waiter.take().filter(|waiter| !waiter.is_closed()) {
                    if waiter.send(words.to_string()).is_ok() {
                        heard.woken += 1;
                        heard.stopping = None;
                        heard.state = SystemState::Working;
                        heard.at = now_ms();
                        return true;
                    }
                }
                now_ms().saturating_sub(heard.waited_at) > BACK_IN.as_millis() as u64
            };
            if away || from.elapsed() > BACK_IN {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// The words to a session whose turn is over.
    pub(super) async fn tell_after_turn(&self, work: &str, text: &str) -> Result<(), Refusal> {
        let known = locked(&self.sessions).get(work).map(|heard| (heard.open, heard.full(&*self.tongue), heard.woken));
        if let Some((true, true, woken)) = known {
            if self.tongue.wakes() {
                if woken >= WAKES {
                    return Err(Refusal::because(crate::tr!(works::claude_session_is_open)));
                }
                if self.wake(work, &said(text)).await {
                    self.emit(SystemEvent::State { work: work.to_string(), state: SystemState::Working, line: None });
                    return Ok(());
                }
            } else if !self.card.tell.is_empty() {
                return self.sends(work, text).await;
            }
        }
        self.goes_on(work, text).await
    }

    /// The words to an open session through the program's own command: its next turn begins with them.
    async fn sends(&self, work: &str, text: &str) -> Result<(), Refusal> {
        let words = said(text);
        let args = filled(&self.card.tell, &[("{session}", &self.live(work)), ("{words}", &words)]);
        let cwd = locked(&self.sessions).get(work).and_then(|heard| heard.cwd.clone());
        self.expects(work, &words);
        self.runs(work, words, &args, cwd.as_deref(), false).await
    }

    /// Whether words to a session whose turn is over have a way to it, as far as is known with nothing run.
    pub(super) fn may_go_on(&self, work: &str) -> bool {
        let known = locked(&self.sessions).get(work).map(|heard| (heard.open, heard.full(&*self.tongue)));
        match known {
            Some((true, full)) => full && (self.tongue.wakes() || !self.card.tell.is_empty()),
            Some((false, _)) => self.card.go_on.is_some(),
            None => self.card.go_on.is_some() && self.folder_heard(work).is_some(),
        }
    }

    /// The folder of a session heard before this gateway started: by the steps its hooks left in the event log. Looked
    /// up once for each session.
    fn folder_heard(&self, work: &str) -> Option<String> {
        if let Some(found) = locked(&self.folders_heard).get(work) {
            return found.clone();
        }
        let course = self.course.get()?;
        let (id, _) = course::work_of_target(&course.db, &format!("{}/{work}", self.id))?;
        let filter = Filter {
            work: Some(id),
            kinds: vec![kinds::STEP_TOOL.into()],
            limit: 1,
            newest: true,
            ..Filter::default()
        };
        let found = course::read(&course.db, &filter).ok().and_then(|rows| {
            let data = rows.last()?.event.data.clone()?;
            data.get("cwd").and_then(Value::as_str).map(str::to_string)
        });
        locked(&self.folders_heard).insert(work.to_string(), found.clone());
        found
    }

    /// A closed session goes on with the words, in the background and in its own folder.
    async fn goes_on(&self, work: &str, text: &str) -> Result<(), Refusal> {
        let Some(go_on) = self.card.go_on.clone() else { return Err(Refusal::cannot("tell")) };
        self.program_now()?;
        let live = self.live(work);
        // One open in a terminal goes on there. One in the program's own service has no window: the program itself
        // makes a copy when it must, and the copy is known by its first prompt.
        let listed = self.listed().await;
        let here = listed.as_ref().is_some_and(|all| all.iter().any(|one| one.id == live && !one.back));
        // With no list to look at, a session not heard closing is taken as open.
        let unknown = listed.is_none() && locked(&self.sessions).get(work).is_some_and(|heard| heard.open);
        if here || unknown {
            return Err(Refusal::because(crate::tr!(works::claude_session_is_open)));
        }
        let (cwd, mode) = {
            let sessions = locked(&self.sessions);
            let heard = sessions.get(work);
            (heard.and_then(|heard| heard.cwd.clone()), heard.and_then(|heard| heard.mode.clone()))
        };
        let cwd = cwd.or_else(|| self.folder_heard(work)).filter(|cwd| Path::new(cwd).is_dir());
        let Some(cwd) = cwd else { return Err(Refusal::because(crate::tr!(works::session_no_folder))) };
        let words = said(text);
        let mode = self.card.mode(mode.as_deref());
        let args = filled(&go_on.run, &[("{session}", &live), ("{mode}", &mode), ("{words}", &words)]);
        self.expects(work, &words);
        if let Some(heard) = locked(&self.sessions).get_mut(work) {
            heard.stopping = None;
            heard.back = true;
            heard.woken = 0;
        }
        self.runs(work, words, &args, Some(&cwd), go_on.stays).await
    }

    /// The words sent are known when they come back as a prompt.
    fn expects(&self, work: &str, words: &str) {
        let mut expected = locked(&self.expected);
        expected.retain(|one| now_ms().saturating_sub(one.at) < EXPECTED);
        expected.push(Expected { prompt: words.to_string(), work: work.to_string(), at: now_ms() });
    }

    /// Runs the program's command that takes the words. `stays`: it lives as long as the turn.
    async fn runs(
        &self,
        work: &str,
        words: String,
        args: &[String],
        cwd: Option<&str>,
        stays: bool,
    ) -> Result<(), Refusal> {
        let mut command = crate::utils::process::quiet(self.program_now()?);
        command
            .args(args)
            .env_clear()
            .envs(harness::environment(&[]))
            .stdin(std::process::Stdio::null())
            .kill_on_drop(false);
        if let Some(cwd) = cwd {
            command.current_dir(cwd);
        }
        let wait = if stays { FAILS_IN } else { GO_ON_WAIT };
        let mut running = tokio::spawn(async move { command.output().await });
        let done = match tokio::time::timeout(wait, &mut running).await {
            Ok(done) => {
                done.map_err(|error| error.to_string()).and_then(|done| done.map_err(|error| error.to_string()))
            }
            // It stays for the whole turn: the hooks tell how it goes, and its own end when they do not.
            Err(_) if stays => {
                self.told_by_its_end(work, words, running);
                return Ok(());
            }
            Err(_) => Err(crate::tr!(works::session_did_not_answer, title = self.title, seconds = wait.as_secs())),
        };
        let failed = match done {
            Ok(output) if output.status.success() => {
                tracing::info!(target: "works", "{}: a session goes on with the person's words", self.id);
                return Ok(());
            }
            Ok(output) => last_line(&output.stderr).or_else(|| last_line(&output.stdout)).unwrap_or_default(),
            Err(error) => error,
        };
        self.not_expected(&words);
        tracing::warn!(target: "works", "{}: a session did not go on: {failed}", self.id);
        Err(Refusal::because(crate::tr!(works::session_did_not_go_on, title = self.title, error = failed)))
    }

    /// A program that stays for its whole turn and whose hooks told nothing of it (they are not trusted yet): its end
    /// is the turn's, and what it printed is its last message.
    fn told_by_its_end(
        &self,
        work: &str,
        words: String,
        running: tokio::task::JoinHandle<std::io::Result<std::process::Output>>,
    ) {
        let (me, work) = (self.me.clone(), work.to_string());
        self.emit(SystemEvent::State { work: work.clone(), state: SystemState::Working, line: None });
        tokio::spawn(async move {
            let done = running.await;
            let Some(system) = me.upgrade() else { return };
            if !system.not_expected(&words) {
                return;
            }
            let (state, last) = match done {
                Ok(Ok(output)) if output.status.success() => {
                    (SystemState::Ready, String::from_utf8_lossy(&output.stdout).trim().to_string())
                }
                Ok(Ok(output)) => (SystemState::Failed, last_line(&output.stderr).unwrap_or_default()),
                _ => (SystemState::Failed, String::new()),
            };
            system.turn_over(&work, state, &last, None);
        });
    }

    /// Forgets the words sent; whether they had not come back as a prompt yet.
    fn not_expected(&self, words: &str) -> bool {
        let mut expected = locked(&self.expected);
        let before = expected.len();
        expected.retain(|one| one.prompt != words);
        expected.len() < before
    }

    /// The work a prompt belongs to when it is the person's words sent by DuoWave; the session it came from is the
    /// work's from now on, a copy the program made too.
    pub(super) fn sent_by_us(&self, raw: &str, prompt: &str) -> Option<String> {
        let mut expected = locked(&self.expected);
        let at = expected.iter().position(|one| one.prompt == prompt.trim())?;
        let one = expected.remove(at);
        drop(expected);
        if raw != one.work {
            // The copy's own record, made by its first hook, gives way to the work's.
            let copy = locked(&self.sessions).remove(raw);
            let mut sessions = locked(&self.sessions);
            if let (Some(copy), Some(heard)) = (copy, sessions.get_mut(&one.work)) {
                heard.waiter = copy.waiter;
                heard.waited_at = copy.waited_at;
                heard.plugin = copy.plugin;
            }
            drop(sessions);
            locked(&self.copies).insert(raw.to_string(), one.work.clone());
            locked(&self.lives).insert(one.work.clone(), raw.to_string());
        }
        Some(one.work)
    }

    /// The work a session belongs to: itself, or the one it is a copy of.
    pub(super) fn known_as(&self, raw: &str) -> String {
        locked(&self.copies).get(raw).cloned().unwrap_or_else(|| raw.to_string())
    }

    /// The session a work is in now: the last copy made of it, else itself.
    pub(super) fn live(&self, work: &str) -> String {
        locked(&self.lives).get(work).cloned().unwrap_or_else(|| work.to_string())
    }

    /// A turn that ended outside the hooks.
    fn turn_over(&self, work: &str, state: SystemState, last: &str, note: Option<String>) {
        if let Some(heard) = locked(&self.sessions).get_mut(work) {
            heard.state = SystemState::Ready;
            heard.last = Some(last.to_string()).filter(|last| !last.is_empty());
            heard.at = now_ms();
        }
        let outcome = super::outcome_of(last, note);
        self.emit(SystemEvent::Ended { work: work.to_string(), state, outcome });
    }
}

/// The last line a program printed, for the person: no longer than a sentence.
fn last_line(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    let line = text.lines().map(str::trim).rfind(|line| !line.is_empty())?;
    Some(super::short(line, 200))
}
