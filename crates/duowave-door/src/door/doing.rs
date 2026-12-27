//! What is being done for the person at this moment (docs/plans/chat-flow.md, section 1): a kind, and what a person
//! may read of it — a site, a connection's name. The words are the screen's own, in its language
//! (docs/plans/phone-tasks/README.md, section 5a). Never a tool's raw name, a command or a path.
//!
//! It is state, not history: nobody writes it down.

use serde::{Deserialize, Serialize};

/// What is done, by its meaning for a person.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoingKind {
    /// The model thinks.
    Think,
    /// A search of the web.
    Search,
    /// A page of the web is read; `site` when it has a name for people.
    Fetch,
    /// Files are looked at.
    Read,
    /// A file, a page or a draft is written.
    Edit,
    /// A program runs: a count, a check, a build.
    Execute,
    /// A connection or an app is asked: `name`, its title for people.
    Connection,
    /// The plan is made.
    Plan,
    /// The answer is written.
    Write,
    /// Something with no word for people: the screen says its plain «I am on it».
    #[default]
    #[serde(other)]
    Other,
}

/// What is being done now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Doing {
    pub kind: DoingKind,
    /// The site of a page read: a public host, nothing after it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
    /// What is asked, by its title for people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl Doing {
    pub fn of(kind: DoingKind) -> Doing {
        Doing { kind, site: None, name: None }
    }

    /// A connection or an app by its title; with none it has no word for people.
    pub fn at(name: Option<&str>) -> Doing {
        match name.map(str::trim).filter(|name| !name.is_empty()) {
            Some(name) => Doing { kind: DoingKind::Connection, site: None, name: Some(name.to_string()) },
            None => Doing::of(DoingKind::Other),
        }
    }

    /// A page read, by its address.
    pub fn page(address: &str) -> Doing {
        Doing { kind: DoingKind::Fetch, site: site_of(address), name: None }
    }
}

/// A site's name is no longer than this: a longer one is a machine's, not a person's.
const SITE_MAX: usize = 48;

/// The names of a home's or a computer's own places: nothing a person knows as a site.
const NOT_SITES: [&str; 8] = ["localhost", "local", "lan", "home", "internal", "intranet", "test", "arpa"];

/// The site of an address as a person knows it: `https://www.example.com/a?b` is `example.com`. None for anything but
/// a page of the web by a public name: an address by numbers, a machine at home, a file, words.
pub fn site_of(address: &str) -> Option<String> {
    let address = address.trim();
    let (scheme, rest) = address.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let host = rest.split(['/', '?', '#', '\\']).next()?;
    // What stands before `@` is a name to sign in with, never the site.
    let host = host.rsplit('@').next()?;
    let host = host.split(':').next()?.trim_end_matches('.').to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let (_, last) = host.rsplit_once('.')?;
    let named = host.split('.').all(|part| {
        !part.is_empty() && part.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_' || !c.is_ascii())
    });
    let numbers = last.chars().all(|c| c.is_ascii_digit());
    (named && !numbers && !NOT_SITES.contains(&last) && host.chars().count() <= SITE_MAX).then(|| host.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_is_a_public_name_and_nothing_else() {
        let site = |address: &str| site_of(address);
        assert_eq!(site("https://www.Example.com/a/b?q=1#x").as_deref(), Some("example.com"));
        assert_eq!(site("http://news.example.co.uk:8080").as_deref(), Some("news.example.co.uk"));
        assert_eq!(site("https://пример.рф/страница").as_deref(), Some("пример.рф"));
        assert_eq!(site("https://good.example@evil.example/x").as_deref(), Some("evil.example"), "the real host");
        for not in [
            "",
            "example.com",
            "file:///srv/notes.txt",
            "http://192.168.1.4/admin",
            "http://[fe80::1]/",
            "http://localhost:3000/a",
            "http://nas.local/films",
            "https://printer.lan",
            "https://intranet",
            "ftp://example.com",
            "https://exa mple.com",
            "javascript:alert(1)",
        ] {
            assert_eq!(site(not), None, "{not}");
        }
        assert_eq!(site(&format!("https://{}.example.com", "a".repeat(60))), None, "a machine's name");
    }

    #[test]
    fn goes_as_a_kind_and_what_a_person_may_read() {
        let json = |doing: &Doing| serde_json::to_value(doing).unwrap();
        assert_eq!(
            json(&Doing::page("https://example.com/a")),
            serde_json::json!({"kind": "fetch", "site": "example.com"})
        );
        assert_eq!(json(&Doing::page("http://10.0.0.1/")), serde_json::json!({"kind": "fetch"}));
        assert_eq!(json(&Doing::at(Some(" Notion "))), serde_json::json!({"kind": "connection", "name": "Notion"}));
        assert_eq!(json(&Doing::at(Some(" "))), serde_json::json!({"kind": "other"}));
        // A kind made after this version is read as one with no word.
        let later: Doing = serde_json::from_value(serde_json::json!({"kind": "dream", "deep": true})).unwrap();
        assert_eq!(later, Doing::default());
    }
}
