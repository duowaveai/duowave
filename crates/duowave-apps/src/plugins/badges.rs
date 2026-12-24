//! The count on an app's row in the panel's menu (docs/plans/app-places.md, «A count on the row»): how many new things
//! wait in the app. The app says it (`host.badge`, `PUT /api/v1/apps/host/badge`), the panel gets it with the app's part.
//!
//! - A count is everyone's who sees the app, or one person's. Their own, when the app keeps one for them, goes before
//!   everyone's, and nobody else's panel gets it.
//! - Zero takes the number off the row and is kept: the panel knows then that the app counts.
//! - It is working state beside the app's data, in the `state` table: a restart keeps it, a move of the hub carries it
//!   (placement/transfer.rs), the app does not find it among its keys, nor its history among the data.
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::core::identity::principal::{Principal, PrincipalKind};
use crate::storage::{Db, StateStore};

/// Its kind in the `state` table: a row an app.
pub const STORE: &str = "app_badges";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Count {
    /// Whose it is; none, everyone's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    person: Option<String>,
    count: u32,
}

/// What an app said: a whole number from zero and, when it names one, a person's id. A person named wrong is refused and
/// never read as everyone: one person's number is not for the others.
pub fn read(count: &Value, person: Option<&Value>) -> Result<(u32, Option<String>), String> {
    let whole = count.as_u64().or_else(|| {
        let number = count.as_f64()?;
        (number >= 0.0 && number.fract() == 0.0).then_some(number as u64)
    });
    let Some(whole) = whole else {
        let said: String = count.to_string().chars().take(60).collect();
        return Err(crate::tr!(plugins::badge_count, said = said));
    };
    let person = match person {
        None => None,
        Some(Value::String(id)) if !id.is_empty() => Some(id.clone()),
        Some(_) => return Err(crate::tr!(plugins::badge_person)),
    };
    Ok((u32::try_from(whole).unwrap_or(u32::MAX), person))
}

/// The counts of all the apps.
pub struct Badges {
    db: Arc<Db>,
    store: StateStore<Count>,
    /// One change at a time: an app's counts are written together.
    turn: Mutex<()>,
}

impl Badges {
    pub fn open(db: Arc<Db>) -> Badges {
        Badges { store: StateStore::open(db.clone(), STORE), db, turn: Mutex::new(()) }
    }

    /// Sets the count the app said; whether anything changed.
    pub fn set(&self, app: &str, count: &Value, person: Option<&Value>) -> Result<bool, String> {
        let (count, person) = read(count, person)?;
        let people = match &person {
            None => None,
            Some(id) => {
                let people = self.people()?;
                if !people.contains(id) {
                    let person: String = id.chars().take(60).collect();
                    return Err(crate::tr!(plugins::badge_nobody, person = person));
                }
                Some(people)
            }
        };
        let _turn = self.turn.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut counts = self.store.get(app);
        match counts.iter_mut().find(|entry| entry.person == person) {
            Some(entry) if entry.count == count => return Ok(false),
            Some(entry) => entry.count = count,
            None => counts.push(Count { person, count }),
        }
        // Whoever left the home took their count along.
        if let Some(people) = people {
            counts.retain(|entry| entry.person.as_ref().is_none_or(|id| people.contains(id)));
        }
        self.store.set(app, counts);
        Ok(true)
    }

    /// The count this caller's panel gets, a zero too; none, the app keeps none for them.
    pub fn of(&self, app: &str, principal: &Principal) -> Option<u32> {
        let counts = self.store.get(app);
        let whose = |person: Option<&str>| counts.iter().find(|entry| entry.person.as_deref() == person);
        let own = (principal.kind == PrincipalKind::User).then(|| whose(Some(&principal.id))).flatten();
        own.or_else(|| whose(None)).map(|entry| entry.count)
    }

    /// An app that is taken away takes its counts along.
    pub fn forget(&self, app: &str) {
        self.store.set(app, Vec::new());
    }

    fn people(&self) -> Result<HashSet<String>, String> {
        self.db
            .with(|c| c.prepare("SELECT id FROM users")?.query_map([], |row| row.get(0))?.collect())
            .map_err(|_| crate::tr!(plugins::storage_cannot_be_read))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::identity::principal::{household_principal, user_principal};
    use crate::core::identity::Role;
    use serde_json::json;

    fn home(people: &[&str]) -> Arc<Db> {
        let db = Arc::new(Db::memory());
        for id in people {
            db.with(|c| {
                c.execute(
                    "INSERT INTO users (id, name, role, status, created_at, updated_at) VALUES (?1, ?1, 'member', 'active', 'now', 'now')",
                    [id],
                )
            })
            .unwrap();
        }
        db
    }

    fn person(id: &str) -> Principal {
        user_principal(id, id, Role::Member, None)
    }

    #[test]
    fn a_count_is_everyones_or_one_persons_and_outlives_a_restart() {
        let db = home(&["anna", "ivan"]);
        let badges = Badges::open(db.clone());
        let household = household_principal(Role::Member, None);
        assert_eq!(badges.of("feed", &person("anna")), None, "an app that never counted");

        assert_eq!(badges.set("feed", &json!(5), None), Ok(true));
        assert_eq!(badges.set("feed", &json!(5), None), Ok(false), "the same count: nothing to tell");
        for caller in [person("anna"), person("ivan"), household.clone()] {
            assert_eq!(badges.of("feed", &caller), Some(5));
        }

        // One person's: theirs goes before everyone's, the others and the shared panel do not see it.
        assert_eq!(badges.set("chat", &json!(100), Some(&json!("anna"))), Ok(true));
        assert_eq!(badges.of("chat", &person("anna")), Some(100));
        assert_eq!((badges.of("chat", &person("ivan")), badges.of("chat", &household)), (None, None));
        assert_eq!(badges.set("feed", &json!(0), Some(&json!("ivan"))), Ok(true));
        assert_eq!((badges.of("feed", &person("ivan")), badges.of("feed", &person("anna"))), (Some(0), Some(5)));

        let again = Badges::open(db);
        assert_eq!(again.of("chat", &person("anna")), Some(100), "after a restart");
        again.forget("chat");
        assert_eq!(again.of("chat", &person("anna")), None);
        assert_eq!(again.of("feed", &person("anna")), Some(5), "another app's stays");
    }

    #[test]
    fn a_wrong_count_or_person_is_refused_and_changes_nothing() {
        let db = home(&["anna"]);
        let badges = Badges::open(db.clone());
        badges.set("feed", &json!(3), None).unwrap();
        for wrong in [json!("5"), json!(-1), json!(1.5), json!(null), json!(true), json!([2])] {
            assert!(badges.set("feed", &wrong, None).is_err(), "{wrong}");
        }
        // A person named wrong is not everyone.
        for wrong in [json!(null), json!(""), json!(7), json!({ "id": "anna" }), json!("nobody")] {
            assert!(badges.set("feed", &json!(9), Some(&wrong)).is_err(), "{wrong}");
        }
        assert_eq!(badges.of("feed", &person("anna")), Some(3));
        assert_eq!(badges.set("feed", &json!(4.0), None), Ok(true), "a whole number however it is written");
        assert_eq!(badges.set("feed", &json!(9_000_000_000_000_u64), None), Ok(true));
        assert_eq!(badges.of("feed", &person("anna")), Some(u32::MAX));
    }

    #[test]
    fn whoever_left_the_home_takes_their_count_along() {
        let db = home(&["anna", "ivan"]);
        let badges = Badges::open(db.clone());
        badges.set("chat", &json!(1), Some(&json!("anna"))).unwrap();
        db.with(|c| c.execute("DELETE FROM users WHERE id = 'anna'", [])).unwrap();
        badges.set("chat", &json!(2), Some(&json!("ivan"))).unwrap();
        assert_eq!((badges.of("chat", &person("anna")), badges.of("chat", &person("ivan"))), (None, Some(2)));
    }
}
