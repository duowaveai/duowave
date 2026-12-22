//! `POST /api/v1/setup/done` (docs/plans/simpler-hub.md, 6e): the first steps ended, finished or skipped, and what was
//! advised and picked in them goes into the event log as `setup.done` (rule 4), so the night and the advice can learn
//! from it. The gateway adds what it knows of the computer: its tier, its system, whether it is a laptop (none on a
//! station).
//!
//! The body: `{branch: computer|speaker|server, outcome: finished|skipped, at?: string, lang: string,
//! picks: [{what, advised?, picked?}]}`; `what` is one of hearing, voice, brain, agent, wake, sleep, phone, speaker,
//! tools, turbo, each at most once. The answer is the event's data as written. Short fields only: no keys, no
//! settings' values, nothing a person typed beyond the ids of what they picked.

use std::sync::Arc;

use axum::extract::State;
use axum::routing::post;
use axum::Router;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::app::App;
use crate::core::identity::permissions::STATION_VIEW;
use crate::core::identity::principal::PrincipalKind;
use crate::course::{self, kinds, Event, How};
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller};

pub const BRANCHES: [&str; 3] = ["computer", "speaker", "server"];
pub const OUTCOMES: [&str; 2] = ["finished", "skipped"];
pub const WHATS: [&str; 10] =
    ["hearing", "voice", "brain", "agent", "wake", "sleep", "phone", "speaker", "tools", "turbo"];
/// A language's code (`ru`, `pt-BR`) is no longer than this.
const LANG_MAX: usize = 16;
/// The panel's time of the end (ISO 8601) is no longer than this.
const AT_MAX: usize = 32;
/// What was advised or picked is a model's or an option's id: no longer than this.
const PICK_MAX: usize = 64;

pub fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/v1/setup/done", post(done))
}

#[derive(Debug, Deserialize)]
pub struct Done {
    pub branch: String,
    pub outcome: String,
    #[serde(default)]
    pub at: Option<String>,
    pub lang: String,
    #[serde(default)]
    pub picks: Vec<Pick>,
}

#[derive(Debug, Deserialize)]
pub struct Pick {
    pub what: String,
    #[serde(default)]
    pub advised: Option<String>,
    #[serde(default)]
    pub picked: Option<String>,
}

/// A short id: letters, digits and `-_.:/@+` only, at most `max` characters; empty is none.
fn short(value: Option<&str>, max: usize, field: &str) -> Result<Option<String>, ApiError> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else { return Ok(None) };
    let fits =
        value.chars().count() <= max && value.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:/@+".contains(c));
    if !fits {
        return Err(ApiError::bad_request(crate::tr!(services::setup_field_is_wrong, field = field)));
    }
    Ok(Some(value.to_string()))
}

fn one_of(value: &str, list: &[&str], field: &str) -> Result<String, ApiError> {
    list.iter()
        .find(|item| **item == value)
        .map(|item| item.to_string())
        .ok_or_else(|| ApiError::bad_request(crate::tr!(services::setup_field_is_wrong, field = field)))
}

/// The event's data from the body, checked: the branch, the outcome, the language and the picks.
pub fn checked(done: &Done) -> Result<Value, ApiError> {
    let branch = one_of(&done.branch, &BRANCHES, "branch")?;
    let outcome = one_of(&done.outcome, &OUTCOMES, "outcome")?;
    let lang = short(Some(&done.lang), LANG_MAX, "lang")?
        .ok_or_else(|| ApiError::bad_request(crate::tr!(services::setup_field_is_wrong, field = "lang")))?;
    let at = short(done.at.as_deref(), AT_MAX, "at")?;
    if done.picks.len() > WHATS.len() {
        return Err(ApiError::bad_request(crate::tr!(services::setup_field_is_wrong, field = "picks")));
    }
    let mut picks = Vec::with_capacity(done.picks.len());
    let mut seen = Vec::new();
    for pick in &done.picks {
        let what = one_of(&pick.what, &WHATS, "picks.what")?;
        if seen.contains(&what) {
            return Err(ApiError::bad_request(crate::tr!(services::setup_field_is_wrong, field = "picks.what")));
        }
        seen.push(what.clone());
        let mut row = json!({ "what": what });
        if let Some(advised) = short(pick.advised.as_deref(), PICK_MAX, "picks.advised")? {
            row["advised"] = advised.into();
        }
        if let Some(picked) = short(pick.picked.as_deref(), PICK_MAX, "picks.picked")? {
            row["picked"] = picked.into();
        }
        picks.push(row);
    }
    let mut data = json!({ "branch": branch, "outcome": outcome, "lang": lang, "picks": picks });
    if let Some(at) = at {
        data["at"] = at.into();
    }
    Ok(data)
}

async fn done(State(app): State<Arc<App>>, caller: Caller, Body(input): Body<Done>) -> ApiResult<Value> {
    let principal = caller.permitted(STATION_VIEW)?;
    let who = match principal.kind {
        PrincipalKind::User => course::person(&principal.id),
        PrincipalKind::Household => course::HOUSEHOLD.to_string(),
        PrincipalKind::ApiKey | PrincipalKind::System => {
            return Err(ApiError::forbidden(crate::tr!(services::setup_is_for_people)));
        }
    };
    let mut data = checked(&input)?;
    // What the gateway knows of the computer: a station's build knows none of it.
    if let Some(machine) = crate::computer::machine(&app).await {
        for field in ["tier", "os", "laptop"] {
            data[field] = machine.get(field).cloned().unwrap_or(Value::Null);
        }
    }
    app.db.course().write(Event::new(course::NONE, kinds::SETUP_DONE, who, How::Said).data(data.clone()));
    Ok(ok(data))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, Env};
    use crate::core::identity::principal::{api_key_principal, user_principal};
    use crate::core::identity::Role;

    fn body(value: Value) -> Done {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn the_end_of_the_first_steps_is_checked_and_capped() {
        let fine = body(json!({
            "branch": "computer", "outcome": "finished", "at": "2026-12-18T10:00:00.000Z", "lang": "ru",
            "picks": [{"what": "hearing", "advised": "parakeet-0.6b-v3", "picked": "parakeet-0.6b-v3"},
                      {"what": "voice", "advised": "piper-irina"}, {"what": "sleep", "picked": ""}]
        }));
        assert_eq!(
            checked(&fine).unwrap(),
            json!({
                "branch": "computer", "outcome": "finished", "at": "2026-12-18T10:00:00.000Z", "lang": "ru",
                "picks": [{"what": "hearing", "advised": "parakeet-0.6b-v3", "picked": "parakeet-0.6b-v3"},
                          {"what": "voice", "advised": "piper-irina"}, {"what": "sleep"}]
            })
        );
        let wrong = |value: Value| checked(&body(value)).is_err();
        let base = || json!({ "branch": "server", "outcome": "skipped", "lang": "en", "picks": [] });
        assert!(!wrong(base()));
        let with = |key: &str, value: Value| {
            let mut whole = base();
            whole[key] = value;
            whole
        };
        assert!(wrong(with("branch", json!("phone"))));
        assert!(wrong(with("outcome", json!("done"))));
        assert!(wrong(with("lang", json!(""))));
        assert!(wrong(with("lang", json!("x".repeat(17)))));
        assert!(wrong(with("at", json!("9".repeat(33)))));
        assert!(wrong(with("picks", json!([{"what": "mood"}]))));
        assert!(wrong(with("picks", json!([{"what": "voice"}, {"what": "voice"}]))));
        assert!(wrong(with("picks", json!([{"what": "voice", "picked": "a".repeat(65)}]))));
        assert!(wrong(with("picks", json!([{"what": "voice", "picked": "my secret words"}]))));
        let eleven: Vec<Value> = (0..11).map(|_| json!({"what": "voice"})).collect();
        assert!(wrong(with("picks", json!(eleven))));
    }

    #[tokio::test]
    async fn the_end_goes_into_the_log_as_the_person_said_it() {
        let app = App::build(Config::for_tests(&Env::from_pairs([("STATE_DIR", "")]))).unwrap();
        let person = Caller::local(app.clone(), Some(user_principal("u1", "Пётр", Role::Admin, None)));
        let input = body(json!({ "branch": "computer", "outcome": "skipped", "lang": "en",
                                 "picks": [{"what": "brain", "advised": "openrouter"}] }));
        let written = &done(State(app.clone()), person, Body(input)).await.unwrap().1;
        assert_eq!(written["outcome"], "skipped");

        let filter = course::Filter { kinds: vec![kinds::SETUP_DONE.into()], ..Default::default() };
        let events = course::read(&app.db, &filter).unwrap();
        assert_eq!(events.len(), 1);
        let event = &events[0].event;
        assert_eq!((event.who.as_str(), event.how), ("person-u1", How::Said));
        let data = event.data.clone().unwrap();
        assert_eq!(&data, written);
        assert_eq!(data["picks"], json!([{"what": "brain", "advised": "openrouter"}]));
        if cfg!(feature = "station") {
            assert!(data.get("tier").is_none(), "a station knows no tier: {data}");
        } else {
            assert!(["strong", "normal", "weak"].contains(&data["tier"].as_str().unwrap()), "{data}");
            assert!(data["os"].is_string() && data.get("laptop").is_some(), "{data}");
        }

        let key = Caller::local(app.clone(), Some(api_key_principal("k1", "key", &[STATION_VIEW.to_string()])));
        let input = body(json!({ "branch": "computer", "outcome": "finished", "lang": "en" }));
        assert!(done(State(app.clone()), key, Body(input)).await.is_err(), "a key is nobody's first steps");
    }
}
