//! An agent's own sign-in (docs/plans/agent-sessions.md, stage 2). DuoWave opens it in a terminal of this computer at
//! the person's press or word, and asks the program whether it is signed in. It never sees a password, a code or a
//! token. A work whose agent is signed out waits for it, as for a limit, and goes on by itself.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use super::harness::{ask, environment, Harness};
use super::{locked, FolderWorks, Going, Record, State};
use crate::talk::folder::{FolderDoing, PortEvent};
use crate::utils::time::now_ms;

/// How often the program is asked while the person is likely signing in, and how long that is after the sign-in was
/// opened or the wait began. Later the waiting work asks once a minute.
#[cfg(not(test))]
const EVERY: Duration = Duration::from_secs(5);
#[cfg(test)]
const EVERY: Duration = Duration::from_millis(50);
const SOON: u64 = 10 * 60 * 1000;
const LATER: u64 = 60 * 1000;

/// A program's own sign-in: how it is opened, and how the program is asked whether it is signed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signin {
    pub program: PathBuf,
    pub open: Vec<String>,
    /// Exit code 0 when signed in. Empty: the program has no such command, and only the person knows.
    pub check: Vec<String>,
}

/// What the program answered about its sign-in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Said {
    /// None: it did not say, so nobody takes it for a yes.
    pub signed_in: Option<bool>,
    text: String,
}

impl Said {
    /// Until when the sign-in holds, when the program says it (Claude Code since 2.1.318).
    pub fn until(&self) -> Option<u64> {
        until_in(&self.text)
    }
}

/// `loginExpiresAt` of a program's answer, in ms: written as a time or as a number of seconds or ms.
pub fn until_in(text: &str) -> Option<u64> {
    let answer: Value = serde_json::from_str(text.trim()).ok()?;
    match answer.get("loginExpiresAt")? {
        Value::String(at) => {
            chrono::DateTime::parse_from_rfc3339(at).ok().and_then(|at| u64::try_from(at.timestamp_millis()).ok())
        }
        Value::Number(at) => at.as_u64().map(|at| if at < 100_000_000_000 { at * 1000 } else { at }),
        _ => None,
    }
}

impl Signin {
    /// Asks the program now.
    pub async fn said(&self) -> Said {
        if self.check.is_empty() {
            return Said::default();
        }
        let args: Vec<&str> = self.check.iter().map(String::as_str).collect();
        match ask(&self.program, &args, &environment(&[])).await {
            Some((text, Some(0))) => Said { signed_in: Some(true), text },
            Some((text, Some(_))) => Said { signed_in: Some(false), text },
            _ => Said::default(),
        }
    }
}

/// An agent's sign-in as the panel shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SigninNow {
    /// None: the program did not say.
    pub signed_in: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signed_until: Option<u64>,
    /// The person has to sign in.
    pub needed: bool,
}

/// Stands in for the terminal where none may open: the tests.
pub type OpensSignin = Box<dyn Fn(&Signin) -> Result<(), String> + Send + Sync>;

/// Signed in anew: the program says yes, and it did not say the very same when it refused. A program may call itself
/// signed in with a sign-in its service no longer takes.
fn anew(before: &Said, now: &Said) -> bool {
    now.signed_in == Some(true) && now != before
}

impl FolderWorks {
    /// Opens the agent's own sign-in in a terminal here. Err: words of why not.
    pub async fn open_signin_of(&self, agent: &str) -> Result<(), String> {
        let harness = self.harness(agent).ok_or_else(|| crate::tr!(works::agent_is_gone))?;
        let none = || crate::tr!(works::session_signin_none, title = harness.title());
        let signin = harness.signin().ok_or_else(none)?;
        let args: Vec<&str> = signin.open.iter().map(String::as_str).collect();
        self.signin_at.store(now_ms(), Ordering::Relaxed);
        tracing::info!(target: "works", "{agent}: its sign-in is opened in a terminal");
        if let Some(opens) = self.opens_signin.get() {
            return opens(&signin);
        }
        crate::platform::terminal::run_in_terminal(None, &signin.program, &args)
            .await
            .map_err(|error| crate::tr!(works::no_terminal, error = error))
    }

    /// How the agent's sign-in is now. `refused`: a session of it was just refused, whatever the program says of itself.
    pub async fn signin_now(&self, agent: &str, refused: bool) -> Option<SigninNow> {
        let signin = self.harness(agent)?.signin()?;
        let said = signin.said().await;
        let needed = {
            let mut before = locked(&self.signin_refused);
            if refused {
                !anew(before.entry(agent.to_string()).or_insert_with(|| said.clone()), &said)
            } else {
                before.remove(agent);
                said.signed_in == Some(false)
            }
        };
        Some(SigninNow { signed_in: said.signed_in, signed_until: said.until(), needed })
    }

    /// Whether a work of this agent can wait for its sign-in here.
    pub(super) fn waits_signin(harness: &dyn Harness) -> Option<Signin> {
        harness.signin().filter(|_| harness.signs_in())
    }

    /// The person is asked «Открыть вход?», then the wait: until the program says it is signed in, or «Продолжить» is
    /// pressed. False: stopped meanwhile.
    pub(super) async fn wait_signin(
        &self,
        id: &str,
        record: &mut Record,
        signin: &Signin,
        harness: &dyn Harness,
        going: &Going,
    ) -> bool {
        record.state = State::Waiting;
        record.wait_until = None;
        self.keep(record);
        *locked(&going.doing) = Some(FolderDoing::WaitsSignin);
        self.tell(PortEvent::Signin { id: id.to_string(), agent: harness.title() });
        let (began, before) = (now_ms(), signin.said().await);
        let mut asked = began;
        let signed = loop {
            tokio::select! {
                _ = tokio::time::sleep(EVERY) => {}
                _ = going.nudge.notified() => break true,
                _ = going.stop.cancelled() => break false,
            }
            let now = now_ms();
            let soon = now.saturating_sub(began.max(self.signin_at.load(Ordering::Relaxed))) < SOON;
            if !soon && now.saturating_sub(asked) < LATER {
                continue;
            }
            asked = now;
            if anew(&before, &signin.said().await) {
                break true;
            }
        };
        if signed {
            self.refresh_model(record);
            record.state = State::Working;
            self.keep(record);
            *locked(&going.doing) = Some(FolderDoing::Begins);
            self.tell(PortEvent::Goes { id: id.to_string() });
        }
        signed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_in_is_anew_only_when_the_program_says_another_yes() {
        let said = |signed_in, text: &str| Said { signed_in, text: text.into() };
        let (out, yes) = (said(Some(false), "{}"), said(Some(true), r#"{"loginExpiresAt": "2026-12-27T10:00:00Z"}"#));
        assert!(anew(&out, &yes));
        assert!(!anew(&yes, &yes), "the same yes was refused by the service");
        assert!(anew(&yes, &said(Some(true), r#"{"loginExpiresAt": 1799000000}"#)));
        assert!(!anew(&out, &Said::default()), "no answer is no yes");
        assert_eq!(yes.until(), Some(1_798_365_600_000));
        assert_eq!(until_in(r#"{"loginExpiresAt": 1799000000}"#), Some(1_799_000_000_000));
        assert_eq!(until_in(r#"{"loginExpiresAt": null}"#), None);
    }
}
