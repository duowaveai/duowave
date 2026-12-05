//! What is under the cursor, and where the dictated text goes (docs/plans/dictation.md, Д4; principle 7, «never
//! insert blind»). The field is looked at twice: when the key goes down (a password field: the microphone does not even
//! open) and when the text is ready; [`plan`] decides from both. Pure: the program's insertion part looks at the
//! field ([`crate::insertion`] with the `insert` feature, or DuoWave's app) and follows the [`Plan`].

use serde::{Deserialize, Serialize};

/// What has the keyboard's focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    /// A text field the program can see into.
    Editable,
    /// A password field.
    Password,
    /// Something that takes no text as far as the system says: a page, a list. Chromium and Electron apps (Claude,
    /// Slack, VS Code) show a whole page here while one of its fields has the cursor, so it is pasted into all the
    /// same, the text kept.
    NotEditable,
    /// Something that cannot be read (some Electron apps, terminals, canvas editors): a paste may land or not.
    Unreadable,
    /// Nothing has the focus.
    Nothing,
}

/// Where the text went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Pasted; the clipboard has its old content back.
    Inserted,
    /// Pasted into a field that could not be read, and kept in the clipboard in case the paste missed.
    InsertedKept,
    /// No program has the focus: the text is in the clipboard.
    Copied,
    /// The focus is on a password field: nothing is pressed.
    PasswordField,
    /// The focus moved to another field while the text was being made: it is in the clipboard.
    FieldChanged,
    /// The system does not let the program press keys (Accessibility on a Mac): the text is in the clipboard.
    NoPermission,
    /// The window runs with more rights than the program (an administrator's window on Windows): the text is in the
    /// clipboard for the person to paste.
    Elevated,
    /// The system lets no program press keys for another (Wayland): the text is in the clipboard for the person to
    /// paste.
    PasteByHand,
    /// The clipboard could not be used: the text is not anywhere but in the program.
    Failed,
}

impl Outcome {
    /// Whether the text is in the clipboard now.
    pub fn in_clipboard(self) -> bool {
        !matches!(self, Outcome::Inserted | Outcome::PasswordField | Outcome::Failed)
    }

    /// Whether the text reached a field.
    pub fn pasted(self) -> bool {
        matches!(self, Outcome::Inserted | Outcome::InsertedKept)
    }
}

/// What to do with the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    /// Put it in the clipboard and press the paste keys; `keep`: leave it in the clipboard after.
    Paste { keep: bool },
    /// Put it in the clipboard only, with this outcome.
    Clipboard(Outcome),
}

/// Whether a dictation may listen with this field under the cursor: never into a password field.
pub fn listens(field: Field) -> bool {
    field != Field::Password
}

/// What to do with the text. `at_start`: the field when the key went down; `now`: the field now; `same`: whether it
/// is the same element (None: cannot tell); `trusted`: the system lets the program press keys.
pub fn plan(at_start: Field, now: Field, same: Option<bool>, trusted: bool) -> Plan {
    if !trusted {
        return Plan::Clipboard(Outcome::NoPermission);
    }
    if now == Field::Password {
        return Plan::Clipboard(if at_start == Field::Password {
            Outcome::PasswordField
        } else {
            Outcome::FieldChanged
        });
    }
    if same == Some(false) {
        return Plan::Clipboard(Outcome::FieldChanged);
    }
    match now {
        Field::Editable => Plan::Paste { keep: false },
        // What the system cannot show as a field may still be one: a page of a Chromium or Electron app hides its
        // fields until a screen reader asks. The paste keys go there as Handy presses them, and the text stays in
        // the clipboard in case nothing took it.
        Field::Unreadable | Field::NotEditable => Plan::Paste { keep: true },
        Field::Nothing | Field::Password => Plan::Clipboard(Outcome::Copied),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_goes_where_the_table_of_the_plan_says() {
        assert_eq!(plan(Field::Editable, Field::Editable, Some(true), true), Plan::Paste { keep: false });
        assert_eq!(plan(Field::Unreadable, Field::Unreadable, None, true), Plan::Paste { keep: true });
        assert_eq!(plan(Field::NotEditable, Field::NotEditable, Some(true), true), Plan::Paste { keep: true });
        assert_eq!(plan(Field::Nothing, Field::Nothing, None, true), Plan::Clipboard(Outcome::Copied));
        assert_eq!(plan(Field::Editable, Field::Editable, Some(false), true), Plan::Clipboard(Outcome::FieldChanged));
        assert_eq!(plan(Field::Editable, Field::Password, Some(false), true), Plan::Clipboard(Outcome::FieldChanged));
        assert_eq!(plan(Field::Editable, Field::Editable, Some(true), false), Plan::Clipboard(Outcome::NoPermission));
        assert_eq!(plan(Field::Nothing, Field::Editable, Some(false), true), Plan::Clipboard(Outcome::FieldChanged));
        assert_eq!(plan(Field::Editable, Field::Unreadable, None, true), Plan::Paste { keep: true });
    }

    #[test]
    fn a_password_field_is_never_listened_to() {
        assert!(!listens(Field::Password));
        assert!(listens(Field::Unreadable));
        assert!(Outcome::InsertedKept.in_clipboard() && Outcome::InsertedKept.pasted());
        assert!(!Outcome::Inserted.in_clipboard());
        assert_eq!(serde_json::to_string(&Outcome::InsertedKept).unwrap(), "\"inserted_kept\"");
    }
}
