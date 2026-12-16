//! What the desktop app gives «Управление экраном» (docs/plans/touch.md, «Порт приложения»): the hands the gateway does
//! not have. Typing and «Универсальный доступ» are Dictation's (dictation/port.rs): the same code types the text, and
//! it refuses a password field. The app adds what only «Управление экраном» needs: «Запись экрана», and the pill while
//! a work acts — folded into its line, letting every click through to the app under it, and Escape stopping the work.

use std::sync::{Arc, OnceLock};

use serde::Serialize;

use crate::dictation::port::{Field, Outcome};

/// The border around the screen while a work holds it (the owner, 16.12: «чтобы было более явно»): DuoWave sees and
/// acts, or it waits for the person's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Border {
    Acting,
    Asking,
}

/// The layer over the screen while a work acts (docs/plans/touch-ux.md, «B», items 2 and 7): a badge beside the
/// pointer that clicks go through, or the dangerous question in place, beside what it would press.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    /// `acting`, `waiting`, `done`, `failed`, `held`: the badge's colour.
    pub tone: &'static str,
    /// The badge's words: the step, or the packs' `badge_*`.
    pub word: String,
    /// The dangerous question in place: the work whose question it is, and where.
    pub ask: Option<InPlace>,
    /// «Покажи»'s marks and a try's planned presses (item 8, 9): the layer covers the screen while they are up.
    pub marks: Vec<Mark>,
}

/// A mark on the layer.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    /// `circle`, `arrow`, `frame`, `label`.
    pub kind: String,
    /// Fractions of the main screen from the top left; None — in the row of labels at the top.
    pub at: Option<(f64, f64)>,
    /// A frame's size, or an arrow's way, in fractions.
    pub span: Option<(f64, f64)>,
    pub label: String,
}

impl Mark {
    /// Words with no place: in the row at the top.
    pub fn label(text: String) -> Mark {
        Mark { kind: "label".into(), at: None, span: None, label: text }
    }
}

/// Where the dangerous question stands.
#[derive(Debug, Clone, PartialEq)]
pub struct InPlace {
    /// The work's id: the page shows its question card and answers it by a tap.
    pub work: String,
    /// The press's point as fractions of the main screen (0..1, from the top left); None — beside the pointer.
    pub at: Option<(f64, f64)>,
    /// The countdown: then it is a no. A pointer over it holds it.
    pub seconds: u32,
}

/// A work acts on the screen now.
#[derive(Clone)]
pub struct Acting {
    /// What it does, for the pill's line.
    pub line: String,
    /// Escape: stops the work.
    pub stop: Arc<dyn Fn() + Send + Sync>,
}

pub trait TouchPort: Send + Sync {
    /// Whether this app may see the screen (macOS' «Запись экрана»).
    fn screen_recording(&self) -> bool;
    /// The system's question about it, once; after a refusal the person turns it on in System Settings.
    fn ask_screen_recording(&self);
    /// A work acts (Some): the pill folds into its line and lets clicks through; Escape calls `stop`. None: as before.
    fn acting(&self, acting: Option<Acting>);
    /// The border around the screen: from a work's start to its end (None), in its own colour while a question waits.
    /// Clicks go through it. An app without one draws nothing.
    fn border(&self, _border: Option<Border>) {}
    /// An instant command's keys (`cmd+t`, `ctrl+shift+tab`, `return`), posted to the app in front by key codes,
    /// whatever the keyboard's layout (docs/plans/touch-ux.md, item 6). An app without hands refuses.
    fn press_keys(&self, _keys: &str) -> Result<(), String> {
        Err(crate::tr!("Нажимать клавиши может только приложение DuoWave на Mac."))
    }
    /// An instant command's scroll at the pointer: wheel notches, positive down.
    fn scroll(&self, _notches: i32) -> Result<(), String> {
        Err(crate::tr!("Прокручивать может только приложение DuoWave на Mac."))
    }
    /// The layer over the screen (None: gone). An app without one shows the pill alone.
    fn layer(&self, _layer: Option<Layer>) {}
    /// The guard of presses (docs/plans/touch-ux.md, «C»): Some(false) — a work acts, each press Dexter posts goes
    /// through `guard::verdict` first; Some(true) — the act the person said yes to plays, open; None — off. An app
    /// without one guards nothing: the planner's `effect` still asks.
    fn guard(&self, _guard: Option<bool>) {}
    /// The presses the guard held since the last call.
    fn held(&self) -> Vec<super::guard::Held> {
        Vec::new()
    }
    /// Whether these keys of an instant command would be held now (the app in front, the focused field).
    fn keys_held(&self, _keys: &str) -> Option<super::guard::Held> {
        None
    }
    /// Watches «Управление экраном»'s own key from any program (None: stops): a press opens a thought said to
    /// «Управление экраном», as the talk key's opens one said to the home. The system takes the key on the app's main
    /// thread, later.
    fn watch_key(&self, key: Option<&str>);
    /// Why the key is not watched, when it is not: `taken` (another program holds it) or `unreadable`.
    fn key_problem(&self) -> Option<&'static str>;
}

static PORT: OnceLock<Arc<dyn TouchPort>> = OnceLock::new();

/// The app's port, set once when it starts.
pub fn set_port(port: Arc<dyn TouchPort>) {
    let _ = PORT.set(port);
}

pub fn port() -> Option<Arc<dyn TouchPort>> {
    PORT.get().cloned()
}

/// What macOS allows the app, for the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Permissions {
    /// «Универсальный доступ»: the clicks and keys.
    pub accessibility: bool,
    /// «Запись экрана»: the frames.
    pub screen_recording: bool,
}

impl Permissions {
    pub fn all(self) -> bool {
        self.accessibility && self.screen_recording
    }
}

/// Where the permissions stand now; none without the app.
pub fn permissions() -> Permissions {
    Permissions {
        accessibility: crate::dictation::port::port().is_some_and(|port| port.trusted()),
        screen_recording: port().is_some_and(|port| port.screen_recording()),
    }
}

/// System Settings' pane of a permission («Конфиденциальность и безопасность»).
pub fn settings_url(screen: bool) -> &'static str {
    if screen {
        "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_ScreenCapture"
    } else {
        "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_Accessibility"
    }
}

/// «Разрешить»: the system's question; it comes once, so System Settings' pane opens beside it.
pub fn ask(screen: bool) -> Result<(), String> {
    if screen {
        port().ok_or_else(no_app)?.ask_screen_recording();
    } else {
        crate::dictation::port::port().ok_or_else(no_app)?.ask_trust();
    }
    if cfg!(target_os = "macos") {
        std::process::Command::new("/usr/bin/open")
            .arg(settings_url(screen))
            .spawn()
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn no_app() -> String {
    crate::tr!("Разрешения даёт только приложение DuoWave на Mac.")
}

/// Types the text where the focus is, as Dictation types it: never into a password field.
pub async fn type_text(text: &str) -> Result<(), String> {
    let port =
        crate::dictation::port::port().ok_or_else(|| crate::tr!("Печатать может только приложение DuoWave на Mac."))?;
    let text = text.to_string();
    tokio::task::spawn_blocking(move || {
        match port.field() {
            Field::Password => return Err(crate::tr!("Это поле пароля: пароли вводите только вы.")),
            Field::Nothing => return Err(crate::tr!("Ни одно поле не в фокусе: сначала нажмите в нужное поле.")),
            _ => {}
        }
        typed(port.insert(&text, true))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// What the typing's outcome means for the planner.
fn typed(outcome: Outcome) -> Result<(), String> {
    match outcome {
        Outcome::Inserted | Outcome::InsertedKept => Ok(()),
        Outcome::PasswordField => Err(crate::tr!("Это поле пароля: пароли вводите только вы.")),
        Outcome::FieldChanged => Err(crate::tr!("Фокус ушёл в другое поле во время печати.")),
        Outcome::NoPermission => {
            Err(crate::tr!("macOS не даёт печатать: включите «Универсальный доступ» для DuoWave."))
        }
        Outcome::Copied => Err(crate::tr!("Ни одно поле не в фокусе: сначала нажмите в нужное поле.")),
        Outcome::Elevated | Outcome::PasteByHand | Outcome::Failed => {
            Err(crate::tr!("Не получилось напечатать в этом поле."))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_goes_only_where_it_landed() {
        assert!(typed(Outcome::Inserted).is_ok());
        for refused in [Outcome::PasswordField, Outcome::FieldChanged, Outcome::NoPermission, Outcome::Copied] {
            assert!(typed(refused).is_err());
        }
    }

    #[test]
    fn the_settings_open_on_each_pane() {
        assert!(settings_url(true).ends_with("Privacy_ScreenCapture"));
        assert!(settings_url(false).ends_with("Privacy_Accessibility"));
    }
}
