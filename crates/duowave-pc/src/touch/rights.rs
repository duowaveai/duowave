//! «Что можно на экране» (docs/plans/touch.md, «Права»; the design's sheet, like the agent's «Что ему можно»): every
//! step of a work is checked against it before Dexter moves the mouse. A setting of its own (`touch_rights`), kept on
//! this Mac (it names this Mac's apps).
//!
//! - «Нажимать и печатать» — the default for an app the list does not name; «Никогда» stops every step anywhere.
//! - «Открывать приложения»; an app the list allows opens without a question, unless opening is «Никогда».
//! - «Отправлять, покупать, удалять» — asked every time and answered only by a tap in DuoWave's window, or never:
//!   «Разрешать» reads as «Спрашивать».
//! - «Показывать экран модели через интернет» — when «Мышление» thinks away from this Mac, the frames go there.
//! - The apps: a rule per app by its bundle id. DuoWave's own windows, Keychain Access and Passwords are «Никогда»
//!   whatever is stored: DuoWave never answers its own questions, and passwords are the person's alone.
//! - The limits: steps of one command and its minutes.
//!
//! By default it clicks, types and opens by itself and asks only before what is not taken back (a send, a payment, a
//! deletion) and before the screen goes to a model away from this Mac: a question per app and per opening was too
//! many in the owner's first trial.
//!
//! Passwords and card numbers are never typed: the typing refuses a password field and Secure Input (the app's
//! `TouchPort`), whatever the planner asks.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::front::App;
use crate::core::settings::{SettingDefinition, SettingScope};
use crate::own_agent::rights::Right;
use crate::platform::http::ApiError;
use crate::settings::SettingsService;

pub const TOUCH_RIGHTS: SettingDefinition<TouchRights> = SettingDefinition {
    key: "touch_rights",
    scope: SettingScope::Global,
    description: "Что можно на экране",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// The apps «Управление экраном» never touches, whatever the list says: DuoWave itself, Keychain Access, Passwords.
pub const NEVER_APPS: [&str; 3] = ["app.duowave.desktop", "com.apple.keychainaccess", "com.apple.Passwords"];
const APPS_MAX: usize = 200;
pub const STEPS_DEFAULT: u32 = 30;
pub const MINUTES_DEFAULT: u32 = 4;
const STEPS_MAX: u32 = 200;
const MINUTES_MAX: u32 = 60;

fn ask() -> Right {
    Right::Ask
}

fn allow() -> Right {
    Right::Allow
}

fn steps() -> u32 {
    STEPS_DEFAULT
}

fn minutes() -> u32 {
    MINUTES_DEFAULT
}

/// One app's rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppRule {
    pub bundle: String,
    pub name: String,
    pub right: Right,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TouchRights {
    #[serde(default = "allow")]
    pub act: Right,
    #[serde(default = "allow")]
    pub open: Right,
    #[serde(default = "ask")]
    pub dangerous: Right,
    #[serde(default = "ask")]
    pub online: Right,
    #[serde(default)]
    pub apps: Vec<AppRule>,
    #[serde(default = "steps")]
    pub steps: u32,
    #[serde(default = "minutes")]
    pub minutes: u32,
}

impl Default for TouchRights {
    fn default() -> Self {
        TouchRights {
            act: Right::Allow,
            open: Right::Allow,
            dangerous: Right::Ask,
            online: Right::Ask,
            apps: Vec::new(),
            steps: STEPS_DEFAULT,
            minutes: MINUTES_DEFAULT,
        }
    }
}

/// What a step may do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Go,
    /// Ask the person first (yes, no, or always for this app).
    Ask,
    /// Never: why, in words.
    Refuse(String),
}

impl TouchRights {
    /// The rule stored for an app.
    pub fn rule_of(&self, bundle: &str) -> Option<Right> {
        if NEVER_APPS.contains(&bundle) {
            return Some(Right::Never);
        }
        self.apps.iter().find(|rule| rule.bundle == bundle).map(|rule| rule.right)
    }

    /// A step in the app in front: clicks, keys, typing. `yes` — the person already allowed this app in this work.
    pub fn in_app(&self, app: Option<&App>, yes: bool) -> Verdict {
        if self.act == Right::Never {
            return Verdict::Refuse(crate::tr!("Нажимать запрещено в листе «Что можно на экране»."));
        }
        let Some(app) = app else {
            return if self.act == Right::Allow || yes { Verdict::Go } else { Verdict::Ask };
        };
        match self.rule_of(&app.bundle).unwrap_or(self.act) {
            Right::Never => Verdict::Refuse(crate::tr!(
                "В «{app}» управлять экраном нельзя: так в листе «Что можно на экране».",
                app = app.name
            )),
            Right::Allow => Verdict::Go,
            Right::Ask if yes => Verdict::Go,
            Right::Ask => Verdict::Ask,
        }
    }

    /// Opening an app. `yes` — the person already allowed opening it in this work; an app the list allows needs no
    /// question either.
    pub fn opening(&self, app: &App, yes: bool) -> Verdict {
        let rule = self.rule_of(&app.bundle);
        if rule == Some(Right::Never) {
            return Verdict::Refuse(crate::tr!(
                "В «{app}» управлять экраном нельзя: так в листе «Что можно на экране».",
                app = app.name
            ));
        }
        match self.open {
            Right::Never => {
                Verdict::Refuse(crate::tr!("Открывать приложения запрещено в листе «Что можно на экране»."))
            }
            Right::Allow => Verdict::Go,
            Right::Ask if yes || rule == Some(Right::Allow) => Verdict::Go,
            Right::Ask => Verdict::Ask,
        }
    }

    /// A send, a payment, a post, a deletion: asked by a tap every time, or never.
    pub fn dangerous_step(&self) -> Verdict {
        match self.dangerous {
            Right::Never => {
                Verdict::Refuse(crate::tr!("Отправлять, покупать и удалять запрещено в листе «Что можно на экране»."))
            }
            Right::Allow | Right::Ask => Verdict::Ask,
        }
    }

    /// The frames going to a model away from this Mac. `yes` — allowed in this work. Its refusal ends the work and is
    /// said to the person, in `lang`.
    pub fn screen_online(&self, yes: bool, lang: &str) -> Verdict {
        match self.online {
            Right::Never => Verdict::Refuse(crate::talk::pack::of(lang).screen.online_never.to_string()),
            Right::Allow => Verdict::Go,
            Right::Ask if yes => Verdict::Go,
            Right::Ask => Verdict::Ask,
        }
    }

    /// «Всегда»: the app goes on the list as allowed.
    pub fn allow_app(&mut self, app: &App) {
        if NEVER_APPS.contains(&app.bundle.as_str()) {
            return;
        }
        match self.apps.iter_mut().find(|rule| rule.bundle == app.bundle) {
            Some(rule) => rule.right = Right::Allow,
            None => self.apps.push(AppRule { bundle: app.bundle.clone(), name: app.name.clone(), right: Right::Allow }),
        }
    }
}

/// The rights as stored now.
pub fn read(settings: &SettingsService) -> TouchRights {
    settings.get(&TOUCH_RIGHTS, None).unwrap_or_default()
}

/// The sheet as the panel shows it: the stored rights and the apps that are never touched.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RightsView {
    #[serde(flatten)]
    pub rights: TouchRights,
    pub never: Vec<&'static str>,
}

pub fn view(rights: TouchRights) -> RightsView {
    RightsView { rights, never: NEVER_APPS.to_vec() }
}

/// A part of the rights from the panel (`PUT /api/v1/touch/rights`) over the stored ones: what it does not name stays,
/// `apps` replaces the list whole.
pub fn changed(mut rights: TouchRights, body: &Value) -> Result<TouchRights, ApiError> {
    let Some(given) = body.as_object() else {
        return Err(ApiError::bad_request(crate::tr!("Нужен объект с правами управления экраном.")));
    };
    for (field, right) in [
        ("act", &mut rights.act),
        ("open", &mut rights.open),
        ("dangerous", &mut rights.dangerous),
        ("online", &mut rights.online),
    ] {
        let Some(value) = given.get(field) else { continue };
        *right = value
            .as_str()
            .and_then(Right::parse)
            .ok_or_else(|| ApiError::bad_request(crate::tr!("{field}: allow, ask или never.", field = field)))?;
    }
    if rights.dangerous == Right::Allow {
        rights.dangerous = Right::Ask;
    }
    for (field, value, max) in [("steps", &mut rights.steps, STEPS_MAX), ("minutes", &mut rights.minutes, MINUTES_MAX)]
    {
        let Some(given) = given.get(field) else { continue };
        let number = given.as_u64().filter(|number| (1..=u64::from(max)).contains(number)).ok_or_else(|| {
            ApiError::bad_request(crate::tr!("{field}: число от 1 до {max}.", field = field, max = max))
        })?;
        *value = number as u32;
    }
    if let Some(apps) = given.get("apps") {
        let list: Vec<AppRule> = serde_json::from_value(apps.clone())
            .map_err(|_| ApiError::bad_request(crate::tr!("apps: список правил приложений.")))?;
        let mut kept: Vec<AppRule> = Vec::new();
        for rule in list {
            let bundle = rule.bundle.trim().to_string();
            let fits = !bundle.is_empty()
                && bundle.len() <= 255
                && bundle.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b));
            if !fits {
                return Err(ApiError::bad_request(crate::tr!("Не похоже на приложение: {bundle}", bundle = bundle)));
            }
            if !kept.iter().any(|kept| kept.bundle == bundle) {
                kept.push(AppRule { bundle, name: rule.name.trim().chars().take(80).collect(), right: rule.right });
            }
        }
        if kept.len() > APPS_MAX {
            return Err(ApiError::bad_request(crate::tr!("Не больше {max} приложений.", max = APPS_MAX)));
        }
        rights.apps = kept;
    }
    Ok(rights)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn app(bundle: &str) -> App {
        App { bundle: bundle.into(), name: bundle.into() }
    }

    #[test]
    fn by_default_it_clicks_and_opens_and_asks_for_the_screen_online_and_dangerous_steps() {
        let rights = TouchRights::default();
        assert_eq!(rights.in_app(Some(&app("com.apple.Notes")), false), Verdict::Go);
        assert_eq!(rights.in_app(None, false), Verdict::Go);
        assert_eq!(rights.opening(&app("com.apple.mail"), false), Verdict::Go);
        assert_eq!(rights.screen_online(false, "ru"), Verdict::Ask);
        assert_eq!(rights.screen_online(true, "ru"), Verdict::Go);
        let never = TouchRights { online: Right::Never, ..TouchRights::default() };
        let refused = Verdict::Refuse(crate::talk::pack::of("en").screen.online_never.to_string());
        assert_eq!(never.screen_online(true, "en"), refused);
        assert_eq!(rights.dangerous_step(), Verdict::Ask);
    }

    #[test]
    fn a_sheet_that_asks_takes_a_yes_for_the_work() {
        let rights = TouchRights { act: Right::Ask, open: Right::Ask, ..TouchRights::default() };
        assert_eq!(rights.in_app(Some(&app("com.apple.Notes")), false), Verdict::Ask);
        assert_eq!(rights.in_app(Some(&app("com.apple.Notes")), true), Verdict::Go);
        assert_eq!(rights.opening(&app("com.apple.mail"), false), Verdict::Ask);
        assert_eq!(rights.opening(&app("com.apple.mail"), true), Verdict::Go);
    }

    #[test]
    fn an_app_allowed_on_the_list_opens_without_a_question_unless_opening_is_never() {
        let mut rights = TouchRights { open: Right::Ask, ..TouchRights::default() };
        rights.allow_app(&app("com.anthropic.claudefordesktop"));
        assert_eq!(rights.opening(&app("com.anthropic.claudefordesktop"), false), Verdict::Go);
        assert_eq!(rights.opening(&app("com.apple.mail"), false), Verdict::Ask);
        rights.open = Right::Never;
        assert!(matches!(rights.opening(&app("com.anthropic.claudefordesktop"), true), Verdict::Refuse(_)));
    }

    #[test]
    fn duowave_and_the_password_apps_are_never_touched() {
        let mut rights = TouchRights::default();
        rights.apps.push(AppRule { bundle: "app.duowave.desktop".into(), name: "DuoWave".into(), right: Right::Allow });
        for bundle in NEVER_APPS {
            assert!(matches!(rights.in_app(Some(&app(bundle)), true), Verdict::Refuse(_)));
            assert!(matches!(rights.opening(&app(bundle), true), Verdict::Refuse(_)));
        }
        rights.allow_app(&app("com.apple.keychainaccess"));
        assert_eq!(rights.rule_of("com.apple.keychainaccess"), Some(Right::Never));
    }

    #[test]
    fn an_app_rule_wins_over_the_default_but_never_stops_everything() {
        let mut rights = TouchRights { act: Right::Ask, ..TouchRights::default() };
        rights.allow_app(&app("com.apple.Notes"));
        assert_eq!(rights.in_app(Some(&app("com.apple.Notes")), false), Verdict::Go);
        assert_eq!(rights.in_app(Some(&app("com.apple.Safari")), false), Verdict::Ask);
        rights.act = Right::Allow;
        rights.apps.push(AppRule { bundle: "com.apple.Safari".into(), name: "Safari".into(), right: Right::Never });
        assert!(matches!(rights.in_app(Some(&app("com.apple.Safari")), true), Verdict::Refuse(_)));
        rights.act = Right::Never;
        assert!(matches!(rights.in_app(Some(&app("com.apple.Notes")), true), Verdict::Refuse(_)));
    }

    #[test]
    fn a_dangerous_step_is_never_allowed_without_asking() {
        let rights = changed(TouchRights::default(), &json!({"dangerous": "allow"})).unwrap();
        assert_eq!(rights.dangerous, Right::Ask);
        assert_eq!(rights.dangerous_step(), Verdict::Ask);
        let rights = changed(rights, &json!({"dangerous": "never"})).unwrap();
        assert!(matches!(rights.dangerous_step(), Verdict::Refuse(_)));
    }

    #[test]
    fn the_panel_changes_a_part_and_bad_values_are_refused() {
        let rights = changed(
            TouchRights::default(),
            &json!({"open": "ask", "steps": 12, "apps": [
                {"bundle": "com.apple.Notes", "name": "Заметки", "right": "allow"},
                {"bundle": "com.apple.Notes", "name": "Дубль", "right": "never"}
            ]}),
        )
        .unwrap();
        assert_eq!(rights.open, Right::Ask);
        assert_eq!(rights.act, Right::Allow);
        assert_eq!(rights.steps, 12);
        assert_eq!(rights.apps.len(), 1);
        assert!(changed(TouchRights::default(), &json!({"steps": 0})).is_err());
        assert!(changed(TouchRights::default(), &json!({"act": "maybe"})).is_err());
        assert!(
            changed(TouchRights::default(), &json!({"apps": [{"bundle": "a b", "name": "", "right": "ask"}]})).is_err()
        );
    }

    #[test]
    fn a_stored_sheet_without_new_fields_reads_with_their_defaults() {
        let rights: TouchRights = serde_json::from_value(json!({"act": "ask"})).unwrap();
        assert_eq!(rights.act, Right::Ask);
        assert_eq!((rights.open, rights.online, rights.dangerous), (Right::Allow, Right::Ask, Right::Ask));
        assert_eq!((rights.steps, rights.minutes), (STEPS_DEFAULT, MINUTES_DEFAULT));
    }
}
