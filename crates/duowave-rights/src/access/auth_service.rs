//! Signing in and telling who signed a request. People sign in with a password and get a token for a month; a key
//! (ApiKeysService) is a token of its own. The first password ever set makes the admin; who else exists and what they
//! may do is the UsersService's.
//!
//! From outside the home (docs/plans/self-host-stage3.md, 2.5–2.6) a right password gives a ticket, and the code then
//! gives a token of the outside scope — or the password alone on a device remembered with a mark. Such a token lives a
//! month from its last use (`renewed`), three at most from the sign-in; only it counts from outside.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use serde::Serialize;
use serde_json::Value;
use subtle::ConstantTimeEq;

use super::api_keys_service::ApiKeysService;
use super::factors::{FactorsService, Proof};
use super::js_prefix;
use super::passwords::{hash_password, verify_password};
use super::throttle::LoginThrottle;
use super::tokens::{issue_token, read_token, Scope, TokenClaims};
use super::users_repository::{person_view, PersonView, Profile, UserChanges, UserRecord, UserStatus, UsersRepository};
use super::users_service::MAX_NAME;
use crate::core::events::{EventBus, GatewayEvent};
use crate::core::identity::principal::{user_principal, Principal, Restrictions};
use crate::core::identity::roles::Role;
use crate::core::notices::AdminNotices;
use crate::course::{kinds, Event, How, NONE};
use crate::platform::http::ApiError;
use crate::secrets::SecretsService;
use crate::settings::definitions::PANEL_WINDOW_OWNER;
use crate::settings::SettingsService;
use crate::utils::ids::{random_hex, uuid};
use crate::utils::time::{now_iso, now_ms};

/// Where the panel's signing secret is sealed (src/secrets): the database and its copies hold only ciphertext.
pub const PANEL_SECRET: &str = "panel:secret";

/// A session's lifetime: a home tool, remembered for a month per device. From outside: a month from the last use.
const TOKEN_DAYS: u64 = 30;
const DAY_MS: u64 = 86_400_000;
/// A session from outside ends this long after its sign-in, used or not: then the password again, and the code.
const OUTSIDE_LONGEST_MS: u64 = 90 * DAY_MS;
/// A ticket of the sign-in from outside: it waits this long for its code, and takes this many.
const TICKET_MS: u64 = 5 * 60_000;
const TICKET_CODES: u8 = 5;
/// Wrong codes of one person within an hour that lock their sign-in from outside for an hour.
const CODES_LIMIT: u32 = 10;
const CODES_LOCK_MS: u64 = 60 * 60_000;

/// A sign-in from outside the home: the way it came (`relay`, or `remote` behind PANEL_REMOTE), the device's mark
/// when it has one, and the device as the panel names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outside {
    pub way: &'static str,
    pub mark: Option<String>,
    pub device: String,
}

/// A password right from outside, waiting for its code.
#[derive(Debug, Clone)]
struct Ticket {
    user_id: String,
    source: String,
    way: &'static str,
    until: u64,
    codes_left: u8,
}

/// The code step of a sign-in from outside.
#[derive(Debug, Clone, PartialEq)]
pub enum CodeResult {
    /// Signed in; the device's new mark when it asked to be remembered.
    Ok {
        signed_in: Box<SignedIn>,
        mark: Option<String>,
    },
    Wrong,
    /// No such ticket: it ran out of time or codes, or is another source's.
    Expired,
    /// Too many wrong codes of the person: their sign-in from outside waits.
    Locked {
        wait_ms: u64,
    },
}

/// A person signed in: the token and who they are.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SignedIn {
    pub token: String,
    pub user: PersonView,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LoginResult {
    Ok(Box<SignedIn>),
    /// From outside, the password right: the code comes next, with this ticket.
    Code {
        ticket: String,
    },
    /// From outside, the password right, and the person has no codes: they turn them on at home first.
    NoCodes,
    Wrong,
    Throttled {
        wait_ms: u64,
    },
}

/// The desktop app's own window signed in (docs/plans/onboarding-computer.md, part K): the session, and whether its
/// owner was made just now — a new computer, its first steps next.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WindowSignedIn {
    #[serde(flatten)]
    pub signed_in: SignedIn,
    pub fresh: bool,
}

/// The app window's key and where its owner is kept.
struct Window {
    key: String,
    settings: Arc<SettingsService>,
}

/// Why the first run from another device is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupRefused {
    WrongCode,
    Throttled { wait_ms: u64 },
}

pub struct AuthService {
    users: Arc<UsersRepository>,
    keys: Arc<ApiKeysService>,
    events: EventBus,
    throttle: LoginThrottle,
    secret: String,
    /// Checked when the name is unknown, so a wrong name takes as long as a wrong password. Its digest is random:
    /// nothing ever matches it, only the time to find that out counts.
    dummy_hash: String,
    /// The first run from another device (a phone on the Wi-Fi) needs this code from the gateway's log: whoever is on
    /// the home network first must not become the admin. From this computer no code is asked.
    setup_code: Mutex<String>,
    /// The desktop app's window key (DUOWAVE_WINDOW_KEY): only with it does a session come without a password.
    window: OnceLock<Window>,
    /// The codes of the sign-in from outside, and the devices remembered.
    factors: Arc<FactorsService>,
    /// Sign-ins from outside waiting for their code, by ticket.
    tickets: Mutex<HashMap<String, Ticket>>,
    /// Wrong codes per person.
    codes: LoginThrottle,
    /// The admins' notices, once the gateway set them.
    notices: OnceLock<Arc<dyn AdminNotices>>,
}

impl AuthService {
    pub fn new(
        users: Arc<UsersRepository>,
        keys: Arc<ApiKeysService>,
        events: EventBus,
        secrets: &SecretsService,
        factors: Arc<FactorsService>,
    ) -> Result<AuthService, ApiError> {
        let secret = signing_secret(secrets)?;
        let configured = users.count()? > 0;
        let setup_code = if configured {
            String::new()
        } else {
            let code = format!("{}-{}", rand::random_range(1000..10000), rand::random_range(1000..10000));
            tracing::warn!("первая настройка пульта: с этого компьютера — без кода, с другого устройства — код {code}");
            code
        };
        Ok(AuthService {
            users,
            keys,
            events,
            throttle: LoginThrottle::default(),
            secret,
            dummy_hash: format!("scrypt:{}:{}", random_hex(16), random_hex(32)),
            setup_code: Mutex::new(setup_code),
            window: OnceLock::new(),
            factors,
            tickets: Mutex::new(HashMap::new()),
            codes: LoginThrottle::new(CODES_LIMIT, CODES_LOCK_MS, CODES_LOCK_MS),
            notices: OnceLock::new(),
        })
    }

    /// The admins' notices go through the gateway's outbox from now on.
    pub fn set_notices(&self, notices: Arc<dyn AdminNotices>) {
        let _ = self.notices.set(notices);
    }

    fn tell_admins(&self, key: &str, idem: &str, text: &str) {
        if let Some(notices) = self.notices.get() {
            notices.tell_admins(key, idem, text);
        }
    }

    /// The desktop app gave its window this key (docs/plans/onboarding-computer.md, part K).
    pub fn set_window(&self, key: String, settings: Arc<SettingsService>) {
        let _ = self.window.set(Window { key, settings });
    }

    /// The owner of this computer whose app window signs in without a password: their id, while there is a window.
    fn window_owner(&self) -> Option<String> {
        self.window.get().and_then(|window| window.settings.get(&PANEL_WINDOW_OWNER, None))
    }

    /// This person signs in by the app window: the computer's owner, an active admin, while the window has its key.
    fn owner_signs_in(&self, user: &UserRecord) -> bool {
        user.status == UserStatus::Active
            && user.role == Role::Admin
            && self.window_owner().is_some_and(|owner| owner == user.id)
    }

    /// Nobody can sign in with a password yet: only the app window gets in (a browser is told to open the app).
    pub fn window_only(&self) -> Result<bool, ApiError> {
        Ok(self.window.get().is_some() && self.window_owner().is_some() && self.accounts()? == 0)
    }

    /// A session for the app window (docs/plans/onboarding-computer.md, part K). The route has checked the caller is
    /// this computer itself, with no forwarding and no foreign origin; here the key, compared in constant time. The
    /// owner is the person kept as such; a new computer's owner is made now — an admin without a password, who sets
    /// one when the phone or another device comes; a computer that has its admin already gives the window to them.
    /// None — no window here, or a wrong key.
    pub async fn window_session(&self, given: &str, source: &str) -> Result<Option<WindowSignedIn>, ApiError> {
        let Some(window) = self.window.get() else { return Ok(None) };
        if given.len() != window.key.len() || !bool::from(given.as_bytes().ct_eq(window.key.as_bytes())) {
            return Ok(None);
        }
        let mut fresh = false;
        let kept = self.window_owner().map(|id| self.users.by_id(&id)).transpose()?.flatten();
        let owner = match kept.filter(|user| user.status == UserStatus::Active && user.role == Role::Admin) {
            Some(owner) => owner,
            None => {
                let first_admin = self
                    .users
                    .list()?
                    .into_iter()
                    .filter(|user| user.status == UserStatus::Active && user.role == Role::Admin)
                    .min_by(|a, b| a.created_at.cmp(&b.created_at));
                let owner = match first_admin {
                    Some(admin) => admin,
                    None => {
                        let now = now_iso();
                        let owner = UserRecord {
                            id: uuid(),
                            name: "admin".into(),
                            password_hash: None,
                            role: Role::Admin,
                            status: UserStatus::Active,
                            token_version: 0,
                            restrictions: Restrictions::default(),
                            profile: Profile::default(),
                            last_login_at: Some(now.clone()),
                            created_at: now.clone(),
                            updated_at: now,
                        };
                        if !self.users.insert_if_empty(&owner)? {
                            // Somebody came first (a setup at the same moment): the window takes the admin, if any.
                            let first = self
                                .users
                                .list()?
                                .into_iter()
                                .filter(|user| user.status == UserStatus::Active && user.role == Role::Admin)
                                .min_by(|a, b| a.created_at.cmp(&b.created_at));
                            let Some(admin) = first else { return Ok(None) };
                            window.settings.set(&PANEL_WINDOW_OWNER, &admin.id, None)?;
                            return Ok(Some(WindowSignedIn {
                                signed_in: SignedIn { token: self.issue(&admin), user: person_view(&admin) },
                                fresh: false,
                            }));
                        }
                        self.setup_code.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clear();
                        self.events.emit(GatewayEvent::UserCreated {
                            user_id: owner.id.clone(),
                            name: owner.name.clone(),
                            role: owner.role.as_str().into(),
                            actor: None,
                        });
                        fresh = true;
                        owner
                    }
                };
                window.settings.set(&PANEL_WINDOW_OWNER, &owner.id, None)?;
                owner
            }
        };
        self.events.emit(GatewayEvent::AuthLogin {
            user_id: owner.id.clone(),
            name: owner.name.clone(),
            source: source.to_string(),
        });
        Ok(Some(WindowSignedIn { signed_in: SignedIn { token: self.issue(&owner), user: person_view(&owner) }, fresh }))
    }

    /// Whether the first-run code is right (from this computer none is needed). Written with or without its dash and
    /// spaces: `79188906` is `7918-8906` (Windows test 21.11 — the code typed without the dash was refused). Only the
    /// letters and digits are compared, still in constant time.
    pub fn setup_code_matches(&self, code: Option<&Value>) -> bool {
        let expected = code_chars(&self.setup_code.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
        let Some(given) = code.and_then(Value::as_str).map(code_chars) else { return false };
        !expected.is_empty() && given.len() == expected.len() && bool::from(given.as_bytes().ct_eq(expected.as_bytes()))
    }

    /// The first-run code from another device, counted per source as a password is: it has eight digits, and whoever
    /// is on the Wi-Fi must not try them all. A right code clears the source's count.
    pub fn check_setup_code(&self, code: Option<&Value>, source: &str) -> Result<(), SetupRefused> {
        self.check_setup_code_at(code, source, now_ms())
    }

    fn check_setup_code_at(&self, code: Option<&Value>, source: &str, now: u64) -> Result<(), SetupRefused> {
        let wait_ms = self.throttle.attempt(source, now);
        if wait_ms > 0 {
            return Err(SetupRefused::Throttled { wait_ms });
        }
        if !self.setup_code_matches(code) {
            return Err(SetupRefused::WrongCode);
        }
        self.throttle.succeed(source);
        Ok(())
    }

    /// Whether the first-run wizard is done: somebody exists.
    pub fn configured(&self) -> Result<bool, ApiError> {
        Ok(self.users.count()? > 0)
    }

    /// People who sign in: the login screen asks for a name only from the second one on.
    pub fn accounts(&self) -> Result<usize, ApiError> {
        Ok(self.users.list()?.iter().filter(|user| user.signs_in()).count())
    }

    /// The wizard's step: the first password makes the admin. None when somebody exists already.
    pub async fn setup(&self, password: &str, name: &str, source: &str) -> Result<Option<SignedIn>, ApiError> {
        let now = now_iso();
        let name = name.trim();
        let admin = UserRecord {
            id: uuid(),
            name: if name.is_empty() { "admin".into() } else { name.to_string() },
            password_hash: Some(hash_password(password).await?),
            role: Role::Admin,
            status: UserStatus::Active,
            token_version: 0,
            restrictions: Restrictions::default(),
            profile: Profile::default(),
            last_login_at: Some(now.clone()),
            created_at: now.clone(),
            updated_at: now,
        };
        if !self.users.insert_if_empty(&admin)? {
            return Ok(None);
        }
        self.setup_code.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clear();
        self.events.emit(GatewayEvent::UserCreated {
            user_id: admin.id.clone(),
            name: admin.name.clone(),
            role: admin.role.as_str().into(),
            actor: None,
        });
        self.events.emit(GatewayEvent::AuthLogin {
            user_id: admin.id.clone(),
            name: admin.name.clone(),
            source: source.to_string(),
        });
        Ok(Some(SignedIn { token: self.issue(&admin), user: person_view(&admin) }))
    }

    /// The name may be left out while exactly one person signs in. The check runs in a task of its own: a client that
    /// goes away mid-hash does not stop it, so its try stays counted and its failure is heard.
    pub async fn login(
        self: &Arc<Self>,
        name: Option<&str>,
        password: &str,
        source: &str,
    ) -> Result<LoginResult, ApiError> {
        self.login_from(name, password, source, None).await
    }

    /// The same from outside the home: a right password gives a ticket for the code, or a token on a device
    /// remembered (2.5).
    pub async fn login_from(
        self: &Arc<Self>,
        name: Option<&str>,
        password: &str,
        source: &str,
        outside: Option<Outside>,
    ) -> Result<LoginResult, ApiError> {
        let auth = self.clone();
        let (name, password, source) = (name.map(str::to_string), password.to_string(), source.to_string());
        tokio::spawn(
            async move { auth.login_full(name.as_deref(), &password, &source, outside.as_ref(), now_ms()).await },
        )
        .await
        .map_err(ApiError::internal)?
    }

    #[cfg(test)]
    async fn login_at(
        &self,
        name: Option<&str>,
        password: &str,
        source: &str,
        now: u64,
    ) -> Result<LoginResult, ApiError> {
        self.login_full(name, password, source, None, now).await
    }

    async fn login_full(
        &self,
        name: Option<&str>,
        password: &str,
        source: &str,
        outside: Option<&Outside>,
        now: u64,
    ) -> Result<LoginResult, ApiError> {
        // The try counts from here, before the hash: tries in parallel cannot pass the limit together.
        let wait_ms = self.throttle.attempt(source, now);
        if wait_ms > 0 {
            return Ok(LoginResult::Throttled { wait_ms });
        }
        let named = name.map(str::trim).filter(|name| !name.is_empty());
        let who = match named {
            Some(name) => self.users.by_name(name)?,
            None => {
                let mut people: Vec<UserRecord> = self.users.list()?.into_iter().filter(UserRecord::signs_in).collect();
                if people.len() == 1 {
                    people.pop()
                } else {
                    None
                }
            }
        };
        // Whoever cannot sign in costs the same hash as a wrong password.
        let ok = match who.as_ref().filter(|user| user.signs_in()) {
            Some(user) => verify_password(password, user.password_hash.as_deref()).await,
            None => {
                let _ = verify_password(password, Some(&self.dummy_hash)).await;
                false
            }
        };
        let Some(who) = who.filter(|_| ok) else {
            // Counted already; the name goes to the audit log no longer than a person's name can be.
            let name = named.map(|name| js_prefix(name, MAX_NAME).to_string());
            self.events.emit(GatewayEvent::AuthFailed { name, source: source.to_string() });
            if let Some(outside) = outside {
                self.outside_event(None, outside.way, "wrong_password", false, source);
            }
            return Ok(LoginResult::Wrong);
        };
        self.throttle.succeed(source);
        match outside {
            Some(outside) => self.outside_step(who, outside, source, now),
            None => Ok(LoginResult::Ok(Box::new(self.signed_in(who, source, Scope::Home, now)?))),
        }
    }

    /// The sign-in done: the person's last sign-in noted, heard, and their token.
    fn signed_in(&self, who: UserRecord, source: &str, scope: Scope, now: u64) -> Result<SignedIn, ApiError> {
        let at = now_iso();
        self.users.update(&who.id, &UserChanges { last_login_at: Some(at.clone()), ..UserChanges::default() })?;
        self.events.emit(GatewayEvent::AuthLogin {
            user_id: who.id.clone(),
            name: who.name.clone(),
            source: source.to_string(),
        });
        let user = UserRecord { last_login_at: Some(at), ..who };
        Ok(SignedIn { token: self.issue_at(&user, scope, now), user: person_view(&user) })
    }

    /// After a right password from outside: no codes — refused; a remembered device — in; else a ticket for the code.
    fn outside_step(
        &self,
        who: UserRecord,
        outside: &Outside,
        source: &str,
        now: u64,
    ) -> Result<LoginResult, ApiError> {
        if !self.factors.has(&who.id)? {
            self.outside_event(Some(&who.id), outside.way, "no_factor", false, source);
            return Ok(LoginResult::NoCodes);
        }
        if let Some(mark) = outside.mark.as_deref() {
            if self.factors.known_device(&who.id, who.token_version, mark, now)? {
                self.outside_event(Some(&who.id), outside.way, "remembered", false, source);
                return Ok(LoginResult::Ok(Box::new(self.signed_in(who, source, Scope::Outside, now)?)));
            }
        }
        let ticket = random_hex(16);
        let mut tickets = self.tickets();
        tickets.retain(|_, waiting| waiting.until > now);
        tickets.insert(
            ticket.clone(),
            Ticket {
                user_id: who.id,
                source: source.to_string(),
                way: outside.way,
                until: now + TICKET_MS,
                codes_left: TICKET_CODES,
            },
        );
        Ok(LoginResult::Code { ticket })
    }

    fn tickets(&self) -> std::sync::MutexGuard<'_, HashMap<String, Ticket>> {
        self.tickets.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The code of a sign-in from outside (or a recovery code), for its ticket from the same source. Right: the token of
    /// the outside scope, the device's mark when `remember`, and the admins told of a new device. Wrong: counted for the
    /// person — the tenth within an hour locks their sign-in from outside for an hour, and the admins hear it.
    #[allow(clippy::too_many_arguments)]
    pub fn login_code(
        &self,
        ticket: &str,
        code: Option<&str>,
        recovery: Option<&str>,
        remember: bool,
        device: &str,
        source: &str,
        now: u64,
    ) -> Result<CodeResult, ApiError> {
        let waiting = {
            let mut tickets = self.tickets();
            match tickets.get(ticket).cloned() {
                Some(waiting) if waiting.until > now && waiting.source == source => waiting,
                Some(_) => {
                    tickets.remove(ticket);
                    return Ok(CodeResult::Expired);
                }
                None => return Ok(CodeResult::Expired),
            }
        };
        let user_id = waiting.user_id.clone();
        let wait_ms = self.codes.attempt(&user_id, now);
        if wait_ms > 0 {
            self.tickets().remove(ticket);
            return Ok(CodeResult::Locked { wait_ms });
        }
        let Some(proof) = self.factors.check(&user_id, code, recovery, now)? else {
            {
                let mut tickets = self.tickets();
                if let Some(left) = tickets.get_mut(ticket) {
                    left.codes_left = left.codes_left.saturating_sub(1);
                    if left.codes_left == 0 {
                        tickets.remove(ticket);
                    }
                }
            }
            let wait_ms = self.codes.wait_ms(&user_id, now);
            if wait_ms == 0 {
                self.outside_event(Some(&user_id), waiting.way, "wrong_code", false, source);
                return Ok(CodeResult::Wrong);
            }
            self.tickets().remove(ticket);
            self.outside_event(Some(&user_id), waiting.way, "locked", false, source);
            let name = self.users.by_id(&user_id)?.map(|user| user.name).unwrap_or_default();
            self.tell_admins(
                "outside",
                &format!("locked:{user_id}:{}", now / CODES_LOCK_MS),
                &crate::tr!(
                    "Вход снаружи для «{name}» закрыт на час: десять неверных кодов подряд. Если это не {name}, смените пароль этого человека.",
                    name = name
                ),
            );
            return Ok(CodeResult::Locked { wait_ms });
        };
        self.codes.succeed(&user_id);
        self.tickets().remove(ticket);
        let Some(who) = self.users.by_id(&user_id)?.filter(UserRecord::signs_in) else {
            return Ok(CodeResult::Expired);
        };
        let version = who.token_version;
        let name = who.name.clone();
        let signed_in = self.signed_in(who, source, Scope::Outside, now)?;
        let device: String = device.chars().filter(|c| !c.is_control()).take(80).collect();
        let device = if device.trim().is_empty() {
            crate::tr!("неизвестный браузер")
        } else {
            device.trim().to_string()
        };
        let mark = if remember { Some(self.factors.remember(&user_id, version, &device, now)?) } else { None };
        let outcome = if proof == Proof::Recovery { "recovery" } else { "ok" };
        self.outside_event(Some(&user_id), waiting.way, outcome, true, source);
        self.tell_admins(
            "outside",
            &format!("device:{user_id}:{now}"),
            &crate::tr!("Вход снаружи: {name}, новое устройство, {device}.", name = name, device = device),
        );
        Ok(CodeResult::Ok { signed_in: Box::new(signed_in), mark })
    }

    /// An `access.outside` event (docs/architecture/course.md).
    fn outside_event(&self, user: Option<&str>, way: &str, outcome: &str, new_device: bool, source: &str) {
        let who = user.map(|id| format!("person-{id}")).unwrap_or_else(|| "household".into());
        let event = Event::new(NONE, kinds::ACCESS_OUTSIDE, who, How::Seen).data(serde_json::json!({
            "way": way,
            "outcome": outcome,
            "new_device": new_device,
            "source": source,
        }));
        self.factors.course().write(event);
    }

    /// Who signed a request: a person's token or a key; None for anything else. A database that fails is an error,
    /// not «nobody»: the panel must not take it for a session that ended.
    pub fn try_authenticate(&self, authorization: Option<&str>) -> Result<Option<Principal>, ApiError> {
        let Some(token) = bearer(authorization) else { return Ok(None) };
        if ApiKeysService::looks_like_key(token) {
            return self.keys.try_verify(token);
        }
        let Some(claims) = read_token(token, &self.secret, now_ms()) else { return Ok(None) };
        self.principal_of(&claims)
    }

    /// Who signed a request from outside the home (2.6, question 6): a person's token of the outside scope, within
    /// three months of its sign-in; a key only when `keys` (never through the relay).
    pub fn try_authenticate_outside(
        &self,
        authorization: Option<&str>,
        keys: bool,
    ) -> Result<Option<Principal>, ApiError> {
        self.authenticate_outside_at(authorization, keys, now_ms())
    }

    fn authenticate_outside_at(
        &self,
        authorization: Option<&str>,
        keys: bool,
        now: u64,
    ) -> Result<Option<Principal>, ApiError> {
        let Some(token) = bearer(authorization) else { return Ok(None) };
        if ApiKeysService::looks_like_key(token) {
            return if keys { self.keys.try_verify(token) } else { Ok(None) };
        }
        let Some(claims) = read_token(token, &self.secret, now) else { return Ok(None) };
        if claims.scope != Scope::Outside || claims.since + OUTSIDE_LONGEST_MS < now {
            return Ok(None);
        }
        self.principal_of(&claims)
    }

    /// The person a token names, while they sign in and its version is theirs.
    fn principal_of(&self, claims: &TokenClaims) -> Result<Option<Principal>, ApiError> {
        let Some(user) = self.users.by_id(&claims.user_id)? else { return Ok(None) };
        if !(user.signs_in() || self.owner_signs_in(&user)) || user.token_version != claims.version {
            return Ok(None);
        }
        Ok(Some(user_principal(&user.id, &user.name, user.role, Some(&user.restrictions))))
    }

    /// A fresh token in place of an outside one given more than a day ago (2.6): a month from now, never past three
    /// months from its sign-in. None for any other token, or one that is no longer good.
    pub fn renewed(&self, authorization: Option<&str>) -> Option<String> {
        self.renewed_at(authorization, now_ms())
    }

    fn renewed_at(&self, authorization: Option<&str>, now: u64) -> Option<String> {
        let token = bearer(authorization)?;
        if ApiKeysService::looks_like_key(token) {
            return None;
        }
        let claims = read_token(token, &self.secret, now)?;
        let longest = claims.since + OUTSIDE_LONGEST_MS;
        let given = claims.expires_at.saturating_sub(TOKEN_DAYS * DAY_MS);
        if claims.scope != Scope::Outside || now.saturating_sub(given) < DAY_MS || longest <= now {
            return None;
        }
        let expires_at = (now + TOKEN_DAYS * DAY_MS).min(longest);
        if expires_at <= claims.expires_at {
            return None;
        }
        self.principal_of(&claims).ok().flatten()?;
        Some(issue_token(&TokenClaims { expires_at, ..claims }, &self.secret))
    }

    /// A person by id, for the routes of their codes.
    pub fn person(&self, id: &str) -> Result<Option<UserRecord>, ApiError> {
        Ok(self.users.by_id(id)?)
    }

    /// The same, a failed check read as nobody (it is logged): for whoever only asks whether anyone signed.
    pub fn authenticate(&self, authorization: Option<&str>) -> Option<Principal> {
        self.try_authenticate(authorization).unwrap_or(None)
    }

    /// A fresh token for a person, after a password change made the old ones stale: of the scope of the one it
    /// replaces (`outside` — the change came from outside, with the codes behind it).
    pub fn reissue(&self, user_id: &str, outside: bool) -> Result<Option<String>, ApiError> {
        let scope = if outside { Scope::Outside } else { Scope::Home };
        Ok(self
            .users
            .by_id(user_id)?
            .filter(|user| user.status == UserStatus::Active)
            .map(|user| self.issue_at(&user, scope, now_ms())))
    }

    fn issue(&self, user: &UserRecord) -> String {
        self.issue_at(user, Scope::Home, now_ms())
    }

    fn issue_at(&self, user: &UserRecord, scope: Scope, now: u64) -> String {
        let claims = TokenClaims {
            user_id: user.id.clone(),
            version: user.token_version,
            expires_at: now + TOKEN_DAYS * DAY_MS,
            since: now,
            scope,
        };
        issue_token(&claims, &self.secret)
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn throttle(&self) -> &LoginThrottle {
        &self.throttle
    }

    /// The code the log shows: tests read it here.
    #[cfg(any(test, feature = "testing"))]
    pub fn setup_code(&self) -> String {
        self.setup_code.lock().unwrap().clone()
    }
}

/// The token of an `Authorization: Bearer …` header, when it has one.
fn bearer(authorization: Option<&str>) -> Option<&str> {
    authorization.and_then(|header| header.strip_prefix("Bearer ")).map(str::trim).filter(|token| !token.is_empty())
}

/// A setup code's letters and digits, lower case: what a person may type of it, the dash and spaces left out.
fn code_chars(code: &str) -> String {
    code.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

/// The secret the panel's tokens are signed with, sealed among the secrets and made at the first start. When it does
/// not open (the key file was lost), a new one is made and everyone signs in again.
fn signing_secret(secrets: &SecretsService) -> Result<String, ApiError> {
    let sealed = secrets.get(PANEL_SECRET);
    if let Some(secret) = sealed.as_ref().filter(|secret| secret.len() >= 32) {
        return Ok(secret.clone());
    }
    if sealed.is_some() {
        tracing::warn!("the token secret was not usable and was replaced: everyone signs in again");
    }
    let secret = random_hex(32);
    secrets.set(PANEL_SECRET, Some(&secret))?;
    Ok(secret)
}

#[cfg(test)]
#[path = "auth_outside_tests.rs"]
mod outside_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::users_repository::tests::person;
    use crate::storage::Db;
    use std::time::Duration;

    struct Built {
        auth: Arc<AuthService>,
        users: Arc<UsersRepository>,
        secrets: Arc<SecretsService>,
        db: Arc<Db>,
        events: tokio::sync::broadcast::Receiver<Arc<GatewayEvent>>,
    }

    impl Built {
        /// The failed sign-ins published so far: the name and the source.
        fn failures(&mut self) -> Vec<(Option<String>, String)> {
            let mut failed = Vec::new();
            while let Ok(event) = self.events.try_recv() {
                if let GatewayEvent::AuthFailed { name, source } = &*event {
                    failed.push((name.clone(), source.clone()));
                }
            }
            failed
        }
    }

    fn build() -> Built {
        let db = Arc::new(Db::memory());
        let events = EventBus::new();
        let receiver = events.subscribe();
        let users = Arc::new(UsersRepository::new(db.clone()));
        let keys = Arc::new(ApiKeysService::new(db.clone(), events.clone()));
        let secrets = Arc::new(SecretsService::new(db.clone(), None).unwrap());
        let factors = Arc::new(FactorsService::new(db.clone(), secrets.clone()));
        let auth = Arc::new(AuthService::new(users.clone(), keys, events, &secrets, factors).unwrap());
        Built { auth, users, secrets, db, events: receiver }
    }

    fn bearer(token: &str) -> String {
        format!("Bearer {token}")
    }

    #[tokio::test]
    async fn the_first_password_makes_the_admin_once() {
        let mut built = build();
        assert!(!built.auth.configured().unwrap());
        let first = built.auth.setup("admin-password-1", "  ", "setup").await.unwrap().unwrap();
        assert_eq!((first.user.name.as_str(), first.user.role, first.user.can_sign_in), ("admin", Role::Admin, true));
        assert!(built.auth.configured().unwrap());
        assert_eq!(built.auth.accounts().unwrap(), 1);
        assert!(built.auth.setup("another-password", "Второй", "setup").await.unwrap().is_none());
        assert_eq!(built.users.count().unwrap(), 1);
        let names: Vec<&str> = [built.events.try_recv().unwrap(), built.events.try_recv().unwrap()]
            .iter()
            .map(|event| event.name())
            .collect();
        assert_eq!(names, ["user.created", "auth.login"]);
        let principal = built.auth.authenticate(Some(&bearer(&first.token))).unwrap();
        assert_eq!((principal.id, principal.role), (first.user.id, Some(Role::Admin)));
    }

    #[tokio::test]
    async fn asks_for_the_setup_code_from_another_device_until_someone_exists() {
        let built = build();
        let code = built.auth.setup_code();
        assert_eq!(code.len(), 9, "NNNN-NNNN: {code}");
        assert!(built.auth.setup_code_matches(Some(&Value::String(format!(" {code} ")))));
        assert!(!built.auth.setup_code_matches(Some(&Value::String("0000-0000".into()))));
        assert!(!built.auth.setup_code_matches(None));
        built.auth.setup("admin-password-1", "admin", "setup").await.unwrap();
        assert!(!built.auth.setup_code_matches(Some(&Value::String(code))), "used up");
    }

    /// Windows test 21.11: `79188906` for `7918-8906` was refused. The dash and spaces are not part of the code; the
    /// count of wrong tries stays.
    #[tokio::test]
    async fn the_setup_code_counts_with_or_without_its_dash() {
        let built = build();
        let code = built.auth.setup_code();
        let plain = code.replace('-', "");
        let spaced = format!("{} {}", &plain[..4], &plain[4..]);
        for typed in [plain.as_str(), spaced.as_str(), code.as_str()] {
            assert!(built.auth.setup_code_matches(Some(&Value::String(typed.into()))), "{typed}");
        }
        assert!(!built.auth.setup_code_matches(Some(&Value::String(plain[..7].into()))), "a digit short");
        assert!(!built.auth.setup_code_matches(Some(&Value::String(format!("{plain}0")))), "a digit more");
        assert!(!built.auth.setup_code_matches(Some(&Value::String("----".into()))));
        let wrong = Some(Value::String("0000 0000".into()));
        let source = "192.0.2.9";
        let mut throttled = false;
        for _ in 0..20 {
            if matches!(built.auth.check_setup_code(wrong.as_ref(), source), Err(SetupRefused::Throttled { .. })) {
                throttled = true;
                break;
            }
        }
        assert!(throttled, "wrong codes are still counted");
    }

    #[tokio::test]
    async fn signs_in_by_name_or_alone_and_counts_failures_per_source() {
        let mut built = build();
        let hash = hash_password("anya-password").await.unwrap();
        built.users.insert(&person("u1", "Аня", Role::Member, Some(&hash))).unwrap();
        let LoginResult::Ok(alone) = built.auth.login(None, "anya-password", "10.0.0.5").await.unwrap() else {
            panic!("the only person signs in without a name");
        };
        assert!(alone.user.last_login_at.is_some());
        built.users.insert(&person("u2", "Миша", Role::Guest, None)).unwrap();
        built.users.insert(&person("u3", "Папа", Role::Member, Some(&hash))).unwrap();
        assert_eq!(built.auth.login(None, "anya-password", "10.0.0.5").await.unwrap(), LoginResult::Wrong);
        assert!(matches!(built.auth.login(Some(" аня "), "anya-password", "x").await.unwrap(), LoginResult::Ok(_)));
        assert_eq!(built.auth.login(Some("Миша"), "anything", "x").await.unwrap(), LoginResult::Wrong);
        assert_eq!(built.failures(), [(None, "10.0.0.5".to_string()), (Some("Миша".to_string()), "x".to_string())]);
        for _ in 0..5 {
            built.auth.login_at(Some("Аня"), "wrong", "attacker", 1000).await.unwrap();
        }
        let LoginResult::Throttled { wait_ms } =
            built.auth.login_at(Some("Аня"), "anya-password", "attacker", 2000).await.unwrap()
        else {
            panic!("throttled");
        };
        assert_eq!(wait_ms, 15 * 60_000 - 1000);
        assert_eq!(built.auth.throttle().wait_ms("10.0.0.5", now_ms()), 0, "another source signs in");
    }

    #[tokio::test]
    async fn checks_no_more_than_five_passwords_however_many_tries_come_at_once() {
        let mut built = build();
        let hash = hash_password("anya-password").await.unwrap();
        built.users.insert(&person("u1", "Аня", Role::Member, Some(&hash))).unwrap();
        let tries =
            (0..20).map(|n| built.auth.login(Some("Аня"), if n == 19 { "anya-password" } else { "wrong" }, "x"));
        let results = futures::future::join_all(tries).await;
        let wrong = results.iter().filter(|result| matches!(result, Ok(LoginResult::Wrong))).count();
        let throttled = results.iter().filter(|result| matches!(result, Ok(LoginResult::Throttled { .. }))).count();
        assert_eq!((wrong, throttled), (5, 15), "the right password at the end waits too");
        assert_eq!(built.failures().len(), 5);
    }

    #[tokio::test]
    async fn a_client_that_goes_away_mid_hash_has_still_used_its_try_and_is_heard() {
        let mut built = build();
        let hash = hash_password("anya-password").await.unwrap();
        built.users.insert(&person("u1", "Аня", Role::Member, Some(&hash))).unwrap();
        for _ in 0..5 {
            let gone =
                tokio::time::timeout(Duration::from_millis(1), built.auth.login(Some("Аня"), "wrong", "x")).await;
            assert!(gone.is_err(), "the hash takes longer than the client waits");
        }
        let heard = || async {
            for _ in 0..200 {
                if built.auth.throttle().wait_ms("x", now_ms()) > 0 {
                    return true;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            false
        };
        assert!(heard().await, "five tries counted");
        assert!(matches!(
            built.auth.login(Some("Аня"), "anya-password", "x").await.unwrap(),
            LoginResult::Throttled { .. }
        ));
        let mut failed = Vec::new();
        for _ in 0..200 {
            failed.extend(built.failures());
            if failed.len() == 5 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(failed.len(), 5, "each failure reaches the audit log");
    }

    #[tokio::test]
    async fn writes_no_more_of_a_wrong_name_than_a_person_may_have() {
        let mut built = build();
        let long = "Я".repeat(10_000);
        assert_eq!(built.auth.login(Some(&long), "wrong-password", "x").await.unwrap(), LoginResult::Wrong);
        let failed = built.failures();
        assert_eq!(failed[0].0.as_deref(), Some("Я".repeat(MAX_NAME).as_str()));
    }

    #[test]
    fn counts_wrong_setup_codes_per_source_like_passwords() {
        let built = build();
        let code = Value::String(built.auth.setup_code());
        let wrong = Value::String("0000-0000".into());
        for _ in 0..4 {
            assert_eq!(built.auth.check_setup_code_at(Some(&wrong), "phone", 1000), Err(SetupRefused::WrongCode));
        }
        assert_eq!(built.auth.check_setup_code_at(Some(&code), "phone", 1000), Ok(()), "the right code clears");
        for _ in 0..5 {
            assert_eq!(built.auth.check_setup_code_at(None, "phone", 2000), Err(SetupRefused::WrongCode));
        }
        assert_eq!(
            built.auth.check_setup_code_at(Some(&code), "phone", 3000),
            Err(SetupRefused::Throttled { wait_ms: 15 * 60_000 - 1000 })
        );
        assert_eq!(built.auth.check_setup_code_at(Some(&code), "laptop", 3000), Ok(()), "per source");
    }

    #[tokio::test]
    async fn a_database_that_fails_is_an_error_not_nobody() {
        let built = build();
        let first = built.auth.setup("admin-password-1", "admin", "setup").await.unwrap().unwrap();
        let header = bearer(&first.token);
        built.db.with(|c| c.execute_batch("DROP TABLE user_settings; DROP TABLE users; DROP TABLE api_keys;")).unwrap();
        let error = built.auth.try_authenticate(Some(&header)).unwrap_err();
        assert_eq!(error.status, axum::http::StatusCode::INTERNAL_SERVER_ERROR);
        let key = format!("Bearer vgw_0123456789ab_{}", "A".repeat(43));
        assert!(built.auth.try_authenticate(Some(&key)).is_err(), "a key's check too");
        assert!(built.auth.authenticate(Some(&header)).is_none(), "the lenient form reads it as nobody");
        assert_eq!(built.auth.try_authenticate(Some("Bearer junk")).unwrap(), None, "a bad token is still nobody");
    }

    #[tokio::test]
    async fn a_token_ends_with_its_version_status_or_password() {
        let built = build();
        let first = built.auth.setup("admin-password-1", "admin", "setup").await.unwrap().unwrap();
        let header = bearer(&first.token);
        assert!(built.auth.authenticate(Some(&header)).is_some());
        assert!(built.auth.authenticate(Some(&first.token)).is_none(), "Bearer is required");
        assert!(built.auth.authenticate(Some("Bearer ")).is_none());
        assert!(built.auth.authenticate(None).is_none());
        built.users.bump_token_version(&first.user.id).unwrap();
        assert!(built.auth.authenticate(Some(&header)).is_none());
        let fresh = built.auth.reissue(&first.user.id, false).unwrap().unwrap();
        assert!(built.auth.authenticate(Some(&bearer(&fresh))).is_some());
        built
            .users
            .update(&first.user.id, &UserChanges { status: Some(UserStatus::Disabled), ..UserChanges::default() })
            .unwrap();
        assert!(built.auth.authenticate(Some(&bearer(&fresh))).is_none());
        assert!(built.auth.reissue(&first.user.id, false).unwrap().is_none());
    }

    #[test]
    fn keeps_the_signing_secret_sealed_across_a_restart() {
        let built = build();
        let stored: String = built
            .db
            .with(|c| c.query_row("SELECT ciphertext FROM secrets WHERE id = ?1", [PANEL_SECRET], |row| row.get(0)))
            .unwrap();
        assert!(!stored.contains(&built.auth.secret));
        let again = signing_secret(&built.secrets).unwrap();
        assert_eq!(again, built.auth.secret);
        built.secrets.set(PANEL_SECRET, Some("too-short")).unwrap();
        let replaced = signing_secret(&built.secrets).unwrap();
        assert_eq!(replaced.len(), 64);
        assert_ne!(replaced, built.auth.secret);
    }
}
