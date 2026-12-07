//! Who sees an app's widgets (docs/plans/widgets-apps.md, §8, A1), computed from the app's rights:
//!
//! - `mcp/<c>` (any step, the connection or one of its tools), where `c` is for admins only: admins;
//! - `files/project/<name>` of a person's own project: that person; `files/person/<id>`, a person's own folder: that
//!   person;
//! - nothing narrower: everyone.
//!
//! When unsure, the narrowest wins: a connection or a project folder the home does not know (gone, or not made yet)
//! counts as for admins only, and a right over every connection (`mcp/*`, `*`) as over the admins' ones too. Sources
//! narrow together: an app that reads one person's project and an admins' connection is for that person if they are
//! an admin; two people's projects leave it for nobody.
//!
//! A right over every project's folder (`files/project/*`, the built-in «Папки») names no project: it does not narrow.
//! What such an app shows of a project is decided per call, in the chain of the person who looks.
//!
//! The gateway enforces it (plugins/routes.rs): the panel's app list leaves the app out for anyone outside, and their
//! calls for its cards are refused.
use std::collections::BTreeSet;
use std::sync::{Arc, Weak};

use crate::core::identity::principal::{Principal, PrincipalKind};
use crate::core::identity::Role;
use crate::mcp::McpService;
use crate::plugins::manifest::Permission;
use crate::storage::Db;

/// Who sees an app's widgets: everyone (the default), admins, one person; both at once narrow together.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Audience {
    /// Only admins.
    pub admins: bool,
    /// Only these people, every one of them at once: two different people leave nobody.
    pub people: BTreeSet<String>,
}

impl Audience {
    /// Whether this caller is in it. The gateway itself always is; the household's shared panel and a key only when
    /// the audience is wide enough for them (a key is never an admin, the household never a person).
    pub fn admits(&self, principal: &Principal) -> bool {
        if principal.kind == PrincipalKind::System {
            return true;
        }
        if self.admins && principal.role != Some(Role::Admin) {
            return false;
        }
        match self.people.len() {
            0 => true,
            1 => principal.kind == PrincipalKind::User && self.people.contains(&principal.id),
            _ => false,
        }
    }

    /// Everyone sees it.
    pub fn everyone(&self) -> bool {
        !self.admins && self.people.is_empty()
    }
}

/// What the audience is computed from: the home's connections and projects as they are now.
pub trait Facts: Send + Sync {
    /// Whether a connection is for admins only; none: the home has no such connection.
    fn admin_only(&self, connection: &str) -> Option<bool>;
    /// Every connection: its id and whether it is for admins only.
    fn connections(&self) -> Vec<(String, bool)>;
    /// The owners of the projects whose folder is `Projects/<name>` (`household` for the home's own).
    fn project_owners(&self, name: &str) -> Vec<String>;
}

/// No facts: every connection and project is unknown, so each narrows to admins.
pub struct NoFacts;

impl Facts for NoFacts {
    fn admin_only(&self, _connection: &str) -> Option<bool> {
        None
    }

    fn connections(&self) -> Vec<(String, bool)> {
        Vec::new()
    }

    fn project_owners(&self, _name: &str) -> Vec<String> {
        Vec::new()
    }
}

/// The home's facts: its MCP connections and its projects.
pub struct HomeFacts {
    mcp: Weak<McpService>,
    db: Arc<Db>,
}

impl HomeFacts {
    pub fn new(mcp: &Arc<McpService>, db: &Arc<Db>) -> HomeFacts {
        HomeFacts { mcp: Arc::downgrade(mcp), db: db.clone() }
    }
}

impl Facts for HomeFacts {
    fn admin_only(&self, connection: &str) -> Option<bool> {
        self.mcp.upgrade()?.admin_only_of(connection)
    }

    fn connections(&self) -> Vec<(String, bool)> {
        self.mcp.upgrade().map(|mcp| mcp.admin_only_all()).unwrap_or_default()
    }

    fn project_owners(&self, name: &str) -> Vec<String> {
        let folder = format!("{}/{name}", crate::talk::chat::PROJECTS);
        match crate::talk::threads::projects_of_folder(&self.db, &folder) {
            Ok(projects) => projects.into_iter().map(|project| project.owner).collect(),
            Err(error) => {
                tracing::warn!(target: "plugins", "the projects of folder {folder} were not read: {error}");
                Vec::new()
            }
        }
    }
}

/// The audience of an app with these rights.
pub fn of(permissions: &[Permission], facts: &dyn Facts) -> Audience {
    let mut audience = Audience::default();
    for permission in permissions {
        let Permission::Bus { pattern, .. } = permission else { continue };
        let text = pattern.as_str();
        let base = text.strip_suffix("/*").unwrap_or(text);
        let parts: Vec<&str> = base.split('/').collect();
        match parts.as_slice() {
            // Every connection: the admins' ones among them narrow it.
            ["*"] | [crate::bus::providers::mcp::KIND] => {
                if facts.connections().iter().any(|(_, admin_only)| *admin_only) {
                    audience.admins = true;
                }
            }
            [crate::bus::providers::mcp::KIND, connection, ..] => {
                // Unknown: the narrowest.
                if facts.admin_only(connection) != Some(false) {
                    audience.admins = true;
                }
            }
            ["files", "project", name, ..] => {
                let owners = facts.project_owners(name);
                if owners.is_empty() {
                    // A folder no project names: whose it is cannot be told.
                    audience.admins = true;
                }
                for owner in owners.into_iter().filter(|owner| owner != crate::talk::threads::HOUSEHOLD) {
                    audience.people.insert(owner);
                }
            }
            ["files", "person", id, ..] => {
                audience.people.insert((*id).to_string());
            }
            _ => {}
        }
    }
    audience
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::core::identity::principal::{api_key_principal, household_principal, user_principal};

    /// The café: «Продажи» for everyone, «Касса» for admins; the home's project «Кофейня», the cook's own «Меню».
    struct Cafe;

    impl Facts for Cafe {
        fn admin_only(&self, connection: &str) -> Option<bool> {
            self.connections().into_iter().find(|(id, _)| id == connection).map(|(_, admin_only)| admin_only)
        }

        fn connections(&self) -> Vec<(String, bool)> {
            vec![("sales".into(), false), ("cash".into(), true)]
        }

        fn project_owners(&self, name: &str) -> Vec<String> {
            let projects = HashMap::from([("Кофейня", "household"), ("Меню", "u-cook"), ("Смены", "u-cashier")]);
            projects.get(name).map(|owner| vec![owner.to_string()]).unwrap_or_default()
        }
    }

    fn audience(rights: &[&str]) -> Audience {
        let permissions: Vec<Permission> = rights.iter().map(|right| Permission::parse(right).unwrap()).collect();
        of(&permissions, &Cafe)
    }

    fn who(audience: &Audience) -> Vec<&'static str> {
        let people = [
            ("Администратор", user_principal("u-admin", "Администратор", Role::Admin, None)),
            ("Бариста", user_principal("u-barista", "Бариста", Role::Member, None)),
            ("Повар", user_principal("u-cook", "Повар", Role::Member, None)),
            ("Кассир", user_principal("u-cashier", "Кассир", Role::Admin, None)),
            ("дом", household_principal(Role::Member, None)),
            ("ключ", api_key_principal("k1", "Скрипт", &["station.view".into()])),
        ];
        people.iter().filter(|(_, principal)| audience.admits(principal)).map(|(name, _)| *name).collect()
    }

    const ALL: [&str; 6] = ["Администратор", "Бариста", "Повар", "Кассир", "дом", "ключ"];

    #[test]
    fn nothing_narrower_is_everyone() {
        for rights in [&[][..], &["call:system/notify", "net:api.example.com"], &["call:mcp/sales"]] {
            let found = audience(rights);
            assert!(found.everyone(), "{rights:?}");
            assert_eq!(who(&found), ALL, "{rights:?}");
        }
        assert_eq!(who(&audience(&["call:mcp/sales/today", "see:files/project/Кофейня/*"])), ALL, "the home's project");
        // Every project's folder names none (the built-in «Папки»).
        assert_eq!(who(&audience(&["edit:files/project/*", "edit:files/home/*"])), ALL);
    }

    #[test]
    fn an_admins_connection_is_for_admins() {
        for rights in [
            &["call:mcp/cash"][..],
            &["call:mcp/cash/balance"],
            &["see:mcp/cash/*"],
            &["call:mcp/*"],
            &["call:*"],
            &["call:mcp/sales", "call:mcp/cash"],
        ] {
            assert_eq!(who(&audience(rights)), ["Администратор", "Кассир"], "{rights:?}");
        }
    }

    #[test]
    fn a_persons_project_or_folder_is_theirs_alone() {
        assert_eq!(who(&audience(&["call:files/project/Меню/*"])), ["Повар"]);
        assert_eq!(who(&audience(&["edit:files/project/Меню"])), ["Повар"]);
        assert_eq!(who(&audience(&["call:files/person/u-barista"])), ["Бариста"]);
    }

    #[test]
    fn when_unsure_the_narrowest_wins() {
        // A connection or a project folder the home does not know.
        assert_eq!(who(&audience(&["call:mcp/gone"])), ["Администратор", "Кассир"]);
        assert_eq!(who(&audience(&["call:files/project/Склад/*"])), ["Администратор", "Кассир"]);
        // Sources narrow together: an admin's own project and the admins' connection — that admin.
        assert_eq!(who(&audience(&["call:files/project/Смены/*", "call:mcp/cash"])), ["Кассир"]);
        // A member's project and the admins' connection; two people's projects — nobody.
        assert!(who(&audience(&["call:files/project/Меню/*", "call:mcp/cash"])).is_empty());
        assert!(who(&audience(&["call:files/project/Меню/*", "call:files/project/Смены/*"])).is_empty());
        // No facts at all: every connection is unknown.
        let permissions = vec![Permission::parse("call:mcp/sales").unwrap()];
        assert!(of(&permissions, &NoFacts).admins);
    }

    #[test]
    fn the_gateway_itself_always_sees() {
        let found = audience(&["call:files/project/Меню/*", "call:files/project/Смены/*"]);
        assert!(found.admits(&crate::core::identity::principal::system()));
    }
}
