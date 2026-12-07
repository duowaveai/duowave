//! What the Workshop's builder is told of a person's home (docs/plans/widgets-apps.md, §2): the theme the panel keeps
//! for them in short (`theme-look`, state.rs) and what stands on their desk (desk.rs). Rows of the `state` table, read
//! when a builder starts: nothing slow, no app is called.

use std::sync::Arc;

use serde_json::Value;

use crate::access::users_repository::UsersRepository;
use crate::plugins::workshop::HomeLook;
use crate::storage::Db;

/// The household's rows: a home without people, and whatever a station asked for.
const HOUSEHOLD: &str = "household";
/// The key the panel keeps the theme in short under (panel/src/shell/theme.ts).
const THEME_LOOK: &str = "theme-look";
/// The desks a widget may go to, the hub's first.
const ROLES: [&str; 2] = ["gateway", "helper"];

pub struct PanelLook {
    db: Arc<Db>,
}

impl PanelLook {
    pub fn new(db: Arc<Db>) -> PanelLook {
        PanelLook { db }
    }

    /// The rows of whoever a draft names: a person by id or by name; anyone else (a station's device tag, nobody) is
    /// the household.
    fn row_of(&self, who: Option<&str>) -> String {
        let Some(who) = who.map(str::trim).filter(|who| !who.is_empty()) else { return HOUSEHOLD.into() };
        let users = UsersRepository::new(self.db.clone());
        let found = users.by_id(who).ok().flatten().or_else(|| users.by_name(who).ok().flatten());
        found.map(|user| user.id).unwrap_or_else(|| HOUSEHOLD.into())
    }
}

impl HomeLook for PanelLook {
    fn theme(&self, who: Option<&str>) -> Option<Value> {
        let (mut state, _) = super::state::kept(&self.db, &self.row_of(who)).ok()?;
        state.remove(THEME_LOOK).filter(Value::is_object)
    }

    fn desk(&self, who: Option<&str>) -> Vec<String> {
        let row = self.row_of(who);
        ROLES
            .iter()
            .find_map(|role| super::desk::layout_of(&self.db, &format!("{role}:{row}")))
            .map(|layout| super::desk::keys_on(&layout))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::params;
    use serde_json::json;

    use super::*;
    use crate::access::users_repository::{clean_profile, clean_restrictions, UserRecord, UserStatus};
    use crate::core::identity::Role;

    fn person(id: &str, name: &str) -> UserRecord {
        UserRecord {
            id: id.into(),
            name: name.into(),
            password_hash: None,
            role: Role::Member,
            status: UserStatus::Active,
            token_version: 0,
            restrictions: clean_restrictions(None),
            profile: clean_profile(None),
            last_login_at: None,
            created_at: "2026-12-07T10:00:00Z".into(),
            updated_at: "2026-12-07T10:00:00Z".into(),
        }
    }

    fn keep(db: &Db, kind: &str, row: &str, items: &str) {
        db.with(|c| {
            c.execute(
                "INSERT INTO state (kind, device, items, updated_at) VALUES (?1, ?2, ?3, '2026-12-07T10:00:00Z')",
                params![kind, row, items],
            )
        })
        .unwrap();
    }

    /// A person's theme and desk by their id or name; a station's tag or nobody reads the household's; a person with
    /// nothing kept has none.
    #[test]
    fn reads_the_theme_and_the_desk_of_whoever_asked() {
        let db = Arc::new(Db::memory());
        let users = UsersRepository::new(db.clone());
        users.insert(&person("u-barista", "Бариста")).unwrap();
        users.insert(&person("u-cook", "Повар")).unwrap();
        let look = json!({ "id": "glass", "style": "glass", "light": { "bg": "#ffffff", "text": "#000000", "accent": "#3366ff" } });
        keep(&db, "panel", "u-barista", &json!({ "theme": "glass", "theme-look": look }).to_string());
        keep(&db, "panel", HOUSEHOLD, &json!({ "theme-look": { "id": "minimal" } }).to_string());
        let desk = json!({
            "v": 1,
            "hidden": ["package.p-000000000003.card.main"],
            "added": ["package.p-000000000001.card.today", "package.p-000000000003.card.main"],
            "places": { "core.clock": { "x": 0, "y": 0 }, "package.p-000000000002.board": { "x": 1, "y": 0 } },
            "order": ["package.p-000000000002.board"]
        });
        keep(&db, "desk", "gateway:u-barista", &json!([desk]).to_string());
        keep(&db, "desk", "helper:household", &json!([{ "v": 1, "added": ["core.weather"] }]).to_string());

        let panel = PanelLook::new(db.clone());
        assert_eq!(panel.theme(Some("u-barista")), Some(look.clone()));
        assert_eq!(panel.theme(Some("бариста")), Some(look), "by name, case aside");
        assert_eq!(panel.theme(Some("kitchen")).unwrap()["id"], "minimal", "a station's tag: the household's");
        assert_eq!(panel.theme(None).unwrap()["id"], "minimal");
        assert_eq!(panel.theme(Some("Повар")), None, "nothing kept for them");
        assert_eq!(
            panel.desk(Some("Бариста")),
            ["package.p-000000000002.board", "package.p-000000000001.card.today", "core.clock"],
            "the ordered first, the hidden left out"
        );
        assert_eq!(panel.desk(Some("kitchen")), ["core.weather"], "the helper's desk when there is no hub's");
        assert!(panel.desk(Some("Повар")).is_empty());
    }
}
