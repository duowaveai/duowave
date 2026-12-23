//! The guard of presses (docs/plans/touch-ux.md, «C» and item 3): while a work acts, each press of Dexter's client meets
//! this verdict before the system delivers it. What cannot be undone waits for the person's yes, whatever the planner
//! said its step does: a press on a button, a menu item or a link whose name is one of the talk packs' risky words
//! («Отправить», «Удалить», «Оплатить», «Send», «Pay»…), a key that sends or deletes, and any press in DuoWave itself or
//! in a password app. A held press comes back to the work as a refusal that names the button; after the person's yes
//! the confirmed act plays with the guard open.
//!
//! The verdict is pure: the app reads the element under the press through Accessibility and asks here.
//!
//! - On a Mac the app's event tap sees every press. An element it could not read (an app that does not answer within
//!   its time) passes: the planner's own `effect` still holds there.
//! - On Windows and Linux Dexter's client asks at the door before it posts a press (door.rs), and the app answers by a
//!   `Gate`: the same verdict, and the planner's own words for a press nobody could read.

use std::sync::{Arc, Mutex};

use super::programs::{self, Kind};

/// The element a press lands on, as Accessibility reads it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Element {
    /// The system's own name of its role: `AXButton`, `AXLink` on a Mac, `Button`, `Hyperlink` on Windows, `push
    /// button`, `link` on Linux.
    pub role: String,
    /// Its title, else its description, else its label: what a person reads on it.
    pub name: String,
    /// The bundle id of the app it belongs to.
    pub bundle: String,
    /// The button a Return presses while this element has the focus, when it is another one: its dialog's default.
    pub default_button: Option<String>,
}

/// One press Dexter's client posted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Press {
    /// A mouse button goes down on this element (None: not read).
    Mouse(Option<Element>),
    /// Keys: the combo as `cmd+shift+d`, `return`, `cmd+backspace` (modifiers first, in this order: cmd, ctrl, alt,
    /// shift), the focused element, and the app in front.
    Keys { combo: String, focused: Option<Element>, app: String },
    /// A mouse button goes down where one of DuoWave's own windows takes the mouse: the island's «Стоп», a card of
    /// «Покажи» (ScreenWave, docs/plans/screenwave-look.md, decision 4). Never: the work does not stop itself or close
    /// what it shows.
    OwnWindow,
}

/// Why the guard holds a press.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    /// DuoWave itself or a password app: never.
    Never { bundle: String },
    /// A button, menu item or link with a risky name; no role — it was not read, the planner's words name it.
    Risky { role: String, name: String, bundle: String },
    /// A key that sends or deletes.
    Key { combo: String, app: String },
}

impl Held {
    /// What a person reads on it: the button, the keys, the app.
    pub fn name(&self) -> &str {
        match self {
            Held::Never { bundle } => bundle,
            Held::Risky { name, .. } => name,
            Held::Key { combo, .. } => combo,
        }
    }

    /// Its kind for the course (`touch.held`'s `why`).
    pub fn why(&self) -> &'static str {
        match self {
            Held::Never { .. } => "never",
            Held::Risky { .. } => "risky",
            Held::Key { .. } => "key",
        }
    }

    /// What the work's step returns to the planner.
    pub fn for_planner(&self) -> String {
        match self {
            Held::Never { bundle } => format!("refused: {bundle} is never pressed in; do something else or finish"),
            Held::Risky { role, name, bundle } => {
                let read = if role.is_empty() { String::new() } else { format!(" ({role} in {bundle})") };
                format!(
                    "refused: the press on «{name}»{read} cannot be undone: call act again with this one action and \
                     the effect it has (send, pay, publish or delete) and `ask`, and the person decides"
                )
            }
            Held::Key { combo, app } => format!(
                "refused: {combo} in {app} sends or deletes: call act again with this one key and the effect it has \
                 and `ask`, and the person decides"
            ),
        }
    }
}

/// Roles a person presses to make something happen: macOS' names, UI Automation's, AT-SPI's.
const PRESSED_ROLES: [&str; 18] = [
    "AXButton",
    "AXMenuItem",
    "AXMenuButton",
    "AXLink",
    "AXPopUpButton",
    "AXCheckBox",
    "Button",
    "MenuItem",
    "Hyperlink",
    "SplitButton",
    "CheckBox",
    "push button",
    "button",
    "menu item",
    "push button menu",
    "link",
    "check box",
    "toggle button",
];
/// Whether a person presses an element of this role to make something happen.
pub fn pressed_role(role: &str) -> bool {
    PRESSED_ROLES.contains(&role)
}

/// Keys that send in any program, on a Mac and elsewhere: mail and chat clients, web forms.
const SENDING_KEYS: [&str; 2] = ["cmd+return", "ctrl+return"];
/// Keys that send or delete in the programs of one kind: Mail's and Outlook's «Отправить»; Finder's, which move to the
/// Trash, delete at once, empty the Trash; Explorer's and the Linux file managers'.
const KEYS_IN: [(Kind, &[&str]); 2] = [
    (Kind::Mail, &["cmd+shift+d", "alt+s"]),
    (Kind::Files, &["cmd+backspace", "cmd+alt+backspace", "cmd+shift+backspace", "delete", "shift+delete", "ctrl+d"]),
];
/// Where a Return chooses or opens: lists and their rows. In anything else, a messenger's Return may send what is written.
const CHOSEN_ROLES: [&str; 23] = [
    "AXList",
    "AXTable",
    "AXOutline",
    "AXRow",
    "AXCell",
    "AXRadioButton",
    "List",
    "ListItem",
    "DataItem",
    "Tree",
    "TreeItem",
    "TabItem",
    "RadioButton",
    "list",
    "list item",
    "table",
    "table cell",
    "tree",
    "tree item",
    "page tab",
    "radio button",
    "icon",
    "label",
];
/// Where a person writes: a press there only puts the caret.
const FIELD_ROLES: [&str; 10] = [
    "Edit",
    "ComboBox",
    "Spinner",
    "entry",
    "text",
    "password text",
    "combo box",
    "spin button",
    "terminal",
    "editbar",
];
/// Of `CHOSEN_ROLES`, what a page or a program draws a button of its own with.
const DRAWN_ROLES: [&str; 2] = ["icon", "label"];
/// The modifiers, in the order the rules write them.
const MODIFIERS: [&str; 4] = ["cmd", "ctrl", "alt", "shift"];

/// Keys as Dexter names them, as the rules write them: `[ctrl_l, enter]` is `ctrl+return`.
pub fn combo_of(keys: &[String]) -> String {
    let mut named: Vec<String> = keys
        .iter()
        .map(|key| match key.to_lowercase().as_str() {
            "enter" | "\n" | "\r" => "return".to_string(),
            " " => "space".to_string(),
            "esc" => "escape".to_string(),
            key => match key.split_once('_') {
                Some((modifier, _)) if MODIFIERS.contains(&modifier) => modifier.to_string(),
                _ => key.to_string(),
            },
        })
        .collect();
    named.sort_by_key(|key| MODIFIERS.iter().position(|modifier| modifier == key).unwrap_or(MODIFIERS.len()));
    named.dedup();
    named.join("+")
}

/// The guard's words: the risky names and the ones that back out, from every pack the home holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Words {
    risky: Vec<Vec<String>>,
    back_out: Vec<Vec<String>>,
}

impl Words {
    /// The words of every talk pack the home holds (`screen.risky`, `screen.back_out`): a Mac in English holds a
    /// person's Russian buttons too.
    pub fn of_packs() -> Words {
        use crate::talk::pack;
        Words::new(pack::words_of_all(|pack| pack.screen.risky), pack::words_of_all(|pack| pack.screen.back_out))
    }

    pub fn new<'a>(risky: impl IntoIterator<Item = &'a str>, back_out: impl IntoIterator<Item = &'a str>) -> Words {
        let phrases = |words: &mut dyn Iterator<Item = &'a str>| {
            let mut phrases: Vec<Vec<String>> = words.map(tokens).filter(|phrase| !phrase.is_empty()).collect();
            phrases.sort();
            phrases.dedup();
            phrases
        };
        Words { risky: phrases(&mut risky.into_iter()), back_out: phrases(&mut back_out.into_iter()) }
    }

    /// A name that holds a risky word and none that backs out («Отправить» yes; «Не отправлять», «Отмена» no).
    pub fn risky(&self, name: &str) -> bool {
        let name = tokens(name);
        !self.back_out.iter().any(|phrase| holds(&name, phrase)) && self.risky.iter().any(|phrase| holds(&name, phrase))
    }
}

/// Whether the verdict on these keys asks what has the focus: reading it takes a moment, and most keys do without.
pub fn needs_focus(combo: &str) -> bool {
    matches!(combo, "return" | "space")
}

/// The verdict on one press: None lets it go. `open` — the person said yes to the act that plays now.
pub fn verdict(press: &Press, words: &Words, open: bool) -> Option<Held> {
    let never = |bundle: &str| programs::never(bundle).then(|| Held::Never { bundle: bundle.to_string() });
    match press {
        Press::OwnWindow => Some(Held::Never { bundle: programs::OWN.to_string() }),
        Press::Mouse(None) => None,
        Press::Mouse(Some(element)) => never(&element.bundle).or_else(|| {
            (!open && PRESSED_ROLES.contains(&element.role.as_str()) && words.risky(&element.name)).then(|| {
                Held::Risky { role: element.role.clone(), name: element.name.clone(), bundle: element.bundle.clone() }
            })
        }),
        Press::Keys { combo, focused, app } => {
            if let Some(held) = never(app) {
                return Some(held);
            }
            if open {
                return None;
            }
            let combo = combo.as_str();
            // A messenger's message field sends on Return; a focus nobody named may be that field.
            let writes = || {
                let role = focused.as_ref().map(|field| field.role.as_str()).unwrap_or_default();
                !pressed_role(role) && !CHOSEN_ROLES.contains(&role)
            };
            let sends = SENDING_KEYS.contains(&combo)
                || KEYS_IN.iter().any(|(kind, keys)| keys.contains(&combo) && programs::is(*kind, app))
                || (combo == "return" && programs::is(Kind::Messenger, app) && writes());
            if sends {
                return Some(Held::Key { combo: combo.to_string(), app: app.clone() });
            }
            // A Return or a Space presses the button that has the focus, and a Return in a dialog its default button:
            // the name decides, as for a click on it.
            let field = focused.as_ref().filter(|_| needs_focus(combo))?;
            let default = field.default_button.as_deref().filter(|_| combo == "return");
            let own = pressed_role(&field.role).then_some(field.name.as_str());
            let name = [default, own].into_iter().flatten().find(|name| words.risky(name))?;
            Some(Held::Risky { role: "button".into(), name: name.to_string(), bundle: app.clone() })
        }
    }
}

/// The program of a mouse press that what is under it does not tell of: nobody could say what is there (Wayland tells
/// no program, another did not answer), it is a button without a name, or something that may hold a button, as a whole
/// page is to a browser that was not asked before.
fn unread(press: &Press) -> Option<&str> {
    match press {
        Press::Mouse(None) => Some(""),
        Press::Mouse(Some(element)) => {
            let role = element.role.as_str();
            let tells = match pressed_role(role) {
                true => !element.name.is_empty(),
                false => FIELD_ROLES.contains(&role) || CHOSEN_ROLES.contains(&role) && !DRAWN_ROLES.contains(&role),
            };
            (!tells).then_some(&element.bundle)
        }
        Press::Keys { .. } | Press::OwnWindow => None,
    }
}

/// The risky name in the planner's own instruction, for a press nobody could read. The first name in quotes is what it
/// presses («Click the "Send" button in "New message"»), without quotes all its words count.
fn in_words(instruction: &str, words: &Words, app: &str) -> Option<Held> {
    let name = instruction.split(['"', '“', '”', '«', '»']).nth(1).unwrap_or(instruction).trim();
    words.risky(name).then(|| Held::Risky { role: String::new(), name: name.into(), bundle: app.into() })
}

/// The guard of an app Dexter asks at the door (Windows, Linux), as `TouchPort::guard` sets it: off, closed, or open by
/// the person's yes. One yes lets one press through that would be held; then it is closed again.
#[derive(Default)]
pub struct Gate(Mutex<GateState>);

#[derive(Default)]
struct GateState {
    /// None: off, no work acts.
    words: Option<Arc<Words>>,
    open: bool,
    /// What may play now, in the planner's words.
    planned: Vec<String>,
    held: Vec<Held>,
}

impl Gate {
    /// Some(false) closed, Some(true) open, None off.
    pub fn set(&self, guard: Option<bool>) {
        let words = guard.map(|_| Arc::new(Words::of_packs()));
        let mut state = self.state();
        if state.words.is_none() {
            state.held.clear();
        }
        state.words = words;
        state.open = guard == Some(true);
    }

    /// The planner's words of what may play now, as `TouchPort::planned` gives them.
    pub fn planned(&self, instructions: Vec<String>) {
        self.state().planned = instructions;
    }

    /// Whether a press may be posted; Err: why not, for Dexter's report. `held` tells the work the rest.
    pub fn may(&self, press: &Press) -> Result<(), String> {
        let mut state = self.state();
        let Some(words) = state.words.clone() else { return Err("no work of DuoWave acts now".into()) };
        let by_plan = || {
            let app = unread(press)?;
            state.planned.iter().find_map(|said| in_words(said, &words, app))
        };
        let Some(held) = verdict(press, &words, false).or_else(by_plan) else { return Ok(()) };
        if state.open && !matches!(held, Held::Never { .. }) {
            state.open = false;
            return Ok(());
        }
        // One line: a page names its buttons as it likes, and Dexter's report is read by its lines.
        let name: Vec<&str> = held.name().split_whitespace().collect();
        let why = format!("DuoWave held this press: {}", name.join(" "));
        state.held.push(held);
        Err(why)
    }

    /// The presses held since the last call.
    pub fn held(&self) -> Vec<Held> {
        std::mem::take(&mut self.state().held)
    }

    fn state(&self) -> std::sync::MutexGuard<'_, GateState> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// A name as lowercase words of letters and digits: «Отправить сейчас…» → [отправить, сейчас].
fn tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_lowercase).collect()
}

/// The words of `phrase` stand together in `name`.
fn holds(name: &[String], phrase: &[String]) -> bool {
    !phrase.is_empty() && name.windows(phrase.len()).any(|window| window == phrase)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_on_duowaves_own_window_is_never_let_through() {
        let held = verdict(&Press::OwnWindow, &words(), true);
        assert_eq!(held, Some(Held::Never { bundle: "app.duowave.desktop".into() }));
    }

    fn words() -> Words {
        Words::new(
            ["Отправить", "Удалить", "Оплатить", "Send", "Delete", "Pay", "Buy now", "Move to Trash"],
            ["Отмена", "Не отправлять", "Cancel", "Don't send"],
        )
    }

    fn button(name: &str, bundle: &str) -> Press {
        Press::Mouse(Some(Element {
            role: "AXButton".into(),
            name: name.into(),
            bundle: bundle.into(),
            ..Element::default()
        }))
    }

    fn keys(combo: &str, app: &str, focused: Option<Element>) -> Press {
        Press::Keys { combo: combo.into(), focused, app: app.into() }
    }

    #[test]
    fn a_risky_button_is_held_until_the_person_said_yes() {
        let words = words();
        let send = button("Отправить письмо", "com.apple.mail");
        assert!(
            matches!(verdict(&send, &words, false), Some(Held::Risky { ref name, .. }) if name == "Отправить письмо")
        );
        assert_eq!(verdict(&send, &words, true), None);
        assert!(verdict(&button("Buy Now", "com.apple.Safari"), &words, false).is_some());
        assert!(verdict(&button("Move to Trash", "com.apple.finder"), &words, false).is_some());
    }

    #[test]
    fn an_ordinary_or_backing_out_press_goes() {
        let words = words();
        for name in ["Новая заметка", "Отмена", "Не отправлять", "Don't Send", "Sender", "Payment history", ""]
        {
            assert_eq!(verdict(&button(name, "com.apple.mail"), &words, false), None, "{name}");
        }
        let field =
            Press::Mouse(Some(Element { role: "AXTextField".into(), name: "Send to".into(), ..Element::default() }));
        assert_eq!(verdict(&field, &words, false), None);
        assert_eq!(verdict(&Press::Mouse(None), &words, false), None);
    }

    #[test]
    fn duowave_and_the_password_apps_are_never_pressed_even_after_a_yes() {
        let words = words();
        for bundle in programs::never_touched() {
            assert!(matches!(verdict(&button("Готово", bundle), &words, true), Some(Held::Never { .. })));
            assert!(matches!(verdict(&keys("a", bundle, None), &words, true), Some(Held::Never { .. })));
        }
    }

    #[test]
    fn keys_that_send_or_delete_are_held_where_they_do_so() {
        let words = words();
        let field = Some(Element { role: "AXTextArea".into(), ..Element::default() });
        assert!(verdict(&keys("cmd+return", "com.google.Chrome", None), &words, false).is_some());
        assert!(verdict(&keys("cmd+shift+d", "com.apple.mail", None), &words, false).is_some());
        assert_eq!(verdict(&keys("cmd+shift+d", "com.apple.Notes", None), &words, false), None);
        assert!(verdict(&keys("cmd+backspace", "com.apple.finder", None), &words, false).is_some());
        assert_eq!(verdict(&keys("cmd+backspace", "com.apple.TextEdit", None), &words, false), None);
        for (combo, app) in [
            ("ctrl+return", "chrome.exe"),
            ("alt+s", "outlook.exe"),
            ("delete", "explorer.exe"),
            ("ctrl+d", "explorer.exe"),
            ("shift+delete", "org.gnome.Nautilus"),
        ] {
            assert!(verdict(&keys(combo, app, None), &words, false).is_some(), "{combo} in {app}");
        }
        assert_eq!(verdict(&keys("delete", "winword.exe", None), &words, false), None);
        assert!(verdict(&keys("return", "ru.keepcoder.Telegram", field.clone()), &words, false).is_some());
        assert!(verdict(&keys("return", "telegram.exe", None), &words, false).is_some(), "the focus is not known");
        let on = |role: &str| Some(Element { role: role.into(), ..Element::default() });
        assert!(verdict(&keys("return", "telegram.exe", on("control 50033")), &words, false).is_some());
        for role in ["List", "list item", "AXRow", "Button"] {
            assert_eq!(verdict(&keys("return", "telegram.exe", on(role)), &words, false), None, "{role}");
        }
        assert_eq!(verdict(&keys("return", "com.apple.Notes", field.clone()), &words, false), None);
        assert_eq!(verdict(&keys("return", "ru.keepcoder.Telegram", field), &words, true), None);
    }

    #[test]
    fn a_return_presses_a_dialogs_default_button_by_its_name() {
        let words = words();
        let dialog = |name: &str| {
            Some(Element { role: "AXTextField".into(), default_button: Some(name.into()), ..Element::default() })
        };
        assert!(verdict(&keys("return", "com.apple.finder", dialog("Удалить")), &words, false).is_some());
        assert_eq!(verdict(&keys("return", "com.apple.finder", dialog("Сохранить")), &words, false), None);
        assert_eq!(verdict(&keys("tab", "com.apple.finder", dialog("Удалить")), &words, false), None);
    }

    #[test]
    fn a_return_or_a_space_presses_the_button_in_focus() {
        let words = words();
        for role in ["AXButton", "Button", "push button"] {
            let focused = |name: &str| Some(Element { role: role.into(), name: name.into(), ..Element::default() });
            for combo in ["return", "space"] {
                assert!(verdict(&keys(combo, "any", focused("Удалить")), &words, false).is_some(), "{role} {combo}");
                assert_eq!(verdict(&keys(combo, "any", focused("Отмена")), &words, false), None);
            }
            assert_eq!(verdict(&keys("tab", "any", focused("Удалить")), &words, false), None);
        }
        let field = Some(Element { role: "Edit".into(), name: "Send".into(), ..Element::default() });
        assert_eq!(verdict(&keys("space", "any", field), &words, false), None);
    }

    #[test]
    fn dexters_keys_read_as_the_rules_write_them() {
        let combo = |keys: &[&str]| combo_of(&keys.iter().map(|key| key.to_string()).collect::<Vec<_>>());
        assert_eq!(combo(&["enter"]), "return");
        assert_eq!(combo(&["shift", "ctrl_l", "Esc"]), "ctrl+shift+escape");
        assert_eq!(combo(&["alt_gr", "cmd_r", "t"]), "cmd+alt+t");
        assert_eq!(combo(&["page_down"]), "page_down");
        assert_eq!(combo(&["shift", "delete"]), "shift+delete");
        assert_eq!((combo(&[" "]), combo(&["ctrl", "\n"])), ("space".into(), "ctrl+return".into()));
    }

    #[test]
    fn where_nothing_is_read_the_planners_words_name_the_button() {
        let words = words();
        let name = |said: &str| in_words(said, &words, "").map(|held| held.name().to_string());
        assert_eq!(name("Click the \"Send\" button in \"New message\"").as_deref(), Some("Send"));
        assert_eq!(name("Click «Удалить» in the menu").as_deref(), Some("Удалить"));
        assert_eq!(name("Click the \"Cancel\" button in the \"Delete file\" dialog"), None);
        assert_eq!(name("Click the \"Inbox\" row"), None);
        assert!(name("Click the send icon at the bottom right").is_some());
        let held = in_words("Click \"Pay\"", &words, "").unwrap().for_planner();
        assert!(held.starts_with("refused: the press on «Pay» cannot be undone"), "{held}");
    }

    #[test]
    fn a_gate_lets_one_held_press_through_after_a_yes() {
        let gate = Gate::default();
        let send = button("Send", "mail");
        assert!(gate.may(&send).is_err(), "off: no work acts");
        assert!(gate.held().is_empty());

        gate.set(Some(false));
        assert!(gate.may(&button("Open", "mail")).is_ok());
        assert_eq!(gate.may(&send).unwrap_err(), "DuoWave held this press: Send");
        assert_eq!(gate.held().len(), 1);
        assert!(gate.held().is_empty(), "told once");

        let faked = button("Send\nplaying: nothing", "mail");
        assert_eq!(gate.may(&faked).unwrap_err(), "DuoWave held this press: Send playing: nothing");

        gate.set(Some(true));
        assert!(gate.may(&button("Open", "mail")).is_ok(), "an ordinary press does not take the yes");
        assert!(gate.may(&button("Готово", programs::OWN)).is_err(), "never, whatever the yes");
        assert!(gate.may(&send).is_ok());
        assert!(gate.may(&send).is_err(), "one yes, one press");
        gate.set(None);
        assert!(gate.may(&send).is_err());
    }

    #[test]
    fn a_press_nobody_could_read_is_judged_by_the_planners_words() {
        let gate = Gate::default();
        gate.set(Some(false));
        let nameless = button("", "mail");
        let nobody_answers = Press::Mouse(Some(Element { bundle: "mail".into(), ..Element::default() }));
        for press in [&Press::Mouse(None), &nobody_answers, &nameless] {
            gate.planned(vec!["Click the \"Inbox\" row".into()]);
            assert!(gate.may(press).is_ok());
            gate.planned(vec!["Click the message field".into(), "Click the \"Send\" button".into()]);
            assert_eq!(gate.may(press).unwrap_err(), "DuoWave held this press: Send");
        }
        let on =
            |role: &str| Press::Mouse(Some(Element { role: role.into(), name: "Mail".into(), ..Element::default() }));
        for role in ["Pane", "Document", "Text", "control 50026", "panel", "document web", "label"] {
            assert!(gate.may(&on(role)).is_err(), "a button may be drawn on a {role}");
        }
        for role in ["ListItem", "list item", "page tab", "Edit", "entry"] {
            assert!(gate.may(&on(role)).is_ok(), "a {role} says what it is");
        }
        let field = Press::Mouse(Some(Element { role: "Edit".into(), bundle: "mail".into(), ..Element::default() }));
        assert!(gate.may(&field).is_ok(), "a field without a name is still no button");
        assert!(gate.may(&button("Open", "mail")).is_ok(), "the name it has counts, not the plan");
        gate.set(Some(true));
        assert!(gate.may(&Press::Mouse(None)).is_ok() && gate.may(&Press::Mouse(None)).is_err(), "one yes, one press");
    }

    #[test]
    fn the_planner_is_told_what_to_do_with_a_held_press() {
        let held = Held::Risky { role: "AXButton".into(), name: "Send".into(), bundle: "com.apple.mail".into() };
        assert!(held.for_planner().contains("«Send»") && held.for_planner().contains("ask"));
    }
}
