//! Who called a personal app (docs/plans/duogram-page.md, part 1; docs/plugins/AUTHORING.md, «Своё у каждого»).
//!
//! An app is told nothing of who is looking at it. One that keeps something of each person's own — a messenger's
//! account — has to know, and says so in its manifest: `"personal": true`. For such an app the hub writes
//! `request.person` into the input of its every call, at the one place all calls pass (`PluginHost::call`):
//!
//! - `{"kind": "person", "id": "<id>"}` — a person of the home: their panel, their phone, their computer;
//! - `{"kind": "home"}` — somebody of the home, not known who: a speaker in a room, a computer that did not say whose
//!   it is;
//! - `{"kind": "none"}` — nobody asked: the app's own schedule, a script with a key, another app.
//!
//! The person comes from the root of the call's trail, never from the input: what a window wrote there itself is
//! overwritten. An input that is no object carries no person at all, and the app reads that as `none`.
use serde_json::{json, Value};

use super::phrases::REQUEST;
use crate::bus::trail::Root;
use crate::bus::Trail;
use crate::core::identity::PrincipalKind;

/// The folder of an app's own files where each person has theirs: `files/app/<id>/people/<person>/…`. Nobody else is
/// given them, whoever asks (plugins/files.rs, bus/providers/files).
pub const PEOPLE: &str = "people";

/// The one row all computers share that did not say who sits at them (`helper_principal`, platform/http/caller.rs): a
/// user by its kind, and nobody in particular.
pub(super) const HELPER: &str = "helper";

/// Who a call comes from, as a personal app is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Who {
    /// A person of the home, by their id.
    Person(String),
    /// Somebody of the home, not known who.
    Home,
    /// Nobody asked.
    Nobody,
}

impl Who {
    /// By the trail a call to `app` comes with, before it enters the app. An app that passes a person's request on to
    /// another is not that person: what the other keeps for them is not the first one's to read.
    pub fn calls(trail: &Trail, app: &str) -> Who {
        if trail.chain.iter().any(|entered| entered != app) {
            return Who::Nobody;
        }
        match &*trail.root {
            Root::Principal(principal) => match principal.kind {
                PrincipalKind::User if principal.id == HELPER => Who::Home,
                PrincipalKind::User => Who::Person(principal.id.clone()),
                PrincipalKind::Household => Who::Home,
                PrincipalKind::ApiKey | PrincipalKind::System => Who::Nobody,
            },
            Root::App(_) => Who::Nobody,
        }
    }

    /// The person's id, when it is one.
    pub fn person(&self) -> Option<&str> {
        match self {
            Who::Person(id) => Some(id),
            Who::Home | Who::Nobody => None,
        }
    }

    /// The same read back from what an app was told: an app says with it whose doing something was (doings.rs).
    /// Anything else is nobody.
    pub fn of(told: &Value) -> Who {
        let id = told["id"].as_str().filter(|id| {
            (1..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        });
        match (told["kind"].as_str(), id) {
            (Some("person"), Some(id)) => Who::Person(id.to_string()),
            (Some("home"), _) => Who::Home,
            _ => Who::Nobody,
        }
    }

    fn told(&self) -> Value {
        match self {
            Who::Person(id) => json!({ "kind": "person", "id": id }),
            Who::Home => json!({ "kind": "home" }),
            Who::Nobody => json!({ "kind": "none" }),
        }
    }

    /// The call's input with `request.person` written by the hub, over whatever was there. No input is an empty one.
    pub fn settle(&self, mut input: Value) -> Value {
        if input.is_null() {
            input = json!({});
        }
        if let Some(fields) = input.as_object_mut() {
            let request = fields.entry(REQUEST).or_insert_with(|| json!({}));
            if !request.is_object() {
                *request = json!({});
            }
            request["person"] = self.told();
        }
        input
    }
}

/// Whose a path below an app's own folder is: `people/<id>/…` — that person's; `people` itself — nobody's (`""`), as
/// it lists who has something there. None — the app's common files.
///
/// A Mac's disk and Windows' do not tell `People` from `people`, and Windows opens `people.` and `people:x` as it too:
/// every such name counts as the folder. A person's id has no other spelling: any other is nobody's.
pub fn whose<'a>(mut path: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let first = path.next()?;
    let bare = first.split(':').next().unwrap_or(first).trim_end_matches(['.', ' ']);
    bare.eq_ignore_ascii_case(PEOPLE).then(|| path.next().unwrap_or_default())
}

/// The same of a path written with slashes, as an app's window and its tools name their files.
pub fn whose_file(path: &str) -> Option<&str> {
    whose(path.split(['/', '\\']).filter(|part| !part.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::identity::principal::{household_principal, system, user_principal};
    use crate::core::identity::{Principal, Role};

    fn anna() -> Principal {
        user_principal("anna-id", "Анна", Role::Member, None)
    }

    #[test]
    fn a_person_is_told_by_id_a_room_as_the_home_and_the_rest_as_nobody() {
        let calls = |trail: Trail| Who::calls(&trail, "chats");
        assert_eq!(calls(Trail::principal(&anna())), Who::Person("anna-id".into()));
        assert_eq!(calls(Trail::principal(&household_principal(Role::Member, None))), Who::Home);
        let computer = user_principal("helper", "Турбо", Role::Member, None);
        assert_eq!(calls(Trail::principal(&computer)), Who::Home, "a computer that did not say who sits at it");
        assert_eq!(calls(Trail::app("chats")), Who::Nobody, "its own schedule");
        assert_eq!(calls(Trail::principal(&system())), Who::Nobody);
        let key = Principal { kind: PrincipalKind::ApiKey, ..anna() };
        assert_eq!(calls(Trail::principal(&key)), Who::Nobody, "a script is not the person");
    }

    #[test]
    fn another_app_does_not_come_as_the_person_who_opened_it() {
        let through = Trail::principal(&anna()).entering("other").unwrap();
        assert_eq!(Who::calls(&through, "chats"), Who::Nobody);
        let itself = Trail::principal(&anna()).entering("chats").unwrap();
        assert_eq!(Who::calls(&itself, "chats"), Who::Person("anna-id".into()), "its own call into itself");
    }

    #[test]
    fn what_a_window_wrote_as_the_person_is_overwritten() {
        let who = Who::Person("anna-id".into());
        let forged = json!({ "chat": 7, "request": { "text": "x", "person": { "kind": "person", "id": "boris-id" } } });
        assert_eq!(
            who.settle(forged),
            json!({ "chat": 7, "request": { "text": "x", "person": { "kind": "person", "id": "anna-id" } } })
        );
        assert_eq!(who.settle(json!({ "request": "boris" }))["request"]["person"]["id"], "anna-id");
        assert_eq!(who.settle(Value::Null), json!({ "request": { "person": { "kind": "person", "id": "anna-id" } } }));
        assert_eq!(Who::Home.settle(json!({})), json!({ "request": { "person": { "kind": "home" } } }));
        // No object — nowhere to write it, and nothing the window could pass for it either.
        assert_eq!(who.settle(json!(["person", "boris-id"])), json!(["person", "boris-id"]));
    }

    #[test]
    fn a_persons_folder_is_theirs_and_the_rest_is_the_apps() {
        assert_eq!(whose_file("people/anna-id/photo.jpg"), Some("anna-id"));
        assert_eq!(whose_file("/people//anna-id/photo.jpg"), Some("anna-id"));
        assert_eq!(whose_file("people"), Some(""));
        for same in
            ["People/anna-id/a", "PEOPLE/anna-id/a", "people./anna-id/a", "people /anna-id/a", "people:x/anna-id"]
        {
            assert_eq!(whose_file(same), Some("anna-id"), "{same}: the same folder on some disk");
        }
        assert_eq!(whose_file("photo.jpg"), None);
        assert_eq!(whose_file("tmp/people/x"), None);
        assert_eq!(whose_file("peoples/x"), None);
        assert_eq!(whose_file(""), None);
    }
}
