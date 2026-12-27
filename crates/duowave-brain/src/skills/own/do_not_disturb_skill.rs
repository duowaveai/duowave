//! The do-not-disturb mode (set_do_not_disturb_directive, from the wiki: field numbers assumed, not yet verified).
//!
//! The gateway also remembers the mode as people set it: by voice (`note`, from the router: every «не беспокоить» passes
//! there, whoever serves it) or by the switch in «Время и расписание» (outbox/routes.rs), so that apps keep quiet in it: speech without a request (`system/voice` → `say`,
//! links/plugins.rs) is not said while it is on. The station tells nothing of the mode itself, so a mode switched off
//! elsewhere (its button, Yandex's app) is not seen: the remembered «on» lapses after `LAPSE`.

use std::sync::atomic::{AtomicU64, Ordering};

use futures::future::BoxFuture;

use crate::ear::Command;
use crate::skills::capabilities::{CapabilityName, Intent};
use crate::skills::commands;
use crate::skills::skill::{ExecutionContext, Outcome, OwnSkill};

/// How long a remembered «on» holds without a word: a night and a little more.
const LAPSE_MS: u64 = 12 * 3_600_000;

/// When the mode was switched on, in ms since the epoch; 0 — off.
static ON_SINCE: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |at| at.as_millis() as u64)
}

/// The mode was set, by voice or in the panel: on or off.
pub fn note(on: bool) {
    ON_SINCE.store(if on { now_ms().max(1) } else { 0 }, Ordering::SeqCst);
}

/// Whether the mode is on as far as the gateway knows: set and not lapsed.
pub fn is_on() -> bool {
    on_at(ON_SINCE.load(Ordering::SeqCst), now_ms())
}

/// Until when the mode holds as far as the gateway knows: its lapse; none — off.
pub fn until() -> Option<u64> {
    let since = ON_SINCE.load(Ordering::SeqCst);
    on_at(since, now_ms()).then_some(since + LAPSE_MS)
}

fn on_at(since: u64, now: u64) -> bool {
    since != 0 && now.saturating_sub(since) < LAPSE_MS
}

pub struct DoNotDisturbSkill;

impl OwnSkill for DoNotDisturbSkill {
    fn capability(&self) -> CapabilityName {
        CapabilityName::DoNotDisturb
    }

    fn verified(&self, _intent: &Intent) -> bool {
        false
    }

    fn execute<'a>(
        &'a self,
        intent: &'a Intent,
        context: &'a ExecutionContext,
    ) -> BoxFuture<'a, anyhow::Result<Outcome>> {
        Box::pin(async move {
            let language = context.language.as_str();
            match intent.action.as_str() {
                "on" => Ok(Outcome::said(commands::say(language, "dnd.on", &[]), vec![Command::DoNotDisturb(true)])),
                "off" => Ok(Outcome::said(commands::say(language, "dnd.off", &[]), vec![Command::DoNotDisturb(false)])),
                other => anyhow::bail!("do_not_disturb: unknown action {other}"),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn the_remembered_mode_lapses() {
        assert!(!on_at(0, 1_000));
        assert!(on_at(1_000, 1_000 + 3_600_000));
        assert!(!on_at(1_000, 1_000 + LAPSE_MS));
    }

    #[tokio::test]
    async fn says_the_mode_in_the_language_of_the_phrase() {
        let mut context = ExecutionContext::new("h:test", Utc::now());
        let said = |outcome: Outcome| (outcome.speech, outcome.commands);
        let on = DoNotDisturbSkill.execute(&Intent::new(CapabilityName::DoNotDisturb, "on"), &context).await;
        assert_eq!(
            said(on.unwrap()),
            (Some("Включаю режим «Не беспокоить».".into()), vec![Command::DoNotDisturb(true)])
        );
        context.language = "en".into();
        let on = DoNotDisturbSkill.execute(&Intent::new(CapabilityName::DoNotDisturb, "on"), &context).await;
        assert_eq!(said(on.unwrap()).0.as_deref(), Some("Turning on Do Not Disturb."));
        let off = DoNotDisturbSkill.execute(&Intent::new(CapabilityName::DoNotDisturb, "off"), &context).await;
        assert_eq!(
            said(off.unwrap()),
            (Some("Turning off Do Not Disturb.".into()), vec![Command::DoNotDisturb(false)])
        );
    }
}
