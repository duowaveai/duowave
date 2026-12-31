//! The timers the gateway keeps for an ear with no clock of its own (stage 6 of docs/plans/agent-first-decisions.md):
//! what it shows of them, how it is told to ring, and its own «Стоп». The timers themselves are the skill's, a floor
//! above (skills/own/timers_skill.rs).

use serde::Serialize;

use crate::core::identity::Principal;

/// A timer as the panel shows it: ours (with its name), the station's own, or one the gateway keeps on the computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerView {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Seconds in all.
    pub seconds: u64,
    /// Seconds left now.
    pub left: u64,
    pub paused: bool,
    /// Unix ms when it rings (a paused one: if resumed now; a ringing one: when it came due).
    pub ends_at: u64,
    /// `own` — set through us, `station` — the station's own (Yandex set it), `computer` — the gateway keeps and
    /// rings it on the computer.
    pub source: &'static str,
    /// It rings now: a timer the gateway keeps, until it is stopped.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ringing: bool,
}

/// Rings the timers the gateway keeps: the computer's voice channel, once it stands on the app's sound.
pub trait Ringer: Send + Sync {
    /// The device's timers now, the ringing ones marked: what the pill shows; the ring sounds while one rings.
    fn timers(&self, device: &str, timers: Vec<TimerView>);
    /// A timer came due just now: its line is said once (`line`, in the timer's language).
    fn rang(&self, device: &str, timer: &TimerView, line: &str);
}

/// The timers the gateway keeps, as an ear's own button reaches them.
pub trait KeptTimers: Send + Sync {
    /// What rings on the device stops, by whoever is at it (`speaker`); how many did.
    fn hush(&self, device: &str, speaker: Option<&Principal>, now: u64) -> usize;
}
