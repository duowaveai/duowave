//! A service refused an app's key (docs/plans/app-key-rights.md). Every request of an app goes through
//! `host.http.fetch`; the hub holds the app's secrets, so it knows which of them a request carries. A 401 or 403 to
//! such a request is a refusal of that key, whatever the service: the hub words it once, with the rights the
//! manifest names (`needs`, in the service's own words) and the service's own message, and keeps it as working state
//! for the panel's mark and for a handler that throws after it. Never the key, never its mask.

use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex};

use serde::Serialize;
use serde_json::Value;

use crate::plugins::manifest::SettingSpec;

/// The shortest secret looked for in a request: the safe hides plugins' keys from 4 characters too.
const MIN_SECRET: usize = 4;
/// The most of the service's own words kept.
const MAX_SAYS: usize = 200;

/// One refusal of a key, as the panel and the app see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Refusal {
    /// The setting's key in the manifest.
    pub setting: String,
    pub status: u16,
    /// The host that refused.
    pub host: String,
    /// The phrase for the person.
    pub text: String,
    /// When, in ms since the epoch.
    pub at: u64,
}

/// By app, by setting key: the last refusal not yet cleared by a new key or by an answer below 400.
static REFUSALS: LazyLock<Mutex<HashMap<String, BTreeMap<String, Refusal>>>> = LazyLock::new(Default::default);

fn refusals() -> std::sync::MutexGuard<'static, HashMap<String, BTreeMap<String, Refusal>>> {
    REFUSALS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The keys of the secrets (`(key, value)`) a request carries: in a header's value or in its address.
pub fn carried(secrets: &[(String, String)], request: &Value) -> Vec<String> {
    let url = request.get("url").and_then(Value::as_str).unwrap_or_default();
    let headers: Vec<&str> = request
        .get("headers")
        .and_then(Value::as_object)
        .map(|headers| headers.values().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    secrets
        .iter()
        .filter(|(_, value)| value.chars().count() >= MIN_SECRET)
        .filter(|(_, value)| {
            url.contains(value.as_str()) || headers.iter().any(|header| header.contains(value.as_str()))
        })
        .map(|(key, _)| key.clone())
        .collect()
}

/// The service's own message in a refusal's body, when it gives one: `error.message`, `message`,
/// `error_description`, `error` (a string), in that order, on one line and cut.
pub fn service_says(body: &str) -> Option<String> {
    let json: Value = serde_json::from_str(body).ok()?;
    let found = [
        json.pointer("/error/message"),
        json.get("message"),
        json.get("error_description"),
        json.get("error").filter(|error| error.is_string()),
    ]
    .into_iter()
    .flatten()
    .find_map(Value::as_str)?;
    let line = found.split_whitespace().collect::<Vec<_>>().join(" ");
    (!line.is_empty()).then(|| line.chars().take(MAX_SAYS).collect())
}

/// The phrase for a refusal: 401 — the key does not fit; 403 — the service refused it, with the rights it needs
/// when the manifest names them. The service's words go in as they are: a 403 is not always about rights.
pub fn phrase(status: u16, setting: &SettingSpec, says: Option<&str>) -> String {
    let title = setting.title.as_str();
    let says = says.unwrap_or_default();
    match (status, setting.needs.as_deref(), says.is_empty()) {
        (401, _, true) => {
            crate::tr!("Ключ «{title}» не подошёл. Впишите новый в настройках приложения.", title = title)
        }
        (401, _, false) => crate::tr!(
            "Ключ «{title}» не подошёл: {says}. Впишите новый в настройках приложения.",
            title = title,
            says = says
        ),
        (_, Some(needs), true) => {
            crate::tr!("Сервис отказал ключу «{title}». Нужны права: {needs}.", title = title, needs = needs)
        }
        (_, Some(needs), false) => crate::tr!(
            "Сервис отказал ключу «{title}»: {says}. Нужны права: {needs}.",
            title = title,
            says = says,
            needs = needs
        ),
        (_, None, true) => {
            crate::tr!("Сервис отказал ключу «{title}». Возможно, у ключа не хватает прав.", title = title)
        }
        (_, None, false) => crate::tr!(
            "Сервис отказал ключу «{title}»: {says}. Возможно, у ключа не хватает прав.",
            title = title,
            says = says
        ),
    }
}

/// Keeps a refusal: the panel's mark, and the answer of a handler that throws after it.
pub fn note(plugin: &str, refusal: Refusal) {
    refusals().entry(plugin.to_string()).or_default().insert(refusal.setting.clone(), refusal);
}

/// A key worked again (an answer below 400) or was replaced: its mark goes.
pub fn clear(plugin: &str, setting: &str) {
    let mut all = refusals();
    if let Some(of) = all.get_mut(plugin) {
        of.remove(setting);
        if of.is_empty() {
            all.remove(plugin);
        }
    }
}

/// An app removed: all its marks go.
pub fn forget(plugin: &str) {
    refusals().remove(plugin);
}

/// An app's refusals by setting key, for the panel.
pub fn of(plugin: &str) -> BTreeMap<String, Refusal> {
    refusals().get(plugin).cloned().unwrap_or_default()
}

/// The latest refusal of an app since `at` (ms): what a handler that threw after it answers instead.
pub fn since(plugin: &str, at: u64) -> Option<Refusal> {
    refusals().get(plugin)?.values().filter(|refusal| refusal.at >= at).max_by_key(|refusal| refusal.at).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn token(needs: Option<&str>) -> SettingSpec {
        SettingSpec {
            key: "token".into(),
            r#type: crate::plugins::manifest::SettingType::String,
            title: "Токен Hetzner".into(),
            description: None,
            default: None,
            options: None,
            secret: true,
            optional: false,
            required: false,
            needs: needs.map(str::to_string),
            r#where: None,
            fields: Vec::new(),
        }
    }

    #[test]
    fn finds_the_key_in_a_header_or_the_address_and_skips_short_ones() {
        let secrets = vec![("token".to_string(), "abcd1234".to_string()), ("pin".to_string(), "12".to_string())];
        let header = json!({ "url": "https://api.example/v1", "headers": { "Authorization": "Bearer abcd1234" } });
        let query = json!({ "url": "https://api.example/v1?key=abcd1234&pin=12" });
        let none = json!({ "url": "https://api.example/v1", "headers": { "Accept": "application/json" } });
        assert_eq!(carried(&secrets, &header), ["token"]);
        assert_eq!(carried(&secrets, &query), ["token"]);
        assert!(carried(&secrets, &none).is_empty());
    }

    #[test]
    fn reads_the_service_s_own_words() {
        let hetzner = r#"{"error":{"code":"forbidden","message":"insufficient permissions for this token"}}"#;
        assert_eq!(service_says(hetzner).as_deref(), Some("insufficient permissions for this token"));
        assert_eq!(service_says(r#"{"message":"Bad  credentials"}"#).as_deref(), Some("Bad credentials"));
        assert_eq!(service_says(r#"{"error":"invalid_token"}"#).as_deref(), Some("invalid_token"));
        assert_eq!(service_says("<html>Forbidden</html>"), None);
    }

    #[test]
    fn words_a_refusal_with_the_rights_and_the_service_s_words() {
        let with = phrase(403, &token(Some("Read & Write")), Some("insufficient permissions"));
        assert!(with.contains("Read & Write") && with.contains("insufficient permissions"), "{with}");
        let without = phrase(403, &token(None), None);
        assert!(without.contains("Возможно"), "{without}");
        assert!(phrase(401, &token(Some("Read")), None).contains("не подошёл"));
    }

    #[test]
    fn keeps_and_clears_marks() {
        let refusal =
            |at| Refusal { setting: "token".into(), status: 403, host: "api.example".into(), text: "x".into(), at };
        note("p-test-refusal", refusal(10));
        assert_eq!(since("p-test-refusal", 5).map(|found| found.at), Some(10));
        assert_eq!(since("p-test-refusal", 11), None);
        clear("p-test-refusal", "token");
        assert!(of("p-test-refusal").is_empty());
    }
}
