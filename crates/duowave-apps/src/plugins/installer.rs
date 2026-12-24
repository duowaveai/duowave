//! Who put an app into the home (docs/plans/duogram-page.md, «Its place in the menu»): a person's id for each app that
//! a person installed.
//!
//! A new app takes a place in everyone's menu by itself (docs/plans/app-places.md, decision 4). A personal one
//! (`"personal": true`, person.rs) is not for everyone: a messenger one person signed in to would come up in the menu of
//! those who never asked for it. It takes the place with whoever installed it, for the others it waits in the setup.
//!
//! - Only a person is noted. Installed from the household's screen, by a key or by the hub itself, an app has nobody's
//!   name and stands as every other one does; so do the ones installed before this was kept.
//! - The first install is what counts: an update leaves the note as it is, a removal takes it along.
//! - It lies beside the counts (badges.rs) in the `state` table, and a move of the hub carries it the same way.
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::core::events::Actor;
use crate::core::identity::principal::{Principal, PrincipalKind};
use crate::storage::{Db, StateStore};

/// Its kind in the `state` table: a row an app.
pub const STORE: &str = "app_installers";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct By {
    person: String,
}

/// Who installed the apps.
pub struct Installers {
    store: StateStore<By>,
}

impl Installers {
    pub fn open(db: Arc<Db>) -> Installers {
        Installers { store: StateStore::open(db, STORE) }
    }

    /// An app came into the home for the first time.
    pub fn note(&self, app: &str, actor: Option<&Actor>) {
        let person = actor.filter(|actor| actor.kind == PrincipalKind::User && actor.id != super::person::HELPER);
        self.store.set(app, person.map(|actor| By { person: actor.id.clone() }).into_iter().collect());
    }

    /// Whether a person installed the app, and not the one who asks.
    pub fn is_another(&self, app: &str, principal: &Principal) -> bool {
        let asks = (principal.kind == PrincipalKind::User).then_some(principal.id.as_str());
        self.store.get(app).first().is_some_and(|by| asks != Some(by.person.as_str()))
    }

    /// An app that is taken away takes the note along.
    pub fn forget(&self, app: &str) {
        self.store.set(app, Vec::new());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::identity::principal::{household_principal, user_principal};
    use crate::core::identity::Role;

    #[test]
    fn an_app_is_its_installer_s_until_it_is_taken_away() {
        let db = Arc::new(Db::memory());
        let installers = Installers::open(db.clone());
        let person = |id: &str| user_principal(id, id, Role::Member, None);
        let (anna, boris, home) = (person("anna"), person("boris"), household_principal(Role::Member, None));
        assert!(!installers.is_another("mail", &boris), "nobody is known: an app like every other");

        installers.note("mail", Some(&Actor::from(&anna)));
        // Kept over a restart.
        for installers in [&installers, &Installers::open(db.clone())] {
            assert!(!installers.is_another("mail", &anna));
            assert!(installers.is_another("mail", &boris));
            assert!(installers.is_another("mail", &home), "the household's screen is nobody's own");
        }

        installers.forget("mail");
        assert!(!installers.is_another("mail", &boris));
        installers.note("radio", Some(&Actor::from(&home)));
        installers.note("clock", None);
        // The row all the computers share that did not say whose they are.
        installers.note("notes", Some(&Actor::from(&person("helper"))));
        assert!(["radio", "clock", "notes"].iter().all(|app| !installers.is_another(app, &anna)));
    }
}
