//! What the desktop app gives «Управление экраном» (docs/plans/touch.md, «Порт приложения»): the hands the gateway does
//! not have. Typing and «Универсальный доступ» are Dictation's (dictation/port.rs): the same code types the text, and
//! it refuses a password field. The app adds what only «Управление экраном» needs: «Запись экрана», and the pill while
//! a work acts — folded into its line, letting every click through to the app under it, and Escape stopping the work.

use std::sync::{Arc, OnceLock};

use serde::Serialize;

use super::front::App;
use crate::dictation::port::{Field, Outcome, LOOK, SCREEN};
use crate::talk::acts::ActBy;

/// The border around the screen while a work holds it (the owner, 16.12: «чтобы было более явно»): DuoWave sees and
/// acts, or it waits for the person's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Border {
    Acting,
    Asking,
    /// A held work — a «стоп», the planner at the person's words, the person's mouse: grey for a minute after the hold
    /// (`work.rs`, `GREY_FOR`); the island says «Пауза» until it goes on («продолжай», «Продолжить») or ends («Стоп»,
    /// «отмени», 30 min untouched). One pause, whoever made it.
    Paused,
}

/// The layer over the screen while a work acts (docs/plans/touch-ux.md, «B», items 2 and 7): a badge beside the
/// pointer that clicks go through. A question stands in the pill only (16.12, the owner: the one in place was the
/// pill's twin, and under a field low on the screen its buttons were out of sight).
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    /// The work's command, for the island's second line; None — no work's.
    pub command: Option<String>,
    /// The work's id: the island's «Шаги» opens its card, where its steps are (ScreenWave,
    /// docs/plans/screenwave-look.md); None — no work's.
    pub work: Option<String>,
    /// `acting`, `waiting`, `paused`, `done`, `failed`, `held`: the badge's colour.
    pub tone: &'static str,
    /// The badge's words: the step, or the packs' `badge_*`. The pill says them (16.12): the badge shows the mark.
    pub word: String,
    /// How far the work is, for the island: its plan and the edge of its limit.
    pub count: Count,
    /// «Покажи»'s marks and a try's planned presses (item 8, 9): the layer covers the screen while they are up.
    pub marks: Vec<Mark>,
    /// A held work whose grey edge went (`work.rs`, `GREY_FOR`): the island folds into the pill with its word, and
    /// opens again under the mouse (fix 29 of docs/plans/continuous-talk-b9-fixes.md).
    pub folded: bool,
}

/// How far a screen work is, for the island (the owner's choice of 21.12): «шаг 2 из 4» by its plan's entries, never by
/// the acts it may take, and the acts left only at the limit's edge, «осталось действий: 3».
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Count {
    /// Its plan's entries done and all of them, when it keeps two or more (`work.plan`, docs/plans/continuous-talk-b9.md,
    /// step 4); None — no number: a command of one step, or before its plan.
    pub plan: Option<(u32, u32)>,
    /// The acts left before its limit, `EDGE` or fewer; None — far from it.
    pub left: Option<u32>,
}

/// From how many acts left the island shows the limit's edge (the owner, 21.12: «край от 3х»).
pub const EDGE: u32 = 3;

impl Count {
    /// The count of a work whose plan has `done` of `total` entries, `acts` done of the `most` it may take (fix 28:
    /// acts, not the planner's rounds; looks are free).
    pub fn of(plan: Option<(usize, usize)>, acts: u32, most: u32) -> Count {
        let plan = plan.filter(|(_, total)| *total >= 2).map(|(done, total)| (done.min(total) as u32, total as u32));
        let left = (most > 0).then(|| most.saturating_sub(acts)).filter(|left| (1..=EDGE).contains(left));
        Count { plan, left }
    }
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

/// A work acts on the screen now, or waits there for the person's answer.
#[derive(Clone)]
pub struct Acting {
    /// What it does, for the pill's line.
    pub line: String,
    /// Stops the work, by whom (`ActBy::Escape` for Escape twice): its end writes the act by them.
    pub stop: Arc<dyn Fn(ActBy) + Send + Sync>,
    /// The pill folds into its line and lets clicks through: while the work acts. Not while it asks: the pill shows the
    /// question and takes the mouse, and Escape still stops the work (17.12, the owner: a question «Ждёт вас» could be
    /// left only by an answer).
    pub folds: bool,
}

pub trait TouchPort: Send + Sync {
    /// Whether this app may see the screen (macOS' «Запись экрана»).
    fn screen_recording(&self) -> bool;
    /// The system's question about it, once; after a refusal the person turns it on in System Settings.
    fn ask_screen_recording(&self);
    /// A work acts or asks (Some): Escape calls `stop`, and while it acts (`folds`) the pill folds into its line and
    /// lets clicks through. None: as before.
    fn acting(&self, acting: Option<Acting>);
    /// The border around the screen: from a work's start to its end (None), in its own colour while a question waits.
    /// Clicks go through it. An app without one draws nothing.
    fn border(&self, _border: Option<Border>) {}
    /// An instant command's keys (`cmd+t`, `ctrl+shift+tab`, `return`), posted to the app in front by key codes,
    /// whatever the keyboard's layout (docs/plans/touch-ux.md, item 6). An app without hands refuses.
    fn press_keys(&self, _keys: &str) -> Result<(), String> {
        Err(crate::tr!(touch::only_app_presses))
    }
    /// An instant command's scroll at the pointer: wheel notches, positive down.
    fn scroll(&self, _notches: i32) -> Result<(), String> {
        Err(crate::tr!(touch::only_app_scrolls))
    }
    /// The layer over the screen (None: gone). An app without one shows the pill alone.
    fn layer(&self, _layer: Option<Layer>) {}
    /// The guard of presses (docs/plans/touch-ux.md, «C»): Some(false) — a work acts, each press Dexter posts goes
    /// through `guard::verdict` first; Some(true) — the act the person said yes to plays, open; None — off. An app
    /// without one guards nothing: the planner's `effect` still asks.
    fn guard(&self, _guard: Option<bool>) {}
    /// On Windows and Linux Dexter's client asks before a press (door.rs): the app reads what is there, and its gate
    /// (`guard::Gate`) decides. Err: it is not posted, why for Dexter's report. An app without eyes lets nothing
    /// through.
    fn press(&self, _press: &super::door::Asked) -> Result<(), String> {
        Err("DuoWave cannot see what this press is on".into())
    }
    /// What may play from now on, in the planner's words: a press at the door that nobody can read is judged by them
    /// (`guard::Gate`).
    fn planned(&self, _words: Vec<String>) {}
    /// The keys let through at the door went down and up.
    fn pressed(&self) {}
    /// The app in front on Windows and Linux. A Mac's is macOS's own `lsappinfo` (front.rs).
    fn front(&self) -> Option<App> {
        None
    }
    /// An app of this computer by the name a person says, on Windows and Linux.
    fn find_app(&self, _name: &str) -> Option<App> {
        None
    }
    /// Brings an app forward on Windows and Linux, starting it when it has no window: some seconds.
    fn open_app(&self, _app: &App) -> Result<(), String> {
        Err("no hands here".into())
    }
    /// What has the keys, where Dictation cannot tell a field (Linux): a password's is not typed into, a terminal is
    /// pasted into by keys of its own.
    fn focused(&self) -> Option<super::guard::Element> {
        None
    }
    /// Dexter's `act` plays now (true) or is over (false): «Покажи»'s cards take no mouse meanwhile, so its moves and
    /// scrolls reach the program under them (ScreenWave, docs/plans/screenwave-look.md, decision 4).
    fn dexter_acts(&self, _acts: bool) {}
    /// DuoWave's windows step aside (true) so the app behind them is in front, and come back (false): the try of the
    /// window of first steps acts there, as ScreenWave never acts in DuoWave itself (screenwave-look.md, decision 5).
    fn step_aside(&self, _aside: bool) {}
    /// The presses the guard held since the last call.
    fn held(&self) -> Vec<super::guard::Held> {
        Vec::new()
    }
    /// Whether the person moved the pointer, scrolled or pressed a mouse button outside DuoWave's own windows since the
    /// last call (the guard's tap sees it while a work acts). A sign of the person's take when Dexter's session ends
    /// without saying it (fix 24 of docs/plans/continuous-talk-b9-fixes.md). An app without the tap sees none.
    fn pointer_moved(&self) -> bool {
        false
    }
    /// Whether these keys of an instant command would be held now (the app in front, the focused field).
    fn keys_held(&self, _keys: &str) -> Option<super::guard::Held> {
        None
    }
    /// Whether the desktop itself gives Dexter the screen and the hands, by the person's answer to its question
    /// (Wayland): DuoWave has no keys of its own in other programs there, neither ScreenWave's nor Escape.
    fn wayland(&self) -> bool {
        false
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

/// What the app says, asked on a thread that may wait: it asks the system. None: there is no app.
pub async fn by_app<T: Send + 'static>(ask: impl FnOnce(&dyn TouchPort) -> T + Send + 'static) -> Option<T> {
    let port = port()?;
    tokio::task::spawn_blocking(move || ask(port.as_ref())).await.ok()
}

/// Whether this is a Wayland desktop (`TouchPort::wayland`).
pub fn wayland() -> bool {
    port().is_some_and(|port| port.wayland())
}

/// Whether DuoWave presses keys here by itself: not on Wayland, where only Dexter may, by the person's consent.
pub fn hands() -> bool {
    crate::dictation::port::port().is_some_and(|port| port.trusted())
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

/// Where the permissions stand now; none without the app, whose own is all Windows and Linux ask for.
pub fn permissions() -> Permissions {
    if !cfg!(target_os = "macos") {
        let app = port().is_some();
        return Permissions { accessibility: app, screen_recording: app };
    }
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
    crate::tr!(touch::only_app_permits)
}

/// Where a typed text is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typed {
    InField,
    /// In the clipboard: Wayland lets DuoWave press no keys, and Dexter, which the person allowed, pastes it by these.
    ToPaste(&'static [&'static str]),
}

/// Types the text where the focus is, as Dictation types it: never into a password field.
pub async fn type_text(text: &str) -> Result<Typed, String> {
    let port = crate::dictation::port::port().ok_or_else(|| crate::tr!(touch::only_app_types))?;
    let text = text.to_string();
    tokio::task::spawn_blocking(move || {
        let field = port.field(SCREEN);
        // Where Dictation cannot tell the field, the desktop's accessibility layer may.
        let read = if field == Field::Unreadable { self::port().and_then(|port| port.focused()) } else { None };
        let role = read.map(|element| element.role).unwrap_or_default();
        match field {
            Field::Nothing => return Err(crate::tr!(touch::no_field_has)),
            field if field == Field::Password || role == PASSWORD_ROLE => {
                return Err(crate::tr!(touch::this_is_password))
            }
            _ => {}
        }
        let outcome = port.insert(SCREEN, &text, true);
        port.forget(SCREEN);
        typed(outcome, role == TERMINAL_ROLE)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Whether a picture of the screen may have a password on it now: the keys are in a password field, or a keeper of
/// passwords is in front. Not known without the app's eyes: then it may.
pub async fn secret_in_front(front: Option<&App>) -> bool {
    if front.is_some_and(|app| super::programs::is(super::programs::Kind::Passwords, &app.bundle)) {
        return true;
    }
    let Some(port) = crate::dictation::port::port() else { return true };
    let password = move || {
        let field = port.field(LOOK);
        port.forget(LOOK);
        let read = if field == Field::Unreadable { self::port().and_then(|port| port.focused()) } else { None };
        field == Field::Password || read.is_some_and(|element| element.role == PASSWORD_ROLE)
    };
    tokio::task::spawn_blocking(password).await.unwrap_or(true)
}

/// AT-SPI's words, the only ones `TouchPort::focused` is asked for.
const PASSWORD_ROLE: &str = "password text";
const TERMINAL_ROLE: &str = "terminal";

/// What the typing's outcome means for the planner.
fn typed(outcome: Outcome, terminal: bool) -> Result<Typed, String> {
    match outcome {
        Outcome::Inserted | Outcome::InsertedKept => Ok(Typed::InField),
        Outcome::PasteByHand if terminal => Ok(Typed::ToPaste(&["ctrl", "shift", "v"])),
        Outcome::PasteByHand => Ok(Typed::ToPaste(&["ctrl", "v"])),
        Outcome::PasswordField => Err(crate::tr!(touch::this_is_password)),
        Outcome::FieldChanged => Err(crate::tr!(touch::focus_moved_to)),
        Outcome::NoPermission if cfg!(target_os = "macos") => Err(crate::tr!(touch::macos_does_not)),
        Outcome::Copied => Err(crate::tr!(touch::no_field_has)),
        Outcome::Elevated => Err(crate::tr!(touch::window_of_an_administrator)),
        Outcome::NoPermission | Outcome::Failed => Err(crate::tr!(touch::typing_into_this)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_goes_only_where_it_landed() {
        assert_eq!(typed(Outcome::Inserted, false), Ok(Typed::InField));
        assert_eq!(typed(Outcome::PasteByHand, false), Ok(Typed::ToPaste(&["ctrl", "v"])));
        assert_eq!(typed(Outcome::PasteByHand, true), Ok(Typed::ToPaste(&["ctrl", "shift", "v"])));
        for refused in [Outcome::PasswordField, Outcome::FieldChanged, Outcome::NoPermission, Outcome::Copied] {
            assert!(typed(refused, false).is_err());
        }
    }

    #[test]
    fn the_settings_open_on_each_pane() {
        assert!(settings_url(true).ends_with("Privacy_ScreenCapture"));
        assert!(settings_url(false).ends_with("Privacy_Accessibility"));
    }
}
