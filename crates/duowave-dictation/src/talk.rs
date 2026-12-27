//! What a modifier alone means as the talk key («Сказать», right ⌥ on a Mac; the owner, 26.12): tapped, it begins the
//! call or ends it; held, it is the walkie-talkie. The dictation key's presses mean other things ([`crate::gesture`]).
//!
//! The same key types letters and signs with others, so the microphone waits [`HOLD`] before it opens, and another key
//! pressed meanwhile means nothing was asked. Pure: the program's key watcher feeds the presses with their moments
//! ([`LoneKey::key`]) and calls [`LoneKey::waited`] once [`HOLD`] has passed after a press.

use std::time::{Duration, Instant};

use crate::gesture::KeyInput;

/// How long the key is held before the microphone opens, as for dictation by a modifier.
pub const HOLD: Duration = Duration::from_millis(200);

/// What to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Talk {
    /// The key went down: call [`LoneKey::waited`] with this press's number after [`HOLD`].
    Wait(u64),
    /// It is held: the microphone opens.
    Open,
    /// It came up after so long: the held phrase goes.
    Close(Duration),
    /// It came up before the microphone opened: a tap, this long.
    Tap(Duration),
    /// Another key was pressed after the microphone opened: what it heard is dropped.
    Drop,
}

/// One modifier's presses.
#[derive(Debug, Default)]
pub struct LoneKey {
    /// The press going on: its number, when it went down, whether the microphone is open.
    down: Option<(u64, Instant, bool)>,
    presses: u64,
}

impl LoneKey {
    pub fn key(&mut self, input: KeyInput, now: Instant) -> Option<Talk> {
        match input {
            KeyInput::Down => {
                self.presses += 1;
                self.down = Some((self.presses, now, false));
                Some(Talk::Wait(self.presses))
            }
            KeyInput::Up => {
                let (_, since, open) = self.down.take()?;
                let held = now.saturating_duration_since(since);
                Some(if open { Talk::Close(held) } else { Talk::Tap(held) })
            }
            KeyInput::Other | KeyInput::Escape => {
                let (_, _, open) = self.down.take()?;
                open.then_some(Talk::Drop)
            }
        }
    }

    /// [`HOLD`] has passed after the press `press`.
    pub fn waited(&mut self, press: u64) -> Option<Talk> {
        let (number, _, open) = self.down.as_mut()?;
        if *number != press || *open {
            return None;
        }
        *open = true;
        Some(Talk::Open)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn a_tap_is_told_from_a_hold() {
        let (mut key, start) = (LoneKey::default(), Instant::now());
        assert_eq!(key.key(KeyInput::Down, start), Some(Talk::Wait(1)));
        assert_eq!(key.key(KeyInput::Up, start + ms(90)), Some(Talk::Tap(ms(90))));
        assert_eq!(key.waited(1), None, "the tap is over");
        assert_eq!(key.key(KeyInput::Down, start + ms(1_000)), Some(Talk::Wait(2)));
        assert_eq!(key.waited(1), None, "another press's wait");
        assert_eq!(key.waited(2), Some(Talk::Open));
        assert_eq!(key.key(KeyInput::Up, start + ms(3_000)), Some(Talk::Close(ms(2_000))), "measured from the press");
    }

    #[test]
    fn a_letter_typed_with_it_asks_for_nothing() {
        let (mut key, start) = (LoneKey::default(), Instant::now());
        key.key(KeyInput::Down, start);
        assert_eq!(key.key(KeyInput::Other, start + ms(80)), None, "«—» typed quickly: no microphone at all");
        assert_eq!(key.waited(1), None);
        assert_eq!(key.key(KeyInput::Up, start + ms(120)), None);
        key.key(KeyInput::Down, start + ms(500));
        key.waited(2);
        assert_eq!(
            key.key(KeyInput::Other, start + ms(900)),
            Some(Talk::Drop),
            "typed slowly: what was heard is dropped"
        );
        assert_eq!(key.key(KeyInput::Other, start + ms(950)), None);
        assert_eq!(key.key(KeyInput::Up, start + ms(1_000)), None);
        assert_eq!(key.key(KeyInput::Other, start + ms(2_000)), None, "another key alone means nothing");
    }
}
