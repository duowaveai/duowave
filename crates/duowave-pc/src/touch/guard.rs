//! The guard of presses (docs/plans/touch-ux.md, «C» and item 3): while a work acts, the app's event tap shows each
//! press Dexter's client posts to this verdict before macOS delivers it. What cannot be undone waits for the person's
//! yes, whatever the planner said its step does: a press on a button, a menu item or a link whose name is one of the
//! talk packs' risky words («Отправить», «Удалить», «Оплатить», «Send», «Pay»…), a key that sends or deletes, and any
//! press in DuoWave itself or in a password app. A dropped press comes back to the work as a refusal that names the
//! button; after the person's yes the confirmed act plays with the guard open.
//!
//! The verdict is pure: the app reads the element under the press through Accessibility and asks here. An element it
//! could not read (an app that does not answer within its time) passes: the planner's own `effect` still holds there.

use super::rights::NEVER_APPS;

/// The element a press lands on, as Accessibility reads it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Element {
    /// `AXButton`, `AXMenuItem`, `AXLink`, `AXTextField`…
    pub role: String,
    /// Its title, else its description, else its label: what a person reads on it.
    pub name: String,
    /// The bundle id of the app it belongs to.
    pub bundle: String,
    /// The name of its window's default button when the window is a dialog or a sheet: a Return there presses it.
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
    /// A button, menu item or link with a risky name.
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
            Held::Risky { role, name, bundle } => format!(
                "refused: the press on «{name}» ({role} in {bundle}) cannot be undone: call act again with this one \
                 action and the effect it has (send, pay, publish or delete) and `ask`, and the person decides"
            ),
            Held::Key { combo, app } => format!(
                "refused: {combo} in {app} sends or deletes: call act again with this one key and the effect it has \
                 and `ask`, and the person decides"
            ),
        }
    }
}

/// Roles a person presses to make something happen.
const PRESSED_ROLES: [&str; 6] = ["AXButton", "AXMenuItem", "AXMenuButton", "AXLink", "AXPopUpButton", "AXCheckBox"];
/// Whether a person presses an element of this role to make something happen.
pub fn pressed_role(role: &str) -> bool {
    PRESSED_ROLES.contains(&role)
}

/// Keys that send in any app: ⌘↩ (mail and chat clients, web forms).
const SENDING_KEYS: [&str; 1] = ["cmd+return"];
/// Keys that send in one app: Mail's «Отправить».
const SENDING_IN: [(&str, &str); 1] = [("com.apple.mail", "cmd+shift+d")];
/// Finder's keys that move to the Trash, delete at once, empty the Trash.
const FINDER: &str = "com.apple.finder";
const DELETING_IN_FINDER: [&str; 3] = ["cmd+backspace", "cmd+alt+backspace", "cmd+shift+backspace"];
/// Messengers whose message field sends on Return.
const SENDS_ON_RETURN: [&str; 7] = [
    "com.apple.MobileSMS",
    "ru.keepcoder.Telegram",
    "org.telegram.desktop",
    "net.whatsapp.WhatsApp",
    "desktop.WhatsApp",
    "com.tinyspeck.slackmacgap",
    "com.hnc.Discord",
];
const TEXT_ROLES: [&str; 3] = ["AXTextField", "AXTextArea", "AXComboBox"];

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

/// The verdict on one press: None lets it go. `open` — the person said yes to the act that plays now.
pub fn verdict(press: &Press, words: &Words, open: bool) -> Option<Held> {
    let never = |bundle: &str| NEVER_APPS.contains(&bundle).then(|| Held::Never { bundle: bundle.to_string() });
    match press {
        Press::OwnWindow => Some(Held::Never { bundle: NEVER_APPS[0].to_string() }),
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
            let sends = SENDING_KEYS.contains(&combo)
                || SENDING_IN.iter().any(|(bundle, key)| bundle == app && *key == combo)
                || (app == FINDER && DELETING_IN_FINDER.contains(&combo))
                || (combo == "return"
                    && SENDS_ON_RETURN.contains(&app.as_str())
                    && focused.as_ref().is_some_and(|field| TEXT_ROLES.contains(&field.role.as_str())));
            if sends {
                return Some(Held::Key { combo: combo.to_string(), app: app.clone() });
            }
            // A Return in a dialog presses its default button: its name decides, as a click on it would.
            let default = focused.as_ref().and_then(|field| field.default_button.as_deref());
            match default {
                Some(name) if combo == "return" && words.risky(name) => {
                    Some(Held::Risky { role: "AXButton".into(), name: name.to_string(), bundle: app.clone() })
                }
                _ => None,
            }
        }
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
        for bundle in NEVER_APPS {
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
        assert!(verdict(&keys("return", "ru.keepcoder.Telegram", field.clone()), &words, false).is_some());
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
    fn the_planner_is_told_what_to_do_with_a_held_press() {
        let held = Held::Risky { role: "AXButton".into(), name: "Send".into(), bundle: "com.apple.mail".into() };
        assert!(held.for_planner().contains("«Send»") && held.for_planner().contains("ask"));
    }
}
