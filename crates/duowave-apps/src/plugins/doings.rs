//! What a personal app did for somebody, into the home's event log (docs/architecture/course.md, «Who writes what»):
//! they signed in to an account in it or out, let a model into what it keeps of theirs, it sent something in their
//! name. The app says so itself (`POST /api/v1/apps/host/event`), so the log has `told`.
//!
//! The form is closed: words of a list and numbers. An app like this keeps people's letters, and nothing of them —
//! a text, a name, a phone — has a field to come in by.
use std::collections::HashMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::person::Who;
use crate::course::{self, kinds, Event, How};

/// Events one app may write in a minute: a person does less, and an app in a loop does not push out the rest.
const A_MINUTE: u32 = 60;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Doing {
    /// Whose doing it was, as the hub told the app with the call (`request.person`); `none` — the app's own.
    #[serde(default)]
    person: Value,
    did: Did,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
enum Did {
    Account {
        what: Turn,
        /// Whose key of the service the account is signed in with: DuoWave's or the person's own.
        key: KeyOf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        why: Option<Why>,
    },
    Ai {
        what: Switched,
        /// How many of the person's chats, folders or the like; none — all of them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chats: Option<u32>,
    },
    Sent {
        by: By,
        /// Characters.
        length: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Turn {
    In,
    Out,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum KeyOf {
    Ours,
    Own,
}

/// Why an account was left.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Why {
    /// The person asked.
    Asked,
    /// They are no more in the home.
    Gone,
    /// It was not known whose it is.
    Whose,
    /// The service ended it.
    Ended,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Switched {
    On,
    Off,
}

/// How something was sent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum By {
    Hand,
    Voice,
    Ai,
}

impl Doing {
    /// The event of it; `title` — the app's, for whoever reads the log.
    fn event(&self, app: &str, title: &str) -> Event {
        let who = match Who::of(&self.person) {
            Who::Person(id) => course::person(&id),
            Who::Home => course::HOUSEHOLD.to_string(),
            Who::Nobody => course::DUOWAVE.to_string(),
        };
        let (kind, inside) = match &self.did {
            Did::Account { .. } => (kinds::APP_ACCOUNT, "account"),
            Did::Ai { .. } => (kinds::APP_AI, "ai"),
            Did::Sent { .. } => (kinds::APP_SENT, "sent"),
        };
        let mut data = json!(self.did)[inside].take();
        data["app"] = json!(app);
        // It comes apart from the call it was done in: no course is known here.
        Event::new(course::NONE, kind, who, How::Told).text(title).data(data)
    }
}

/// How many each app wrote in the minute that runs.
#[derive(Default)]
pub struct Doings(Mutex<HashMap<String, (u64, u32)>>);

impl Doings {
    /// The event of what an app said it did, or why there is none: its status and words for the app's maker.
    pub fn take(&self, app: &str, title: &str, told: Value) -> Result<Event, (u16, String)> {
        let doing: Doing = serde_json::from_value(told).map_err(|error| (400, error.to_string()))?;
        let event = doing.event(app, title);
        let minute = event.at / 60_000;
        let mut counted = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let (at, count) = counted.entry(app.to_string()).or_insert((minute, 0));
        if *at != minute {
            (*at, *count) = (minute, 0);
        }
        *count += 1;
        if *count > A_MINUTE {
            return Err((429, format!("more than {A_MINUTE} events a minute")));
        }
        Ok(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(app: &str, body: Value) -> Result<Event, (u16, String)> {
        Doings::default().take(app, "Письма", body)
    }

    #[test]
    fn what_an_app_did_is_told_with_whose_it_was_and_no_more() {
        let anna = json!({ "kind": "person", "id": "anna-id" });
        let sent =
            told("letters", json!({ "person": anna, "did": { "sent": { "by": "voice", "length": 24 } } })).unwrap();
        assert_eq!((sent.kind.as_str(), sent.who.as_str(), sent.how), ("app.sent", "person-anna-id", How::Told));
        assert_eq!(sent.data, Some(json!({ "app": "letters", "by": "voice", "length": 24 })));
        assert_eq!(sent.text.as_deref(), Some("Письма"));

        let left = json!({ "did": { "account": { "what": "out", "key": "ours", "why": "gone" } } });
        let left = told("letters", left).unwrap();
        assert_eq!((left.kind.as_str(), left.who.as_str()), ("app.account", "duowave"), "nobody asked for it");
        assert_eq!(left.data, Some(json!({ "app": "letters", "what": "out", "key": "ours", "why": "gone" })));

        let ai = json!({ "person": { "kind": "home" }, "did": { "ai": { "what": "off", "chats": 3 } } });
        let ai = told("letters", ai).unwrap();
        assert_eq!((ai.kind.as_str(), ai.who.as_str()), ("app.ai", "household"));
    }

    #[test]
    fn a_word_of_a_letter_has_no_field_to_come_in_by() {
        for did in [
            json!({ "sent": { "by": "voice", "length": 24, "text": "код 4815" } }),
            json!({ "sent": { "by": "Анна", "length": 24 } }),
            json!({ "sent": { "by": "hand", "length": "код 4815" } }),
            json!({ "account": { "what": "in", "key": "+44 20 7946 0000" } }),
            json!({ "letter": { "from": "Анна" } }),
        ] {
            let refused = told("letters", json!({ "did": did })).unwrap_err();
            assert_eq!(refused.0, 400, "{did}");
        }
        let beside = json!({ "did": { "ai": { "what": "on" } }, "text": "код 4815" });
        assert_eq!(told("letters", beside).unwrap_err().0, 400);
        // A person's id is an id: anything else there is nobody.
        let named =
            json!({ "person": { "kind": "person", "id": "Анна, код 4815" }, "did": { "ai": { "what": "on" } } });
        assert_eq!(told("letters", named).unwrap().who, "duowave");
    }

    #[test]
    fn an_app_in_a_loop_is_stopped_and_the_others_are_not() {
        let doings = Doings::default();
        let once = || json!({ "did": { "sent": { "by": "hand", "length": 1 } } });
        let refused = (0..200).filter(|_| doings.take("loop", "", once()).is_err()).count();
        // A minute may turn over in the middle of the loop.
        assert!((80..=140).contains(&refused), "{refused}");
        assert!(doings.take("letters", "", once()).is_ok());
    }
}
