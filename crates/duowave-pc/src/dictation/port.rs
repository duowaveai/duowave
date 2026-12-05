//! What the desktop app gives dictation (docs/plans/dictation.md, Д1 `port.rs`): the hands. The gateway knows what to
//! do with the sound and the text; the app has the key, the microphone, the field under the cursor, the clipboard,
//! the tones and the pill. Set once when the app starts, like «Разрешения»' `SystemPort`. A gateway without it (Docker,
//! a server, the station) has no dictation, and the routes say so.

use std::sync::{Arc, OnceLock};

use serde::Serialize;
use tokio::sync::mpsc;

pub use duowave_dictation::field::{Field, Outcome};
pub use duowave_dictation::gesture::{KeyInput, KeyKind};

/// Where the key's presses go: the service that watches it now.
pub type Presses = Arc<dyn Fn(KeyInput) + Send + Sync>;

/// An open microphone: dropping it closes the microphone.
pub trait Listening: Send {
    /// The microphone that listens, as the system names it.
    fn name(&self) -> String;
    /// A chosen microphone was not there, and the automatic one listens instead.
    fn fell_back(&self) -> bool;
}

/// A microphone of this computer, for the settings' choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Microphone {
    pub id: String,
    pub name: String,
    pub built_in: bool,
    pub bluetooth: bool,
    pub default: bool,
}

/// The tones of a dictation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// The microphone opened.
    Start,
    /// The microphone closed.
    Stop,
    /// The ceiling is near.
    Soon,
    /// Nothing went in: dropped, not heard, a password field.
    Nothing,
}

pub trait DictationPort: Send + Sync {
    /// The key's kind, or why it cannot be the dictation key (a key that types, a name the app does not know).
    fn key_kind(&self, key: &str) -> Result<KeyKind, String>;
    /// Watches the key from any program (None: stops). Each press goes to `presses`. Err: why it cannot — another
    /// program holds the combination, Accessibility is not given for a key alone.
    fn watch(&self, key: Option<&str>, presses: Presses) -> Result<(), String>;
    /// Esc is kept from the other program while a dictation goes on: it cancels the dictation instead.
    fn hold_escape(&self, on: bool);
    /// Opens the microphone (None: the automatic one): 16 kHz mono frames go to `frames` until the handle drops.
    fn listen(&self, microphone: Option<&str>, frames: mpsc::Sender<Vec<i16>>) -> Result<Box<dyn Listening>, String>;
    /// This computer's microphones.
    fn microphones(&self) -> Vec<Microphone>;
    /// The field under the cursor now. The app remembers it as the dictation's target: the next `insert` goes there
    /// only if the cursor is still in it.
    fn field(&self) -> Field;
    /// Puts the text into the remembered field (Д4): pasted, or typed when `typing`; the outcome says where it went.
    fn insert(&self, text: &str, typing: bool) -> Outcome;
    /// Puts the text into the clipboard («Последняя диктовка» → «Скопировать»).
    fn copy(&self, text: &str) -> Result<(), String>;
    /// Whether the app may look at the field and press the paste (Accessibility on a Mac; elsewhere always).
    fn trusted(&self) -> bool;
    /// The system's question about it (a Mac: the Accessibility prompt).
    fn ask_trust(&self);
    fn tone(&self, tone: Tone);
    /// The pill on screen, or hidden.
    fn pill(&self, show: bool);
}

static PORT: OnceLock<Arc<dyn DictationPort>> = OnceLock::new();

/// The app's port, set once when it starts.
pub fn set_port(port: Arc<dyn DictationPort>) {
    let _ = PORT.set(port);
}

pub fn port() -> Option<Arc<dyn DictationPort>> {
    PORT.get().cloned()
}

#[cfg(test)]
pub mod fake {
    //! A port that remembers what was asked of it: the tests' app.

    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    pub struct State {
        pub watched: Option<String>,
        pub presses: Option<Presses>,
        pub escape_held: bool,
        pub frames: Option<mpsc::Sender<Vec<i16>>>,
        pub opened: usize,
        pub field: Option<Field>,
        pub field_at_insert: Option<Field>,
        pub same_field: bool,
        pub trusted: bool,
        pub inserted: Vec<String>,
        pub copied: Vec<String>,
        pub tones: Vec<Tone>,
        pub pill: bool,
        pub microphone_fails: bool,
    }

    pub struct FakePort(pub Mutex<State>);

    impl FakePort {
        pub fn new() -> Arc<FakePort> {
            Arc::new(FakePort(Mutex::new(State {
                field: Some(Field::Editable),
                same_field: true,
                trusted: true,
                ..State::default()
            })))
        }

        pub fn state(&self) -> std::sync::MutexGuard<'_, State> {
            self.0.lock().unwrap()
        }

        /// A press of the watched key.
        pub fn press(&self, input: KeyInput) {
            let presses = self.state().presses.clone().expect("the key is watched");
            presses(input);
        }

        pub fn frames(&self) -> Option<mpsc::Sender<Vec<i16>>> {
            self.state().frames.clone()
        }
    }

    struct Open;

    impl Listening for Open {
        fn name(&self) -> String {
            "Built-in Microphone".into()
        }

        fn fell_back(&self) -> bool {
            false
        }
    }

    impl DictationPort for FakePort {
        fn key_kind(&self, key: &str) -> Result<KeyKind, String> {
            match key {
                "OptRight" | "AltRight" | "Fn" => Ok(KeyKind::Modifier),
                "A" => Err("a key that types".into()),
                _ => Ok(KeyKind::Combination),
            }
        }

        fn watch(&self, key: Option<&str>, presses: Presses) -> Result<(), String> {
            let mut state = self.state();
            state.watched = key.map(str::to_string);
            state.presses = key.map(|_| presses);
            Ok(())
        }

        fn hold_escape(&self, on: bool) {
            self.state().escape_held = on;
        }

        fn listen(&self, _: Option<&str>, frames: mpsc::Sender<Vec<i16>>) -> Result<Box<dyn Listening>, String> {
            let mut state = self.state();
            if state.microphone_fails {
                return Err("no microphone".into());
            }
            state.frames = Some(frames);
            state.opened += 1;
            Ok(Box::new(Open))
        }

        fn microphones(&self) -> Vec<Microphone> {
            Vec::new()
        }

        fn field(&self) -> Field {
            self.state().field.unwrap_or(Field::Nothing)
        }

        fn insert(&self, text: &str, _typing: bool) -> Outcome {
            let mut state = self.state();
            let at_start = state.field.unwrap_or(Field::Nothing);
            let now = state.field_at_insert.unwrap_or(at_start);
            let plan = duowave_dictation::field::plan(at_start, now, Some(state.same_field), state.trusted);
            match plan {
                duowave_dictation::field::Plan::Paste { keep } => {
                    state.inserted.push(text.to_string());
                    if keep {
                        state.copied.push(text.to_string());
                        Outcome::InsertedKept
                    } else {
                        Outcome::Inserted
                    }
                }
                duowave_dictation::field::Plan::Clipboard(outcome) => {
                    if outcome.in_clipboard() {
                        state.copied.push(text.to_string());
                    }
                    outcome
                }
            }
        }

        fn copy(&self, text: &str) -> Result<(), String> {
            self.state().copied.push(text.to_string());
            Ok(())
        }

        fn trusted(&self) -> bool {
            self.state().trusted
        }

        fn ask_trust(&self) {}

        fn tone(&self, tone: Tone) {
            self.state().tones.push(tone);
        }

        fn pill(&self, show: bool) {
            self.state().pill = show;
        }
    }
}
