//! A person's codes and remembered devices: set up with a first code, each code and recovery code taken once, a
//! device's mark good for its person, its token version and 30 days, everything gone when the codes go.

use super::*;
use crate::access::users_repository::tests::person;
use crate::access::users_repository::UsersRepository;
use crate::core::identity::roles::Role;

const NOW: u64 = 1_800_000_000_000;

struct Built {
    factors: FactorsService,
    secrets: Arc<SecretsService>,
    db: Arc<Db>,
}

fn build() -> Built {
    let db = Arc::new(Db::memory());
    let secrets = Arc::new(SecretsService::new(db.clone(), None).unwrap());
    let users = UsersRepository::new(db.clone());
    users.insert(&person("u-1", "Аня", Role::Admin, Some("scrypt:x:y"))).unwrap();
    users.insert(&person("u-2", "Борис", Role::Member, Some("scrypt:x:y"))).unwrap();
    Built { factors: FactorsService::new(db.clone(), secrets.clone()), secrets, db }
}

/// The code an authenticator app shows for a setup begun, at a moment.
pub(crate) fn code(begun: &Begun, at: u64) -> String {
    totp::code_at(&totp::from_base32(&begun.secret), totp::step_of(at))
}

fn written(db: &Db) -> Vec<serde_json::Value> {
    crate::course::flush(db);
    db.with(|c| {
        let mut rows = c.prepare("SELECT data FROM course_events WHERE kind = 'access.factor' ORDER BY id")?;
        let data = rows.query_map([], |row| row.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>();
        data
    })
    .unwrap()
    .iter()
    .map(|data| serde_json::from_str(data).unwrap())
    .collect()
}

#[test]
fn codes_go_on_with_a_first_right_code_and_give_ten_recovery_codes_once() {
    let built = build();
    assert_eq!(built.factors.view("u-1").unwrap(), FactorView { on: false, recovery_left: 0, since: None });
    let begun = built.factors.begin("u-1", "Дом", "Аня", NOW);
    assert_eq!(begun.secret.len(), 32, "160 bits in base32");
    assert!(begun.uri.starts_with("otpauth://totp/%D0%94%D0%BE%D0%BC:%D0%90%D0%BD%D1%8F?secret="), "{}", begun.uri);
    assert_eq!(built.factors.confirm("u-1", "000000", NOW, "person-u-1").unwrap(), None, "a wrong code");
    assert!(!built.factors.has("u-1").unwrap());
    assert_eq!(built.factors.confirm("u-2", &code(&begun, NOW), NOW, "person-u-2").unwrap(), None, "another's setup");
    let codes = built.factors.confirm("u-1", &code(&begun, NOW), NOW, "person-u-1").unwrap().unwrap();
    assert_eq!(codes.len(), RECOVERY_CODES);
    assert!(codes.iter().all(|code| code.len() == 11 && code.as_bytes()[5] == b'-'), "{codes:?}");
    assert!(built.factors.has("u-1").unwrap() && built.factors.view("u-1").unwrap().recovery_left == 10);
    assert!(built.secrets.get("totp:u-1").is_some(), "the secret sealed");
    assert_eq!(built.factors.with_codes().unwrap(), HashSet::from(["u-1".to_string()]));
    // The setup's code is taken: not again.
    assert_eq!(built.factors.check("u-1", Some(&code(&begun, NOW)), None, NOW).unwrap(), None);
    let later = NOW + 60_000;
    assert_eq!(built.factors.check("u-1", Some(&code(&begun, later)), None, later).unwrap(), Some(Proof::Code));
    assert_eq!(built.factors.check("u-1", Some(&code(&begun, later)), None, later).unwrap(), None, "once");
    // A setup that waited too long is gone.
    let again = built.factors.begin("u-2", "Дом", "Борис", NOW);
    let late = NOW + 11 * 60_000;
    assert_eq!(built.factors.confirm("u-2", &code(&again, late), late, "person-u-2").unwrap(), None);
    assert_eq!(written(&built.db), [json!({ "user": "u-1", "change": "on" })]);
}

#[test]
fn a_recovery_code_is_taken_once_and_new_ones_replace_the_rest() {
    let built = build();
    let begun = built.factors.begin("u-1", "Дом", "Аня", NOW);
    let codes = built.factors.confirm("u-1", &code(&begun, NOW), NOW, "person-u-1").unwrap().unwrap();
    let typed = codes[3].to_uppercase().replace('-', " ");
    assert_eq!(built.factors.check("u-1", None, Some(&typed), NOW).unwrap(), Some(Proof::Recovery));
    assert_eq!(built.factors.check("u-1", None, Some(&codes[3]), NOW).unwrap(), None, "used up");
    assert_eq!(built.factors.check("u-2", None, Some(&codes[4]), NOW).unwrap(), None, "another's");
    assert_eq!(built.factors.view("u-1").unwrap().recovery_left, 9);
    let fresh = built.factors.new_recovery("u-1", "person-u-1").unwrap().unwrap();
    assert_eq!(built.factors.check("u-1", None, Some(&codes[4]), NOW).unwrap(), None, "the old ones are gone");
    assert_eq!(built.factors.check("u-1", None, Some(&fresh[0]), NOW).unwrap(), Some(Proof::Recovery));
    assert_eq!(built.factors.new_recovery("u-2", "person-u-2").unwrap(), None, "no codes, no recovery codes");
}

#[test]
fn a_devices_mark_holds_for_its_person_its_token_version_and_thirty_days() {
    let built = build();
    let mark = built.factors.remember("u-1", 4, "Safari · iPhone", NOW).unwrap();
    assert!(built.factors.known_device("u-1", 4, &mark, NOW + 1000).unwrap());
    assert!(!built.factors.known_device("u-2", 4, &mark, NOW).unwrap(), "another person's");
    assert!(!built.factors.known_device("u-1", 5, &mark, NOW).unwrap(), "a new password ended it");
    assert!(!built.factors.known_device("u-1", 4, &mark, NOW + DEVICE_MS + 1).unwrap(), "30 days");
    let (id, _) = mark.split_once('.').unwrap();
    assert!(!built.factors.known_device("u-1", 4, &format!("{id}.wrong"), NOW).unwrap());
    assert!(!built.factors.known_device("u-1", 4, "nonsense", NOW).unwrap());
    let devices = built.factors.devices("u-1", 4, NOW).unwrap();
    assert_eq!(devices.len(), 1);
    assert_eq!((devices[0].name.as_str(), devices[0].last_used_at.is_some()), ("Safari · iPhone", true));
    assert!(built.factors.devices("u-1", 5, NOW).unwrap().is_empty(), "ended marks are not shown");
    assert!(!built.factors.forget_device("u-2", id).unwrap(), "only one's own");
    assert!(built.factors.forget_device("u-1", id).unwrap());
    assert!(!built.factors.known_device("u-1", 4, &mark, NOW).unwrap());
}

#[test]
fn codes_off_take_the_secret_and_the_devices_with_them() {
    let built = build();
    let begun = built.factors.begin("u-1", "Дом", "Аня", NOW);
    built.factors.confirm("u-1", &code(&begun, NOW), NOW, "person-u-1").unwrap().unwrap();
    let mark = built.factors.remember("u-1", 0, "Firefox", NOW).unwrap();
    assert!(built.factors.off("u-1", "reset", "person-u-2").unwrap());
    assert!(!built.factors.has("u-1").unwrap() && built.secrets.get("totp:u-1").is_none());
    assert!(!built.factors.known_device("u-1", 0, &mark, NOW).unwrap());
    assert!(!built.factors.off("u-1", "off", "person-u-1").unwrap(), "nothing left");
    let changes: Vec<serde_json::Value> = written(&built.db).into_iter().map(|event| event["change"].clone()).collect();
    assert_eq!(changes, [json!("on"), json!("reset")]);
}
