//! What the dictation key's presses mean (docs/plans/dictation.md, Д1 and Д2). Pure: the program's key watcher feeds
//! the presses with their moments ([`Gestures::key`]) and calls [`Gestures::tick`] by [`Gestures::deadline`]; the
//! answers say when to open the microphone, when to finish and when to drop the dictation.
//!
//! - **A modifier alone** (right ⌥, fn): held past [`Timing::hold`], it dictates until released. A tap alone opens
//!   nothing, since a modifier is often tapped by accident; two taps within [`Timing::double`] dictate hands-free, and
//!   the next press finishes.
//! - **A combination** (⌥⇧Space): held, it dictates at once; released within [`Timing::short`], the dictation goes on
//!   hands-free, and the next press finishes.
//! - Another key pressed while the dictation key is held means the key was part of a shortcut (⌥ + a letter): the
//!   dictation is dropped silently. Esc drops it too.

use std::time::{Duration, Instant};

/// What kind of key the person chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    /// A modifier alone: right ⌥, fn, right ⌘…
    Modifier,
    /// A combination: ⌥⇧Space, ⌃⇧Space…
    Combination,
}

/// What the keyboard did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyInput {
    /// The dictation key went down (a repeat of a held key is not a new press).
    Down,
    /// The dictation key went up.
    Up,
    /// Another key went down.
    Other,
    /// Esc went down.
    Escape,
}

/// How a dictation listens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// While the key is held.
    Hold,
    /// Until the key is pressed again (or the stop button, or the ceiling).
    HandsFree,
}

/// What to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    /// Open the microphone and dictate.
    Start(Mode),
    /// A held dictation goes on hands-free.
    HandsFree,
    /// Finish: the tail, the last piece, the insertion.
    Finish,
    /// Drop the dictation: nothing is inserted, its sound is dropped.
    Cancel(Cancelled),
}

/// Why a dictation was dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cancelled {
    Escape,
    /// Another key went down while the dictation key was held.
    Shortcut,
}

/// The gestures' times.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// How long a modifier is held before the microphone opens.
    pub hold: Duration,
    /// The longest wait between the two taps of a modifier.
    pub double: Duration,
    /// A combination released sooner goes hands-free.
    pub short: Duration,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing {
            hold: Duration::from_millis(200),
            double: Duration::from_millis(400),
            short: Duration::from_millis(600),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Quiet,
    /// A modifier is down, not long enough yet to open the microphone.
    Pressed {
        since: Instant,
    },
    /// A modifier was tapped once: a second press soon dictates hands-free.
    Tapped {
        at: Instant,
    },
    /// Dictating while the key is held.
    Holding {
        since: Instant,
    },
    /// Dictating hands-free; `down`: the press that started it (or switched to it) is still held, so its release means
    /// nothing.
    HandsFree {
        down: bool,
    },
    /// The dictation ended while the key is down: its release means nothing.
    Spent,
}

/// One key's gestures.
#[derive(Debug, Clone)]
pub struct Gestures {
    kind: KeyKind,
    timing: Timing,
    state: State,
}

impl Gestures {
    pub fn new(kind: KeyKind, timing: Timing) -> Gestures {
        Gestures { kind, timing, state: State::Quiet }
    }

    pub fn kind(&self) -> KeyKind {
        self.kind
    }

    /// Whether a dictation is on (the microphone is open).
    pub fn dictating(&self) -> bool {
        matches!(self.state, State::Holding { .. } | State::HandsFree { .. })
    }

    /// A key's press or release.
    pub fn key(&mut self, input: KeyInput, at: Instant) -> Option<Gesture> {
        let (state, gesture) = match (self.kind, self.state, input) {
            (_, State::Spent, KeyInput::Up) => (State::Quiet, None),
            (_, State::Spent, _) => (State::Spent, None),

            (KeyKind::Modifier, State::Quiet, KeyInput::Down) => (State::Pressed { since: at }, None),
            (KeyKind::Modifier, State::Pressed { since }, KeyInput::Up) => {
                if at.duration_since(since) >= self.timing.hold {
                    // Held long enough, but no tick came in between: it is a short dictation, not a tap.
                    (State::Quiet, None)
                } else {
                    (State::Tapped { at }, None)
                }
            }
            (KeyKind::Modifier, State::Pressed { .. }, KeyInput::Other | KeyInput::Escape) => (State::Spent, None),
            (KeyKind::Modifier, State::Tapped { at: tapped }, KeyInput::Down) => {
                if at.duration_since(tapped) <= self.timing.double {
                    (State::HandsFree { down: true }, Some(Gesture::Start(Mode::HandsFree)))
                } else {
                    (State::Pressed { since: at }, None)
                }
            }
            (KeyKind::Modifier, State::Tapped { .. }, KeyInput::Other | KeyInput::Escape) => (State::Quiet, None),

            (KeyKind::Combination, State::Quiet, KeyInput::Down) => {
                (State::Holding { since: at }, Some(Gesture::Start(Mode::Hold)))
            }
            (KeyKind::Combination, State::Holding { since }, KeyInput::Up) => {
                if at.duration_since(since) < self.timing.short {
                    (State::HandsFree { down: false }, Some(Gesture::HandsFree))
                } else {
                    (State::Quiet, Some(Gesture::Finish))
                }
            }

            (KeyKind::Modifier, State::Holding { .. }, KeyInput::Up) => (State::Quiet, Some(Gesture::Finish)),
            (_, State::Holding { .. }, KeyInput::Other) => (State::Spent, Some(Gesture::Cancel(Cancelled::Shortcut))),
            (_, State::Holding { .. }, KeyInput::Escape) => (State::Spent, Some(Gesture::Cancel(Cancelled::Escape))),

            (_, State::HandsFree { down: true }, KeyInput::Up) => (State::HandsFree { down: false }, None),
            (_, State::HandsFree { down: false }, KeyInput::Down) => (State::Spent, Some(Gesture::Finish)),
            (_, State::HandsFree { down }, KeyInput::Escape) => {
                (if down { State::Spent } else { State::Quiet }, Some(Gesture::Cancel(Cancelled::Escape)))
            }

            (_, state, _) => (state, None),
        };
        self.state = state;
        gesture
    }

    /// Time passing: a held modifier opens the microphone, a lone tap is forgotten.
    pub fn tick(&mut self, now: Instant) -> Option<Gesture> {
        match self.state {
            State::Pressed { since } if now.duration_since(since) >= self.timing.hold => {
                self.state = State::Holding { since };
                Some(Gesture::Start(Mode::Hold))
            }
            State::Tapped { at } if now.duration_since(at) > self.timing.double => {
                self.state = State::Quiet;
                None
            }
            _ => None,
        }
    }

    /// When [`Gestures::tick`] has something to do; None: nothing waits on time.
    pub fn deadline(&self) -> Option<Instant> {
        match self.state {
            State::Pressed { since } => Some(since + self.timing.hold),
            State::Tapped { at } => Some(at + self.timing.double + Duration::from_millis(1)),
            _ => None,
        }
    }

    /// The dictation ended by itself or from outside (the stop button, the ceiling, a failure): a key still held
    /// is let go of without meaning anything.
    pub fn ended(&mut self, key_down: bool) {
        self.state = if key_down { State::Spent } else { State::Quiet };
    }

    /// Whether the key is down, as these gestures know it.
    pub fn key_down(&self) -> bool {
        matches!(
            self.state,
            State::Pressed { .. } | State::Holding { .. } | State::HandsFree { down: true } | State::Spent
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    #[test]
    fn a_held_modifier_dictates_after_a_moment_until_it_is_let_go() {
        let t = Instant::now();
        let mut keys = Gestures::new(KeyKind::Modifier, Timing::default());
        assert_eq!(keys.key(KeyInput::Down, t), None, "a press alone opens nothing yet");
        assert_eq!(keys.deadline(), Some(ms(t, 200)));
        assert_eq!(keys.tick(ms(t, 150)), None);
        assert_eq!(keys.tick(ms(t, 200)), Some(Gesture::Start(Mode::Hold)));
        assert!(keys.dictating());
        assert_eq!(keys.key(KeyInput::Up, ms(t, 3000)), Some(Gesture::Finish));
        assert!(!keys.dictating());
    }

    #[test]
    fn a_tap_of_a_modifier_opens_nothing_and_two_taps_dictate_hands_free() {
        let t = Instant::now();
        let mut keys = Gestures::new(KeyKind::Modifier, Timing::default());
        keys.key(KeyInput::Down, t);
        assert_eq!(keys.key(KeyInput::Up, ms(t, 80)), None);
        assert_eq!(keys.tick(ms(t, 600)), None, "a lone tap is forgotten");
        assert!(!keys.dictating());

        keys.key(KeyInput::Down, ms(t, 1000));
        keys.key(KeyInput::Up, ms(t, 1080));
        assert_eq!(keys.key(KeyInput::Down, ms(t, 1300)), Some(Gesture::Start(Mode::HandsFree)));
        assert_eq!(keys.key(KeyInput::Up, ms(t, 1380)), None, "the second tap's release means nothing");
        assert_eq!(keys.key(KeyInput::Other, ms(t, 5000)), None, "typing elsewhere does not stop it");
        assert_eq!(keys.key(KeyInput::Down, ms(t, 60_000)), Some(Gesture::Finish), "the next press finishes");
        assert_eq!(keys.key(KeyInput::Up, ms(t, 60_100)), None);
        assert_eq!(keys.key(KeyInput::Down, ms(t, 61_000)), None, "and a new press starts afresh");
    }

    #[test]
    fn two_taps_too_far_apart_are_two_taps() {
        let t = Instant::now();
        let mut keys = Gestures::new(KeyKind::Modifier, Timing::default());
        keys.key(KeyInput::Down, t);
        keys.key(KeyInput::Up, ms(t, 50));
        assert_eq!(keys.key(KeyInput::Down, ms(t, 700)), None);
        assert_eq!(keys.tick(ms(t, 900)), Some(Gesture::Start(Mode::Hold)), "the second press is a hold of its own");
    }

    #[test]
    fn a_modifier_in_a_shortcut_is_no_dictation() {
        let t = Instant::now();
        let mut keys = Gestures::new(KeyKind::Modifier, Timing::default());
        keys.key(KeyInput::Down, t);
        assert_eq!(keys.key(KeyInput::Other, ms(t, 100)), None, "⌥ + a letter before the microphone opened");
        assert_eq!(keys.tick(ms(t, 500)), None);
        assert_eq!(keys.key(KeyInput::Up, ms(t, 600)), None);

        keys.key(KeyInput::Down, ms(t, 1000));
        keys.tick(ms(t, 1200));
        assert_eq!(keys.key(KeyInput::Other, ms(t, 1500)), Some(Gesture::Cancel(Cancelled::Shortcut)));
        assert_eq!(keys.key(KeyInput::Up, ms(t, 1600)), None, "its release means nothing");
        assert!(!keys.dictating());
    }

    #[test]
    fn esc_drops_a_dictation_held_or_hands_free() {
        let t = Instant::now();
        let mut keys = Gestures::new(KeyKind::Combination, Timing::default());
        keys.key(KeyInput::Down, t);
        assert_eq!(keys.key(KeyInput::Escape, ms(t, 500)), Some(Gesture::Cancel(Cancelled::Escape)));
        assert_eq!(keys.key(KeyInput::Up, ms(t, 900)), None);

        keys.key(KeyInput::Down, ms(t, 2000));
        assert_eq!(keys.key(KeyInput::Up, ms(t, 2100)), Some(Gesture::HandsFree));
        assert_eq!(keys.key(KeyInput::Escape, ms(t, 9000)), Some(Gesture::Cancel(Cancelled::Escape)));
        assert!(!keys.dictating());
        assert_eq!(keys.key(KeyInput::Escape, ms(t, 9100)), None, "Esc with no dictation is the other program's");
    }

    #[test]
    fn a_combination_dictates_at_once_and_a_short_press_goes_hands_free() {
        let t = Instant::now();
        let mut keys = Gestures::new(KeyKind::Combination, Timing::default());
        assert_eq!(keys.key(KeyInput::Down, t), Some(Gesture::Start(Mode::Hold)));
        assert_eq!(keys.key(KeyInput::Up, ms(t, 2000)), Some(Gesture::Finish), "a long hold finishes on release");

        assert_eq!(keys.key(KeyInput::Down, ms(t, 3000)), Some(Gesture::Start(Mode::Hold)));
        assert_eq!(keys.key(KeyInput::Up, ms(t, 3300)), Some(Gesture::HandsFree));
        assert!(keys.dictating());
        assert_eq!(keys.key(KeyInput::Down, ms(t, 20_000)), Some(Gesture::Finish));
        assert_eq!(keys.key(KeyInput::Up, ms(t, 20_100)), None);
    }

    #[test]
    fn a_dictation_ended_from_outside_leaves_a_held_key_meaning_nothing() {
        let t = Instant::now();
        let mut keys = Gestures::new(KeyKind::Combination, Timing::default());
        keys.key(KeyInput::Down, t);
        keys.ended(true);
        assert_eq!(keys.key(KeyInput::Up, ms(t, 1000)), None);
        assert_eq!(keys.key(KeyInput::Down, ms(t, 2000)), Some(Gesture::Start(Mode::Hold)));
    }
}
