//! Dictation's hands (docs/plans/dictation.md, Д2–Д4): the gateway decides what a press means and what to do with the
//! sound and the text (crates/duowave-pc/src/dictation); this app gives it the key from any program, the microphone,
//! the field under the cursor, the paste, the tones and the pill. The heavy parts are the hearing core's: the key tap
//! and the insertion (`duowave-dictation`), the microphone (`duowave-capture`).
//!
//! - A combination (⌥⇧Space) is registered with the system through the global-shortcut plugin, as «Сказать» is. It
//!   needs no permission, so it keeps working when macOS forgot Accessibility after an update of an ad-hoc signed
//!   build; the text then goes to the clipboard.
//! - A modifier alone (right ⌥, fn) needs a keyboard tap (handy-keys): Accessibility on a Mac.

use std::sync::mpsc as std_mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use duowave::computer::dictation::port::{
    DictationPort, Field, KeyInput, KeyKind, Listening, Microphone, Outcome, Presses, Tone,
};
use duowave_dictation::insertion::{self, Options, Target};
use duowave_dictation::keyboard::{DictationKey, KeyError, KeyWatch};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tokio::sync::mpsc;

use crate::engine::Gateway;
use crate::lang::t;

/// How the key is watched now.
enum Watching {
    Nothing,
    /// A modifier alone: the keyboard tap.
    Tap(KeyWatch),
    /// A combination registered with the system.
    Shortcut(Shortcut),
}

/// The combination registered now and where its presses go: the global-shortcut plugin hands every key to
/// hotkey.rs, which asks here first.
static SHORTCUT: Mutex<Option<(Shortcut, Presses)>> = Mutex::new(None);
/// Where Escape goes while a dictation by a combination holds it.
static ESCAPE: Mutex<Option<Presses>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// This computer's microphones, as dictation and call notes list them.
pub fn microphones() -> Vec<Microphone> {
    duowave_capture::input_devices()
        .map(|devices| {
            devices
                .into_iter()
                .map(|device| Microphone {
                    id: device.id,
                    name: device.name,
                    built_in: device.built_in,
                    bluetooth: device.bluetooth,
                    default: device.default,
                })
                .collect()
        })
        .unwrap_or_default()
}

pub struct AppDictation {
    app: AppHandle,
    watching: Mutex<Watching>,
    /// The field remembered at the key's press: the insertion goes there only if the cursor is still in it.
    target: Mutex<Option<Target>>,
}

impl AppDictation {
    pub fn new(app: AppHandle) -> Arc<AppDictation> {
        Arc::new(AppDictation {
            app,
            watching: Mutex::new(Watching::Nothing),
            target: Mutex::new(None),
        })
    }

    /// Runs on the main thread and waits for it a little: the plugin registers keys there. Never called from the
    /// main thread itself (the gateway calls the port from its own).
    fn on_main<T: Send + 'static>(&self, work: impl FnOnce(&AppHandle) -> T + Send + 'static) -> Option<T> {
        let (sender, receiver) = std_mpsc::channel();
        let app = self.app.clone();
        self.app
            .run_on_main_thread(move || {
                let _ = sender.send(work(&app));
            })
            .ok()?;
        receiver.recv_timeout(Duration::from_secs(3)).ok()
    }

    fn note(&self, line: &str) {
        self.app.state::<Arc<Gateway>>().note(line);
    }

    fn stop_watching(&self) {
        let old = std::mem::replace(&mut *lock(&self.watching), Watching::Nothing);
        match old {
            Watching::Nothing => {}
            // Dropping the tap stops its thread.
            Watching::Tap(watch) => drop(watch),
            Watching::Shortcut(shortcut) => {
                *lock(&SHORTCUT) = None;
                self.on_main(move |app| app.global_shortcut().unregister(shortcut));
            }
        }
    }
}

/// A press of a registered key (hotkey.rs): true when it was dictation's.
pub fn shortcut(shortcut: &Shortcut, state: ShortcutState) -> bool {
    if crate::strip::is_escape(shortcut) {
        let escape = lock(&ESCAPE).clone();
        return match escape {
            Some(presses) => {
                if state == ShortcutState::Pressed {
                    presses(KeyInput::Escape);
                }
                true
            }
            None => false,
        };
    }
    let registered = lock(&SHORTCUT).clone();
    match registered {
        Some((ours, presses)) if ours.id() == shortcut.id() => {
            presses(if state == ShortcutState::Pressed {
                KeyInput::Down
            } else {
                KeyInput::Up
            });
            true
        }
        _ => false,
    }
}

fn key_problem(error: &KeyError) -> String {
    match error {
        KeyError::Types(_) => t(
            "эта клавиша печатает. Выберите сочетание с ⌘, ⌥ или ⌃, клавишу F13–F20 или одну правую ⌥, ⌘, ⌃",
            "this key types. Choose a combination with Cmd, Alt or Ctrl, a key F13–F20, or a right Alt, Cmd or Ctrl alone",
        )
        .to_string(),
        KeyError::Unreadable(..) => t("такой клавиши приложение не знает", "the app does not know this key").to_string(),
        KeyError::NoPermission => t(
            "одной клавише нужен «Универсальный доступ». Разрешите его или выберите сочетание",
            "a key alone needs Accessibility. Allow it or choose a combination",
        )
        .to_string(),
        KeyError::Watch(problem) => problem.clone(),
    }
}

/// An open microphone of the hearing core.
struct Open(duowave_capture::Microphone);

impl Listening for Open {
    fn name(&self) -> String {
        self.0.device().name.clone()
    }

    fn fell_back(&self) -> bool {
        self.0.fell_back()
    }
}

impl DictationPort for AppDictation {
    fn key_kind(&self, key: &str) -> Result<KeyKind, String> {
        DictationKey::parse(key)
            .map(|key| key.kind())
            .map_err(|error| key_problem(&error))
    }

    fn watch(&self, key: Option<&str>, presses: Presses) -> Result<(), String> {
        self.stop_watching();
        let Some(key) = key else { return Ok(()) };
        let parsed = DictationKey::parse(key).map_err(|error| key_problem(&error))?;
        // The pill's page is made now, hidden, so it is ready at the first press.
        crate::pill::prepare(&self.app);
        match parsed.kind() {
            KeyKind::Modifier => {
                let watch =
                    KeyWatch::start(parsed, move |input| presses(input)).map_err(|error| key_problem(&error))?;
                *lock(&self.watching) = Watching::Tap(watch);
            }
            KeyKind::Combination => {
                let shortcut = crate::hotkey::shortcut_of(key).ok_or_else(|| {
                    t("такой клавиши приложение не знает", "the app does not know this key").to_string()
                })?;
                *lock(&SHORTCUT) = Some((shortcut, presses));
                let registered =
                    self.on_main(move |app| app.global_shortcut().register(shortcut).map_err(|e| e.to_string()));
                match registered {
                    Some(Err(why)) => {
                        *lock(&SHORTCUT) = None;
                        self.note(&format!("dictation: the key {key} is not registered: {why}"));
                        return Err(t(
                            "это сочетание занято другой программой или «Сказать». Выберите другое",
                            "another program or «Сказать» holds this combination. Choose another",
                        )
                        .to_string());
                    }
                    Some(Ok(())) => *lock(&self.watching) = Watching::Shortcut(shortcut),
                    // The main thread was busy (the app's start): the registration is made when it gets to it.
                    None => {
                        self.note(&format!(
                            "dictation: the key {key} is registered later, the main thread was busy"
                        ));
                        *lock(&self.watching) = Watching::Shortcut(shortcut);
                    }
                }
            }
        }
        Ok(())
    }

    fn hold_escape(&self, on: bool) {
        let watching = lock(&self.watching);
        match &*watching {
            Watching::Tap(watch) => watch.hold_escape(on),
            Watching::Shortcut(_) => {
                drop(watching);
                // The presses of the combination are where Escape goes too.
                let presses = lock(&SHORTCUT).as_ref().map(|(_, presses)| presses.clone());
                *lock(&ESCAPE) = if on { presses } else { None };
                let app = self.app.clone();
                let _ = self
                    .app
                    .run_on_main_thread(move || crate::hotkey::hold_escape(&app, crate::hotkey::DICTATION, on));
            }
            Watching::Nothing => {}
        }
    }

    fn listen(&self, microphone: Option<&str>, frames: mpsc::Sender<Vec<i16>>) -> Result<Box<dyn Listening>, String> {
        let choice = match microphone {
            Some(id) => duowave_capture::Choice::Named(id.to_string()),
            None => duowave_capture::Choice::Automatic,
        };
        // The audio thread never waits: a frame the dictation cannot take now is dropped.
        let open = duowave_capture::Microphone::open(&choice, move |frame| {
            let _ = frames.try_send(frame.pcm);
        })
        .map_err(|error| error.to_string())?;
        Ok(Box::new(Open(open)))
    }

    fn microphones(&self) -> Vec<Microphone> {
        microphones()
    }

    fn field(&self) -> Field {
        let target = Target::now();
        let field = target.field();
        *lock(&self.target) = Some(target);
        field
    }

    fn insert(&self, text: &str, typing: bool) -> Outcome {
        match lock(&self.target).take() {
            Some(target) => insertion::insert(text, &target, &Options { typing }),
            // No field was remembered: the text waits in the clipboard.
            None => match insertion::copy(text) {
                Ok(()) => Outcome::Copied,
                Err(_) => Outcome::Failed,
            },
        }
    }

    fn copy(&self, text: &str) -> Result<(), String> {
        insertion::copy(text)
    }

    fn trusted(&self) -> bool {
        insertion::trusted()
    }

    fn ask_trust(&self) {
        ask_trust();
    }

    fn tone(&self, tone: Tone) {
        play(tone);
    }

    fn pill(&self, show: bool) {
        crate::pill::show(&self.app, show);
    }
}

/// The system's question about Accessibility (macOS): its window with «Открыть Системные настройки».
#[cfg(target_os = "macos")]
fn ask_trust() {
    use core_foundation::base::TCFType;
    use core_foundation::boolean::CFBoolean;
    use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
    use core_foundation::string::{CFString, CFStringRef};

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
        static kAXTrustedCheckOptionPrompt: CFStringRef;
    }
    // SAFETY: the key is the system's constant; the dictionary lives through the call.
    unsafe {
        let key = CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt);
        let options = CFDictionary::from_CFType_pairs(&[(key.as_CFType(), CFBoolean::true_value().as_CFType())]);
        AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef());
    }
}

#[cfg(not(target_os = "macos"))]
fn ask_trust() {}

/// The tones, through the computer's own audio port (a Mac); elsewhere the pill is the sign.
fn play(tone: Tone) {
    let Some(port) = duowave::ear::port::port() else { return };
    let samples = tones::of(tone);
    tauri::async_runtime::spawn(port.play(samples, tones::RATE));
}

mod tones {
    use duowave::computer::dictation::port::Tone;

    pub const RATE: u32 = 16_000;

    fn tone(hz: f64, ms: u64, gap_ms: u64) -> Vec<i16> {
        let count = (u64::from(RATE) * ms / 1000) as usize;
        let fade = (RATE as usize / 200).min(count / 2).max(1);
        let mut samples: Vec<i16> = (0..count)
            .map(|i| {
                let t = i as f64 / f64::from(RATE);
                let edge = (i.min(count - 1 - i) as f64 / fade as f64).min(1.0);
                (0.15 * edge * (std::f64::consts::TAU * hz * t).sin() * 32767.0) as i16
            })
            .collect();
        samples.extend(std::iter::repeat_n(0, (u64::from(RATE) * gap_ms / 1000) as usize));
        samples
    }

    /// Higher than «Сказать»'s tones (660 and 880 Hz), so the two are told apart by ear.
    pub fn of(tone_of: Tone) -> Vec<i16> {
        match tone_of {
            Tone::Start => [tone(880.0, 60, 20), tone(1175.0, 80, 0)].concat(),
            Tone::Stop => [tone(1175.0, 60, 20), tone(880.0, 80, 0)].concat(),
            Tone::Soon => [tone(988.0, 70, 70), tone(988.0, 70, 0)].concat(),
            Tone::Nothing => tone(392.0, 140, 0),
        }
    }
}
