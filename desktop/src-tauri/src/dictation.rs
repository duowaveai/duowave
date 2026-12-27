//! Dictation's hands (docs/plans/dictation.md, Д2–Д4): the gateway decides what a press means and what to do with the
//! sound and the text (crates/duowave-pc/src/dictation); this app gives it the key from any program, the microphone,
//! the field under the cursor, the paste, the sounds, the computer's mute and the pill. The heavy parts are the hearing
//! core's: the key tap, the insertion and the sounds (`duowave-dictation`), the microphone (`duowave-capture`).
//!
//! - A combination (⌥⇧Space) is registered with the system through the global-shortcut plugin, as «Сказать» is. It
//!   needs no permission, so it keeps working when macOS forgot Accessibility after an update of an ad-hoc signed
//!   build; the text then goes to the clipboard.
//! - A modifier alone (right ⌥, fn) needs a keyboard tap (handy-keys): Accessibility on a Mac.

use std::collections::HashMap;
use std::sync::mpsc as std_mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use duowave::computer::dictation::port::{
    DictationPort, Field, KeyInput, KeyKind, Listening, Microphone, Outcome, Output, Presses, Sound, Tone,
};
use duowave_dictation::insertion::{self, Options, Target};
use duowave_dictation::keyboard::{DictationKey, KeyError, KeyWatch};
use duowave_dictation::sounds::{self, OutputMute};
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
/// The computer's sound muted for a dictation.
static MUTE: OutputMute = OutputMute::new();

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
    /// The fields remembered at the key's presses, by dictation: an insertion goes there only if the cursor is still in
    /// it. More than one while the next dictation began before the last one's text was in.
    targets: Mutex<HashMap<u64, Arc<Target>>>,
}

impl AppDictation {
    pub fn new(app: AppHandle) -> Arc<AppDictation> {
        Arc::new(AppDictation {
            app,
            watching: Mutex::new(Watching::Nothing),
            targets: Mutex::new(HashMap::new()),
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

/// Whether the combination registered now is this one.
#[cfg(not(target_os = "macos"))]
pub fn is_key(shortcut: &Shortcut) -> bool {
    lock(&SHORTCUT)
        .as_ref()
        .is_some_and(|(ours, _)| ours.id() == shortcut.id())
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

    fn bluetooth(&self) -> bool {
        self.0.device().bluetooth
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
                let registered = self.on_main(move |app| {
                    // ⌥Space may stand in for a talk key that waits for Accessibility: a key a person switched on
                    // goes before it.
                    crate::hotkey::yield_spare(app, &shortcut);
                    app.global_shortcut().register(shortcut).map_err(|e| e.to_string())
                });
                match registered {
                    Some(Err(why)) => {
                        *lock(&SHORTCUT) = None;
                        self.note(&format!("dictation: the key {key} is not registered: {why}"));
                        return Err(t(
                            "это сочетание занято другой программой или клавишей разговора. Выберите другое",
                            "another program or the talk key holds this combination. Choose another",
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

    fn field(&self, dictation: u64) -> Field {
        let target = Target::now();
        let field = target.field();
        lock(&self.targets).insert(dictation, Arc::new(target));
        field
    }

    fn same_field(&self, one: u64, other: u64) -> Option<bool> {
        let (one, other) = {
            let targets = lock(&self.targets);
            (targets.get(&one)?.clone(), targets.get(&other)?.clone())
        };
        one.same(&other)
    }

    fn forget(&self, dictation: u64) {
        lock(&self.targets).remove(&dictation);
    }

    fn insert(&self, dictation: u64, text: &str, typing: bool) -> Outcome {
        // Not under the lock: the insertion takes a moment, and the next dictation's field is remembered meanwhile.
        let target = lock(&self.targets).get(&dictation).cloned();
        match target {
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

    fn tone(&self, tone: Tone, sound: &Sound) -> Duration {
        play(tone, sound)
    }

    fn outputs(&self) -> Vec<Output> {
        sounds::outputs()
            .into_iter()
            .map(|device| Output {
                id: device.id,
                name: device.name,
                default: device.default,
            })
            .collect()
    }

    fn mute_output(&self, on: bool) {
        if on {
            MUTE.mute();
        } else {
            MUTE.restore();
        }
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

/// The sound of `tone` as chosen; how long it plays. With the system's output a Mac plays it through the computer's
/// own audio port, as «Сказать»'s tones; a chosen output, and every other system, through the hearing core's player.
fn play(tone: Tone, sound: &Sound) -> Duration {
    let clip = sounds::clip(tone).at(sound.volume);
    let length = clip.length();
    if sound.output.is_none() {
        if let Some(port) = duowave::ear::port::port() {
            tauri::async_runtime::spawn(port.play(clip.pcm(), clip.rate));
            return length;
        }
    }
    sounds::play(clip, sound.output.as_deref());
    length
}
