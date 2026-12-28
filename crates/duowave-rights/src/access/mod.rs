//! Access: people, sign-in, tokens, API keys, the household's voice, the audit log (src/core/identity holds the rules
//! they follow). Every module checks rights through the same services; the gate in front of every HTTP route is the
//! `Caller` (platform/http/caller.rs), which asks `authenticate` who signed a request.

pub mod api_keys_service;
pub mod audit_service;
pub mod auth_service;
pub mod cli;
pub mod controller;
pub mod factors;
pub mod household_service;
pub mod passwords;
pub mod throttle;
pub mod tokens;
pub mod totp;
pub mod users_repository;
pub mod users_service;
mod yes_from;

use std::sync::Arc;

pub use api_keys_service::ApiKeysService;
pub use audit_service::AuditService;
pub use auth_service::AuthService;
pub use controller::{renew_token, routes, TOKEN_HEADER};
pub use factors::FactorsService;
pub use household_service::{HouseholdService, SpeakerHint};
pub use users_service::{actor_of, UsersService};

use crate::core::events::EventBus;
use crate::core::identity::Principal;
use crate::secrets::SecretsService;
use crate::settings::definitions::{HOME_IDENTITY, OUTSIDE_PANEL};
use crate::settings::SettingsService;
use crate::storage::Db;
use users_repository::UsersRepository;

pub struct AccessService {
    pub users: Arc<UsersService>,
    pub keys: Arc<ApiKeysService>,
    pub auth: Arc<AuthService>,
    pub household: Arc<HouseholdService>,
    pub audit: Arc<AuditService>,
    /// The codes of the sign-in from outside and the devices remembered (docs/plans/self-host-stage3.md, 2.5).
    pub factors: Arc<FactorsService>,
    events: EventBus,
    settings: Arc<SettingsService>,
}

/// Whether somebody of this gateway signs in with a password (docs/plans/onboarding-computer.md, part K), read
/// straight from its database file before the gateway is built: until somebody does, or this computer joined a home
/// (`joined_home_in`), the desktop app's gateway listens on this computer alone. No file or no table yet — nobody.
pub fn password_account_in(state_dir: Option<&std::path::Path>) -> bool {
    counted_in(state_dir, "SELECT count(*) FROM users WHERE status = 'active' AND password_hash IS NOT NULL")
}

/// Whether this computer helps a hub: a speaker's (`station_placements`) or a computer's over the link
/// (`helper_clients`). That hub comes to this computer, password or not, so the desktop app's gateway listens on the
/// home network. Read like `password_account_in`.
pub fn joined_home_in(state_dir: Option<&std::path::Path>) -> bool {
    counted_in(
        state_dir,
        "SELECT count(*) FROM settings WHERE key IN ('station_placements', 'helper_clients')
         AND json_valid(value) AND json_type(value) = 'object' AND value != '{}'",
    )
}

fn counted_in(state_dir: Option<&std::path::Path>, count: &str) -> bool {
    let Some(dir) = state_dir else { return false };
    let path = dir.join(crate::storage::db::DB_FILE);
    if !path.is_file() {
        return false;
    }
    let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let Ok(connection) = rusqlite::Connection::open_with_flags(&path, flags) else { return false };
    connection.query_row(count, [], |row| row.get::<_, i64>(0)).is_ok_and(|count| count > 0)
}

impl AccessService {
    /// The services, with the signing secret made at the first start (sealed among the secrets) and, while nobody
    /// exists, the first-run code in the log.
    pub fn new(
        db: Arc<Db>,
        events: EventBus,
        settings: Arc<SettingsService>,
        secrets: &Arc<SecretsService>,
    ) -> anyhow::Result<AccessService> {
        let repository = Arc::new(UsersRepository::new(db.clone()));
        let keys = Arc::new(ApiKeysService::new(db.clone(), events.clone()));
        let factors = Arc::new(FactorsService::new(db.clone(), secrets.clone()));
        let auth =
            Arc::new(AuthService::new(repository.clone(), keys.clone(), events.clone(), secrets, factors.clone())?);
        Ok(AccessService {
            users: Arc::new(UsersService::new(repository, events.clone())),
            keys,
            auth,
            household: Arc::new(HouseholdService::new(settings.clone())),
            audit: Arc::new(AuditService::new(db)),
            factors,
            events,
            settings,
        })
    }

    /// «Внешний пульт» is on (docs/plans/self-host-stage3.md, 2.5).
    pub fn outside_on(&self) -> bool {
        self.settings.get(&OUTSIDE_PANEL, None).unwrap_or(false)
    }

    /// «Внешний пульт» on or off. The route has checked who and from where.
    pub fn set_outside(&self, on: bool, actor: Option<crate::core::events::Actor>) -> Result<(), crate::ApiError> {
        self.settings.set(&OUTSIDE_PANEL, &on, actor)
    }

    /// What the codes' entry in an authenticator app is called: the home's name, or DuoWave.
    pub fn home_name(&self) -> String {
        self.settings
            .get(&HOME_IDENTITY, None)
            .and_then(|home| home.name)
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "DuoWave".into())
    }

    /// The desktop app's own window, by the key it was given (DUOWAVE_WINDOW_KEY; docs/plans/onboarding-computer.md,
    /// part K): it signs in as this computer's owner without a password.
    pub fn set_window_key(&self, key: String) {
        self.auth.set_window(key, self.settings.clone());
    }

    /// The audit log and the household's voice start following the bus (inside a tokio runtime).
    pub fn start(&self) {
        self.audit.start(&self.events);
        self.household.start(&self.events);
    }

    /// The principal of an `Authorization: Bearer …` header: a panel token or an API key. A sign-in that could not be
    /// checked (the database failed) reads as nobody here; `try_authenticate` tells it apart.
    pub fn authenticate(&self, authorization: Option<&str>) -> Option<Principal> {
        self.auth.authenticate(authorization)
    }

    /// The same, with a failed check as the server's error rather than «not signed in».
    pub fn try_authenticate(&self, authorization: Option<&str>) -> Result<Option<Principal>, crate::ApiError> {
        self.auth.try_authenticate(authorization)
    }

    /// Who signed a request from outside the home: a token given after the codes, a key only when `keys`.
    pub fn try_authenticate_outside(
        &self,
        authorization: Option<&str>,
        keys: bool,
    ) -> Result<Option<Principal>, crate::ApiError> {
        self.auth.try_authenticate_outside(authorization, keys)
    }
}

/// A text's length as JavaScript counts it (UTF-16 units): the panel's limits are the Node gateway's.
pub fn js_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The start of a text up to `max` UTF-16 units, never splitting a character.
pub(crate) fn js_prefix(text: &str, max: usize) -> &str {
    let mut units = 0;
    for (index, character) in text.char_indices() {
        units += character.len_utf16();
        if units > max {
            return &text[..index];
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_cuts_text_as_javascript_did() {
        assert_eq!(js_len("Аня"), 3);
        assert_eq!(js_len("🙂"), 2);
        assert_eq!(js_prefix("Анна-Мария", 4), "Анна");
        assert_eq!(js_prefix("a🙂b", 2), "a", "a character is never split");
        assert_eq!(js_prefix("abc", 40), "abc");
    }
}
