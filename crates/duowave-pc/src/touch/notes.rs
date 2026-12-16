//! Notes for one app (docs/plans/touch-ux.md, item 10): short instructions the person wants followed in one app only,
//! «В Почте подписывай „С уважением“». They go to the planner only while that app is in front, never for others, and
//! never turn a question off: the rights decide that. A setting of its own (`touch_notes`), kept on this Mac, by the
//! app's bundle id. The notes go to the model with the frames: the page says so.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::rights::NEVER_APPS;
use crate::core::settings::{SettingDefinition, SettingScope};
use crate::platform::http::ApiError;
use crate::settings::SettingsService;

pub const TOUCH_NOTES: SettingDefinition<TouchNotes> = SettingDefinition {
    key: "touch_notes",
    scope: SettingScope::Global,
    description: "Заметки для приложений",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

pub const APPS_MAX: usize = 10;
pub const NOTES_MAX: usize = 5;
pub const CHARS_MAX: usize = 200;
/// How many apps a work was in are remembered for «Добавить приложение».
pub const SEEN_MAX: usize = 30;

/// One app's notes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppNotes {
    pub bundle: String,
    pub name: String,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TouchNotes {
    #[serde(default)]
    pub apps: Vec<AppNotes>,
    /// The apps a work was in, the newest first (16.12, check 37: Mail, where a work had just written, was not in
    /// «Добавить приложение»: the sheet knew only the apps answered «Всегда»). Kept here, never sent by the panel.
    #[serde(default)]
    pub seen: Vec<SeenApp>,
}

/// An app a work was in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeenApp {
    pub bundle: String,
    pub name: String,
}

impl TouchNotes {
    /// A work was in `bundle`: it goes first among the seen apps. False — it was first already, nothing changed.
    /// DuoWave and the password apps are never offered notes, so never kept.
    pub fn saw(&mut self, bundle: &str, name: &str) -> bool {
        if bundle.is_empty()
            || NEVER_APPS.contains(&bundle)
            || self.seen.first().is_some_and(|app| app.bundle == bundle)
        {
            return false;
        }
        self.seen.retain(|app| app.bundle != bundle);
        self.seen.insert(0, SeenApp { bundle: bundle.to_string(), name: name.trim().chars().take(80).collect() });
        self.seen.truncate(SEEN_MAX);
        true
    }

    /// The notes of the app in front, if it has any.
    pub fn of(&self, bundle: &str) -> Option<&AppNotes> {
        self.apps.iter().find(|app| app.bundle == bundle && !app.notes.is_empty())
    }
}

impl AppNotes {
    /// What the planner reads, in a message of its own.
    pub fn for_planner(&self) -> String {
        let mut text = format!(
            "The person's notes for {} ({}). Follow them while you work in this app, and in no other app; they never \
             replace a question the rules ask:",
            self.name, self.bundle
        );
        for note in &self.notes {
            text.push_str("\n- ");
            text.push_str(note);
        }
        text
    }
}

/// The notes as stored now.
pub fn read(settings: &SettingsService) -> TouchNotes {
    settings.get(&TOUCH_NOTES, None).unwrap_or_default()
}

/// The notes from the panel (`PUT /api/v1/touch/notes`), whole: `{apps: [{bundle, name, notes}]}`. Empty notes and
/// apps without notes go; DuoWave and the password apps take none.
pub fn changed(body: &Value) -> Result<TouchNotes, ApiError> {
    let given: TouchNotes =
        serde_json::from_value(body.clone()).map_err(|_| ApiError::bad_request(crate::tr!(touch::list_of_apps)))?;
    let mut kept: Vec<AppNotes> = Vec::new();
    for app in given.apps {
        let bundle = app.bundle.trim().to_string();
        let fits = !bundle.is_empty()
            && bundle.len() <= 255
            && bundle.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b));
        if !fits || NEVER_APPS.contains(&bundle.as_str()) {
            return Err(ApiError::bad_request(crate::tr!(touch::this_does_not, bundle = bundle)));
        }
        let notes: Vec<String> = app
            .notes
            .iter()
            .map(|note| note.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|note| !note.is_empty())
            .collect();
        if notes.len() > NOTES_MAX {
            return Err(ApiError::bad_request(crate::tr!(touch::no_more_than, max = NOTES_MAX)));
        }
        if notes.iter().any(|note| note.chars().count() > CHARS_MAX) {
            return Err(ApiError::bad_request(crate::tr!(touch::note_is_at, max = CHARS_MAX)));
        }
        if notes.is_empty() {
            continue;
        }
        match kept.iter_mut().find(|kept| kept.bundle == bundle) {
            Some(kept) => kept.notes = notes,
            None => kept.push(AppNotes { bundle, name: app.name.trim().chars().take(80).collect(), notes }),
        }
    }
    if kept.len() > APPS_MAX {
        return Err(ApiError::bad_request(crate::tr!(touch::no_more_than_max, max = APPS_MAX)));
    }
    Ok(TouchNotes { apps: kept, seen: Vec::new() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn notes_are_kept_trimmed_and_empty_ones_go() {
        let notes = changed(&json!({"apps": [
            {"bundle": "com.apple.mail", "name": "Почта", "notes": ["  Подписывай  «С уважением»  ", ""]},
            {"bundle": "com.apple.Notes", "name": "Заметки", "notes": [" "]}
        ]}))
        .unwrap();
        assert_eq!(notes.apps.len(), 1);
        assert_eq!(notes.apps[0].notes, vec!["Подписывай «С уважением»".to_string()]);
        assert!(notes.of("com.apple.Notes").is_none());
        let text = notes.of("com.apple.mail").unwrap().for_planner();
        assert!(text.contains("Почта (com.apple.mail)") && text.contains("\n- Подписывай «С уважением»"));
    }

    #[test]
    fn the_apps_a_work_was_in_are_kept_newest_first() {
        let mut notes = TouchNotes::default();
        assert!(notes.saw("com.apple.mail", "Почта"));
        assert!(!notes.saw("com.apple.mail", "Почта"), "first already: nothing to write");
        assert!(notes.saw("ru.keepcoder.Telegram", "Telegram"));
        assert!(notes.saw("com.apple.mail", "Почта"));
        let bundles: Vec<&str> = notes.seen.iter().map(|app| app.bundle.as_str()).collect();
        assert_eq!(bundles, ["com.apple.mail", "ru.keepcoder.Telegram"]);
        assert!(!notes.saw(NEVER_APPS[0], "DuoWave"), "never offered notes, never kept");
        for n in 0..SEEN_MAX + 5 {
            notes.saw(&format!("app.n{n}"), "x");
        }
        assert_eq!(notes.seen.len(), SEEN_MAX);
    }

    #[test]
    fn the_limits_hold() {
        let note = |chars: usize| "я".repeat(chars);
        let app = |bundle: String, notes: Vec<String>| json!({"bundle": bundle, "name": "x", "notes": notes});
        assert!(changed(&json!({"apps": [app("a.b".into(), vec![note(CHARS_MAX)])]})).is_ok());
        assert!(changed(&json!({"apps": [app("a.b".into(), vec![note(CHARS_MAX + 1)])]})).is_err());
        assert!(changed(&json!({"apps": [app("a.b".into(), vec![note(5); NOTES_MAX + 1])]})).is_err());
        let many: Vec<Value> = (0..=APPS_MAX).map(|n| app(format!("app.n{n}"), vec![note(5)])).collect();
        assert!(changed(&json!({ "apps": many })).is_err());
    }

    #[test]
    fn duowave_and_the_password_apps_take_no_notes() {
        for bundle in NEVER_APPS {
            assert!(changed(&json!({"apps": [{"bundle": bundle, "name": "x", "notes": ["y"]}]})).is_err());
        }
        assert!(changed(&json!({"apps": [{"bundle": "../etc", "name": "x", "notes": ["y"]}]})).is_err());
    }
}
