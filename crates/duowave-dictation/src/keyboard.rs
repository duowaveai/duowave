//! The dictation key from any program (feature `keys`), through handy-keys (MIT, from the authors of Handy): a
//! keyboard tap on a Mac, which needs Accessibility (the permission the paste needs anyway), a low-level hook on
//! Windows (no permission), evdev on Linux (read access to `/dev/input`). The program chooses the key
//! ([`DictationKey`]; the core has no default of its own); its presses go out as [`KeyInput`]s for
//! [`crate::gesture::Gestures`], and no other key's name ever leaves this module.
//!
//! A combination is kept from the other programs (it would type there); a modifier alone is not, so it keeps working
//! in shortcuts. While a dictation is on, Esc is kept from them too ([`KeyWatch::hold_escape`]): it cancels the
//! dictation, not something in the program under the cursor.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use handy_keys::{BlockingHotkeys, Hotkey, Key, KeyEvent, KeyboardListener, Modifiers};

use crate::gesture::{KeyInput, KeyKind};

/// The keys that may be the dictation key alone: one side of a modifier, or fn.
const SINGLE: [Modifiers; 9] = [
    Modifiers::OPT_RIGHT,
    Modifiers::OPT_LEFT,
    Modifiers::CMD_RIGHT,
    Modifiers::CMD_LEFT,
    Modifiers::CTRL_RIGHT,
    Modifiers::CTRL_LEFT,
    Modifiers::SHIFT_RIGHT,
    Modifiers::SHIFT_LEFT,
    Modifiers::FN,
];

/// Keys that type nothing and may be the dictation key alone.
const QUIET_KEYS: [Key; 8] = [Key::F13, Key::F14, Key::F15, Key::F16, Key::F17, Key::F18, Key::F19, Key::F20];

/// The program's dictation key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DictationKey(Hotkey);

#[derive(Debug, thiserror::Error)]
pub enum KeyError {
    #[error("«{0}» is not a key: {1}")]
    Unreadable(String, String),
    #[error("«{0}» types text: choose a modifier alone (right ⌥, fn), F13–F20 or a combination with ⌘, ⌥ or ⌃")]
    Types(String),
    #[error("the system does not let the program watch the keyboard (Accessibility)")]
    NoPermission,
    #[error("the keyboard cannot be watched: {0}")]
    Watch(String),
}

impl DictationKey {
    /// A key as handy-keys writes it: «OptRight», «Fn», «F13», «Opt+Shift+Space».
    pub fn parse(text: &str) -> Result<DictationKey, KeyError> {
        let hotkey: Hotkey =
            text.parse().map_err(|error: handy_keys::Error| KeyError::Unreadable(text.into(), error.to_string()))?;
        let key = DictationKey(hotkey);
        match (hotkey.key, hotkey.modifiers) {
            (None, modifiers) if SINGLE.contains(&modifiers) => Ok(key),
            (Some(quiet), modifiers) if modifiers.is_empty() && QUIET_KEYS.contains(&quiet) => Ok(key),
            (Some(_), modifiers)
                if modifiers.intersects(Modifiers::CMD | Modifiers::OPT | Modifiers::CTRL | Modifiers::FN) =>
            {
                Ok(key)
            }
            _ => Err(KeyError::Types(text.into())),
        }
    }

    /// How its presses are read: a modifier alone waits a moment before the microphone opens.
    pub fn kind(&self) -> KeyKind {
        if self.0.key.is_none() {
            KeyKind::Modifier
        } else {
            KeyKind::Combination
        }
    }

    /// As handy-keys writes it, for the program's settings.
    pub fn as_text(&self) -> String {
        self.0.to_string()
    }
}

/// Reads the keyboard's events as the dictation key's presses.
#[derive(Debug)]
struct Reader {
    key: Hotkey,
    down: bool,
}

impl Reader {
    fn new(key: DictationKey) -> Reader {
        Reader { key: key.0, down: false }
    }

    fn read(&mut self, event: &KeyEvent) -> Option<KeyInput> {
        let Some(own) = self.key.key else {
            // A modifier alone: its own changes, and anything else pressed while it is held.
            if let Some(changed) = event.changed_modifier {
                if changed == self.key.modifiers {
                    return match (event.is_key_down, self.down) {
                        (true, false) => {
                            self.down = true;
                            Some(KeyInput::Down)
                        }
                        (false, true) => {
                            self.down = false;
                            Some(KeyInput::Up)
                        }
                        _ => None,
                    };
                }
                return (event.is_key_down && self.down).then_some(KeyInput::Other);
            }
            return self.other(event);
        };
        if event.key == Some(own) {
            return match (event.is_key_down, self.down) {
                (true, false) if self.key.modifiers.matches(event.modifiers) => {
                    self.down = true;
                    Some(KeyInput::Down)
                }
                (false, true) => {
                    self.down = false;
                    Some(KeyInput::Up)
                }
                _ => None,
            };
        }
        if self.down
            && event.changed_modifier.is_some()
            && !event.is_key_down
            && !self.key.modifiers.matches(event.modifiers)
        {
            // A modifier of the combination let go before its key: the combination is let go.
            self.down = false;
            return Some(KeyInput::Up);
        }
        if event.changed_modifier.is_some() {
            return None;
        }
        self.other(event)
    }

    fn other(&self, event: &KeyEvent) -> Option<KeyInput> {
        match event.key {
            Some(Key::Escape) if event.is_key_down => Some(KeyInput::Escape),
            Some(_) if event.is_key_down => Some(KeyInput::Other),
            _ => None,
        }
    }
}

/// The dictation key watched on a thread of its own, until dropped.
pub struct KeyWatch {
    running: Arc<AtomicBool>,
    blocking: Option<BlockingHotkeys>,
    thread: Option<JoinHandle<()>>,
}

fn escape() -> Hotkey {
    Hotkey { modifiers: Modifiers::empty(), key: Some(Key::Escape) }
}

impl KeyWatch {
    /// Starts watching; `on_input` is called on the watching thread for every press that matters.
    pub fn start(key: DictationKey, mut on_input: impl FnMut(KeyInput) + Send + 'static) -> Result<KeyWatch, KeyError> {
        #[cfg(target_os = "macos")]
        if !handy_keys::check_accessibility() {
            return Err(KeyError::NoPermission);
        }
        let blocking: BlockingHotkeys = Arc::new(Mutex::new(HashSet::new()));
        if key.kind() == KeyKind::Combination {
            blocking.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(key.0);
        }
        // Keeping keys from other programs needs more on Linux (/dev/uinput): without it the key is only watched.
        let (listener, blocking) = match KeyboardListener::new_with_blocking(blocking.clone()) {
            Ok(listener) => (listener, Some(blocking)),
            Err(error) => {
                tracing::warn!(target: "dictation", "the dictation key cannot be kept from other programs: {error}");
                (KeyboardListener::new().map_err(|error| KeyError::Watch(error.to_string()))?, None)
            }
        };
        let running = Arc::new(AtomicBool::new(true));
        let watching = running.clone();
        let thread = std::thread::Builder::new()
            .name("dictation-key".into())
            .spawn(move || {
                let mut reader = Reader::new(key);
                while watching.load(Ordering::SeqCst) {
                    match listener.recv_timeout(Duration::from_millis(100)) {
                        Ok(event) => {
                            if let Some(input) = reader.read(&event) {
                                on_input(input);
                            }
                        }
                        Err(handy_keys::Error::Timeout) => {}
                        Err(error) => {
                            tracing::warn!(target: "dictation", "the dictation key is no longer watched: {error}");
                            break;
                        }
                    }
                }
            })
            .map_err(|error| KeyError::Watch(error.to_string()))?;
        Ok(KeyWatch { running, blocking, thread: Some(thread) })
    }

    /// While a dictation is on, Esc cancels it and is kept from the program under the cursor.
    pub fn hold_escape(&self, on: bool) {
        let Some(blocking) = &self.blocking else { return };
        let mut set = blocking.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if on {
            set.insert(escape());
        } else {
            set.remove(&escape());
        }
    }
}

impl Drop for KeyWatch {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Whether the system lets the program watch the keyboard and press keys: Accessibility on a Mac; always elsewhere.
pub fn trusted() -> bool {
    #[cfg(target_os = "macos")]
    {
        handy_keys::check_accessibility()
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modifier(changed: Modifiers, held: Modifiers, down: bool) -> KeyEvent {
        KeyEvent { modifiers: held, key: None, is_key_down: down, changed_modifier: Some(changed) }
    }

    fn key(key: Key, held: Modifiers, down: bool) -> KeyEvent {
        KeyEvent { modifiers: held, key: Some(key), is_key_down: down, changed_modifier: None }
    }

    #[test]
    fn only_keys_that_type_nothing_may_be_the_dictation_key() {
        assert_eq!(DictationKey::parse("OptRight").unwrap().kind(), KeyKind::Modifier);
        assert_eq!(DictationKey::parse("Fn").unwrap().kind(), KeyKind::Modifier);
        assert_eq!(DictationKey::parse("F13").unwrap().kind(), KeyKind::Combination);
        assert_eq!(DictationKey::parse("Opt+Shift+Space").unwrap().kind(), KeyKind::Combination);
        assert!(matches!(DictationKey::parse("A"), Err(KeyError::Types(_))));
        assert!(matches!(DictationKey::parse("Shift+A"), Err(KeyError::Types(_))));
        assert!(matches!(DictationKey::parse("Opt"), Err(KeyError::Types(_))), "a modifier names its side");
        assert!(matches!(DictationKey::parse("Hyper+Q"), Err(KeyError::Unreadable(..))));
        assert_eq!(
            DictationKey::parse(&DictationKey::parse("OptRight").unwrap().as_text()).unwrap().as_text(),
            "OptRight"
        );
    }

    #[test]
    fn a_modifier_alone_is_read_by_its_own_side() {
        let mut reader = Reader::new(DictationKey::parse("OptRight").unwrap());
        assert_eq!(
            reader.read(&modifier(Modifiers::OPT_LEFT, Modifiers::OPT_LEFT, true)),
            None,
            "the left ⌥ is not it"
        );
        assert_eq!(reader.read(&modifier(Modifiers::OPT_LEFT, Modifiers::empty(), false)), None);
        assert_eq!(reader.read(&modifier(Modifiers::OPT_RIGHT, Modifiers::OPT_RIGHT, true)), Some(KeyInput::Down));
        assert_eq!(reader.read(&key(Key::A, Modifiers::OPT_RIGHT, true)), Some(KeyInput::Other));
        assert_eq!(
            reader.read(&modifier(Modifiers::SHIFT_LEFT, Modifiers::OPT_RIGHT | Modifiers::SHIFT_LEFT, true)),
            Some(KeyInput::Other)
        );
        assert_eq!(reader.read(&key(Key::Escape, Modifiers::OPT_RIGHT, true)), Some(KeyInput::Escape));
        assert_eq!(reader.read(&modifier(Modifiers::OPT_RIGHT, Modifiers::empty(), false)), Some(KeyInput::Up));
        assert_eq!(
            reader.read(&key(Key::A, Modifiers::empty(), false)),
            None,
            "a release of another key means nothing"
        );
    }

    #[test]
    fn a_combination_is_read_with_its_modifiers_and_repeats_mean_nothing() {
        let mut reader = Reader::new(DictationKey::parse("Opt+Shift+Space").unwrap());
        assert_eq!(reader.read(&key(Key::Space, Modifiers::OPT_LEFT, true)), None, "⌥Space is «Сказать»'s");
        let held = Modifiers::OPT_LEFT | Modifiers::SHIFT_LEFT;
        assert_eq!(reader.read(&key(Key::Space, held, true)), Some(KeyInput::Down));
        assert_eq!(reader.read(&key(Key::Space, held, true)), None, "a repeat");
        assert_eq!(reader.read(&key(Key::Space, held, false)), Some(KeyInput::Up));
        assert_eq!(reader.read(&key(Key::Space, held, true)), Some(KeyInput::Down));
        assert_eq!(
            reader.read(&modifier(Modifiers::SHIFT_LEFT, Modifiers::OPT_LEFT, false)),
            Some(KeyInput::Up),
            "⇧ let go first"
        );
        assert_eq!(reader.read(&key(Key::Space, Modifiers::OPT_LEFT, false)), None);
    }
}
