//! The sign-in from outside the home (docs/plans/self-host-stage3.md, 2.5–2.6): the password gives a ticket, the code
//! a token of the outside scope; a device remembered skips the code; wrong codes lock the person's sign-in from outside
//! for an hour; an outside token is renewed while it is used, three months at most; only it counts from outside.

use super::*;
use crate::access::factors::Begun;
use crate::access::totp;
use crate::storage::Db;
use serde_json::{json, Value};

const SOURCE: &str = "relay:203.0.113.7";

struct Built {
    auth: Arc<AuthService>,
    factors: Arc<FactorsService>,
    users: Arc<UsersRepository>,
    keys: Arc<ApiKeysService>,
    db: Arc<Db>,
    told: Arc<Mutex<Vec<(String, String)>>>,
}

/// The admins' notices, as they would go to the outbox: the idem and the text.
struct Told(Arc<Mutex<Vec<(String, String)>>>);

impl AdminNotices for Told {
    fn tell_admins(&self, key: &str, idem: &str, text: &str) {
        assert_eq!(key, "outside");
        self.0.lock().unwrap().push((idem.to_string(), text.to_string()));
    }
}

fn build() -> Built {
    let db = Arc::new(Db::memory());
    let events = EventBus::new();
    let users = Arc::new(UsersRepository::new(db.clone()));
    let keys = Arc::new(ApiKeysService::new(db.clone(), events.clone()));
    let secrets = Arc::new(SecretsService::new(db.clone(), None).unwrap());
    let factors = Arc::new(FactorsService::new(db.clone(), secrets.clone()));
    let auth = Arc::new(AuthService::new(users.clone(), keys.clone(), events, &secrets, factors.clone()).unwrap());
    let told = Arc::new(Mutex::new(Vec::new()));
    auth.set_notices(Arc::new(Told(told.clone())));
    Built { auth, factors, users, keys, db, told }
}

fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

fn outside() -> Outside {
    Outside { way: "relay", mark: None, device: "Safari · iPhone".into() }
}

/// The code the person's app shows at a moment.
fn code(begun: &Begun, at: u64) -> String {
    totp::code_at(&totp::from_base32(&begun.secret), totp::step_of(at))
}

/// A code that is right at none of the three steps around a moment.
fn wrong_code(begun: &Begun, at: u64) -> String {
    let step = totp::step_of(at);
    let right: Vec<String> =
        [step - 1, step, step + 1].iter().map(|step| totp::code_at(&totp::from_base32(&begun.secret), *step)).collect();
    (0..).map(|n| format!("{n:06}")).find(|typed| !right.contains(typed)).unwrap()
}

/// The admin Аня with codes on, set up at `now`.
async fn admin_with_codes(built: &Built, now: u64) -> (SignedIn, Begun) {
    let admin = built.auth.setup("admin-password-1", "Аня", "setup").await.unwrap().unwrap();
    let begun = built.factors.begin(&admin.user.id, "Дом", "Аня", now);
    built.factors.confirm(&admin.user.id, &code(&begun, now), now, "person").unwrap().unwrap();
    (admin, begun)
}

async fn ticket(built: &Built, source: &str, now: u64) -> String {
    match built.auth.login_full(Some("Аня"), "admin-password-1", source, Some(&outside()), now).await.unwrap() {
        LoginResult::Code { ticket } => ticket,
        other => panic!("{other:?}"),
    }
}

fn outcomes(db: &Db) -> Vec<String> {
    crate::course::flush(db);
    db.with(|c| {
        let mut rows = c.prepare("SELECT data FROM course_events WHERE kind = 'access.outside' ORDER BY id")?;
        let data = rows.query_map([], |row| row.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>();
        data
    })
    .unwrap()
    .iter()
    .map(|data| serde_json::from_str::<Value>(data).unwrap()["outcome"].as_str().unwrap().to_string())
    .collect()
}

#[tokio::test]
async fn a_password_from_outside_asks_for_the_code_and_the_code_gives_an_outside_token() {
    let built = build();
    let now = now_ms();
    let admin = built.auth.setup("admin-password-1", "Аня", "setup").await.unwrap().unwrap();
    let id = admin.user.id.clone();
    let refused = built.auth.login_full(Some("Аня"), "admin-password-1", SOURCE, Some(&outside()), now).await.unwrap();
    assert_eq!(refused, LoginResult::NoCodes, "no codes, no sign-in from outside");
    let begun = built.factors.begin(&id, "Дом", "Аня", now);
    built.factors.confirm(&id, &code(&begun, now), now, "person").unwrap().unwrap();
    let wrong = built.auth.login_full(Some("Аня"), "wrong-password", SOURCE, Some(&outside()), now).await.unwrap();
    assert_eq!(wrong, LoginResult::Wrong);
    let ticket = ticket(&built, SOURCE, now).await;
    assert!(
        built.auth.try_authenticate_outside(Some(&bearer(&admin.token)), true).unwrap().is_none(),
        "a token of home does not count from outside"
    );
    let later = now + 30_000;
    let answer = built
        .auth
        .login_code(&ticket, Some(&code(&begun, later)), None, true, "Safari · iPhone", SOURCE, later)
        .unwrap();
    let CodeResult::Ok { signed_in, mark } = answer else { panic!("{answer:?}") };
    let principal = built.auth.try_authenticate_outside(Some(&bearer(&signed_in.token)), false).unwrap().unwrap();
    assert_eq!(principal.id, id);
    assert!(built.auth.try_authenticate(Some(&bearer(&signed_in.token))).unwrap().is_some(), "and at home too");
    let again = built.auth.login_code(&ticket, Some(&code(&begun, later)), None, false, "", SOURCE, later).unwrap();
    assert_eq!(again, CodeResult::Expired, "a ticket is used once");
    // The device remembered: its password alone, from anywhere.
    let mark = mark.unwrap();
    let remembered = Outside { mark: Some(mark.clone()), ..outside() };
    let answer =
        built.auth.login_full(Some("Аня"), "admin-password-1", "relay:198.51.100.1", Some(&remembered), later).await;
    let LoginResult::Ok(signed_in) = answer.unwrap() else { panic!("the device is remembered") };
    assert!(built.auth.try_authenticate_outside(Some(&bearer(&signed_in.token)), false).unwrap().is_some());
    // «Выйти везде» ends the mark with the tokens.
    built.users.bump_token_version(&id).unwrap();
    let answer = built.auth.login_full(Some("Аня"), "admin-password-1", SOURCE, Some(&remembered), later).await;
    assert!(matches!(answer.unwrap(), LoginResult::Code { .. }));
    let told = built.told.lock().unwrap().clone();
    assert_eq!(told.len(), 1, "the admins hear of a new device once: {told:?}");
    assert_eq!(told[0].1, "Вход снаружи: Аня, новое устройство, Safari · iPhone.");
    assert_eq!(outcomes(&built.db), ["no_factor", "wrong_password", "ok", "remembered"]);
}

#[tokio::test]
async fn a_ticket_is_its_sources_and_waits_five_minutes() {
    let built = build();
    let now = now_ms();
    let (_, begun) = admin_with_codes(&built, now).await;
    let first = ticket(&built, SOURCE, now).await;
    let elsewhere = built.auth.login_code(&first, Some(&code(&begun, now)), None, false, "", "relay:198.51.100.1", now);
    assert_eq!(elsewhere.unwrap(), CodeResult::Expired, "another source");
    let here = built.auth.login_code(&first, Some(&code(&begun, now)), None, false, "", SOURCE, now).unwrap();
    assert_eq!(here, CodeResult::Expired, "and the ticket is gone");
    let second = ticket(&built, SOURCE, now).await;
    let late = now + 5 * 60_000 + 1;
    let answer = built.auth.login_code(&second, Some(&code(&begun, late)), None, false, "", SOURCE, late).unwrap();
    assert_eq!(answer, CodeResult::Expired, "five minutes");
    let third = ticket(&built, SOURCE, late).await;
    let answer = built.auth.login_code(&third, None, Some("nonsense"), false, "", SOURCE, late).unwrap();
    assert_eq!(answer, CodeResult::Wrong);
    assert!(matches!(
        built
            .auth
            .login_code(&third, Some(&code(&begun, late + 30_000)), None, false, "", SOURCE, late + 30_000)
            .unwrap(),
        CodeResult::Ok { mark: None, .. }
    ));
}

#[tokio::test]
async fn ten_wrong_codes_lock_the_persons_sign_in_from_outside_for_an_hour_and_tell_the_admins() {
    let built = build();
    let now = now_ms();
    let (_, begun) = admin_with_codes(&built, now).await;
    let wrong = wrong_code(&begun, now);
    for round in 0..2 {
        let ticket = ticket(&built, SOURCE, now).await;
        for n in 0..5 {
            let answer = built.auth.login_code(&ticket, Some(&wrong), None, false, "", SOURCE, now).unwrap();
            if round == 1 && n == 4 {
                assert_eq!(answer, CodeResult::Locked { wait_ms: CODES_LOCK_MS }, "the tenth");
            } else {
                assert_eq!(answer, CodeResult::Wrong, "round {round}, code {n}");
            }
        }
        let used_up = built.auth.login_code(&ticket, Some(&code(&begun, now)), None, false, "", SOURCE, now).unwrap();
        assert_eq!(used_up, CodeResult::Expired, "five codes a ticket");
    }
    let ticket_now = ticket(&built, SOURCE, now + 60_000).await;
    let right = code(&begun, now + 60_000);
    let answer = built.auth.login_code(&ticket_now, Some(&right), None, false, "", SOURCE, now + 60_000).unwrap();
    assert_eq!(answer, CodeResult::Locked { wait_ms: CODES_LOCK_MS - 60_000 }, "even the right code waits");
    let hour = now + CODES_LOCK_MS + 1;
    let ticket_later = ticket(&built, SOURCE, hour).await;
    let answer =
        built.auth.login_code(&ticket_later, Some(&code(&begun, hour)), None, false, "", SOURCE, hour).unwrap();
    assert!(matches!(answer, CodeResult::Ok { .. }), "an hour later");
    let told = built.told.lock().unwrap().clone();
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(told[0].1.starts_with("Вход снаружи для «Аня» закрыт на час"), "{told:?}");
    let outcomes = outcomes(&built.db);
    assert_eq!(outcomes.iter().filter(|outcome| *outcome == "wrong_code").count(), 9);
    assert_eq!(outcomes.iter().filter(|outcome| *outcome == "locked").count(), 1);
}

#[tokio::test]
async fn a_recovery_code_signs_in_once_instead_of_the_code() {
    let built = build();
    let now = now_ms();
    let admin = built.auth.setup("admin-password-1", "Аня", "setup").await.unwrap().unwrap();
    let begun = built.factors.begin(&admin.user.id, "Дом", "Аня", now);
    let recovery = built.factors.confirm(&admin.user.id, &code(&begun, now), now, "person").unwrap().unwrap();
    let first = ticket(&built, SOURCE, now).await;
    let answer = built.auth.login_code(&first, None, Some(&recovery[0]), false, "", SOURCE, now).unwrap();
    assert!(matches!(answer, CodeResult::Ok { .. }));
    let second = ticket(&built, SOURCE, now).await;
    let answer = built.auth.login_code(&second, None, Some(&recovery[0]), false, "", SOURCE, now).unwrap();
    assert_eq!(answer, CodeResult::Wrong, "used up");
    assert_eq!(outcomes(&built.db), ["recovery", "wrong_code"]);
}

#[tokio::test]
async fn an_outside_token_is_renewed_after_a_day_of_use_and_ends_three_months_after_its_sign_in() {
    let built = build();
    let now = now_ms();
    let admin = built.auth.setup("admin-password-1", "Аня", "setup").await.unwrap().unwrap();
    let user = built.users.by_id(&admin.user.id).unwrap().unwrap();
    let token = built.auth.issue_at(&user, Scope::Outside, now);
    assert_eq!(built.auth.renewed_at(Some(&bearer(&token)), now + 1000), None, "not within a day");
    assert_eq!(built.auth.renewed_at(Some(&bearer(&admin.token)), now + 2 * DAY_MS), None, "not a home token");
    let day = now + DAY_MS + 1;
    let fresh = built.auth.renewed_at(Some(&bearer(&token)), day).unwrap();
    let claims = read_token(&fresh, &built.auth.secret, day).unwrap();
    assert_eq!((claims.expires_at, claims.since, claims.scope), (day + TOKEN_DAYS * DAY_MS, now, Scope::Outside));
    // Near the end, never past three months from the sign-in.
    let mut last = fresh;
    for month in 1..=3 {
        let at = now + month * 29 * DAY_MS;
        if let Some(next) = built.auth.renewed_at(Some(&bearer(&last)), at) {
            last = next;
        }
    }
    let claims = read_token(&last, &built.auth.secret, now).unwrap();
    assert_eq!(claims.expires_at, now + OUTSIDE_LONGEST_MS);
    let at_the_end = now + OUTSIDE_LONGEST_MS - 1000;
    assert!(built.auth.authenticate_outside_at(Some(&bearer(&last)), false, at_the_end).unwrap().is_some());
    assert_eq!(built.auth.renewed_at(Some(&bearer(&last)), at_the_end), None, "nothing past the end to give");
    // A token past three months from its sign-in does not count from outside, whatever its expiry says.
    let old = issue_token(
        &TokenClaims { expires_at: now + 200 * DAY_MS, ..read_token(&token, &built.auth.secret, now).unwrap() },
        &built.auth.secret,
    );
    let past = now + OUTSIDE_LONGEST_MS + 1;
    assert!(built.auth.authenticate_outside_at(Some(&bearer(&old)), false, past).unwrap().is_none());
    // Nor does a key through the relay; past the relay (PANEL_REMOTE) it does.
    let input = json!({ "name": "Скрипт", "grants": ["station.view"] });
    let key = built.keys.create(input.as_object().unwrap(), None).unwrap();
    assert!(built.auth.try_authenticate_outside(Some(&bearer(&key.secret)), false).unwrap().is_none());
    assert!(built.auth.try_authenticate_outside(Some(&bearer(&key.secret)), true).unwrap().is_some());
}
