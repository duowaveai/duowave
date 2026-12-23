//! The person's own address at a service: many give each customer one (Databricks, Snowflake, BambooHR), and some
//! servers the person runs (n8n, Metabase). A card asks for it (`connection.address`, docs/plans/connections.md, «The
//! seventh wave») and has `{ADDRESS}` in its `url` where it goes.
//!
//! What people paste is rarely the bare address: a page of the service from the browser, the company's name alone, the
//! server's whole address from the service's settings. `OwnAddress::read` takes all of them. A card of a service with
//! hosts of its own names their endings, and nothing else is taken: a sign-in goes only where the card says.

use serde::{Deserialize, Serialize};

use crate::utils::net::is_local;

/// Where the person's address goes in a card's `url`: `{ADDRESS}/api/2.0/mcp/sql`, with its scheme and host.
pub const ADDRESS: &str = "{ADDRESS}";

/// The longest address read, and a card's limits for its words about it.
const MAX_ADDRESS: usize = 2000;
const MAX_TITLE: usize = 120;
const MAX_PLACEHOLDER: usize = 200;
const MAX_HINT: usize = 300;
const MAX_HOSTS: usize = 12;

/// What a card asks about the person's address.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OwnAddress {
    /// The field's name: «Адрес вашего Databricks».
    pub title: String,
    /// An example, in the empty field and in what the hub says of a wrong one.
    pub placeholder: String,
    /// Where the person finds it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// The endings its host may have (`.azuredatabricks.net`). None: any host, a server the person runs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<String>,
    /// How the path begins where the whole address is the person's (the card's `url` is `{ADDRESS}` alone).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// Its words in another language.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AddressTexts {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// What is wrong with an address, for the words people read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressProblem {
    Empty,
    /// Not an address at all.
    Unreadable,
    /// An address of another site than the service's.
    OtherHost,
    /// The service's, with no path to the server where the whole address is asked.
    NoPath,
}

/// A card's text with the person's address in it; None while it is not known.
pub fn with_address(text: &str, address: Option<&str>) -> Option<String> {
    if !text.contains(ADDRESS) {
        return Some(text.to_string());
    }
    Some(text.replace(ADDRESS, address.filter(|address| !address.is_empty())?))
}

impl OwnAddress {
    /// Whether the card holds together: `url` begins with `{ADDRESS}`, so nothing a person types goes to another
    /// server, and its words and endings are in order.
    pub fn check(&self, url: &str) -> Result<(), String> {
        let tail = url.strip_prefix(ADDRESS).ok_or("connection.address: the url begins with {ADDRESS}")?;
        if tail.contains(['{', '}']) || !(tail.is_empty() || tail.starts_with('/')) {
            return Err("connection.address: a path follows {ADDRESS}".into());
        }
        let line = |text: &str, max: usize| {
            !text.trim().is_empty() && text.chars().count() <= max && !text.chars().any(char::is_control)
        };
        if !line(&self.title, MAX_TITLE) {
            return Err("connection.address.title".into());
        }
        if !line(&self.placeholder, MAX_PLACEHOLDER) {
            return Err("connection.address.placeholder".into());
        }
        if self.hint.as_deref().is_some_and(|hint| !line(hint, MAX_HINT)) {
            return Err("connection.address.hint".into());
        }
        if self.hosts.len() > MAX_HOSTS || !self.hosts.iter().all(|ending| host_ending(ending)) {
            return Err("connection.address.hosts".into());
        }
        // The whole address from a person, of any host, would be «Свой сервер».
        let whole = tail.is_empty();
        if whole && self.hosts.is_empty() {
            return Err("connection.address: a whole address needs hosts".into());
        }
        if self.path.as_deref().is_some_and(|path| !whole || !path.starts_with('/')) {
            return Err("connection.address.path".into());
        }
        // What the card shows as an example is taken.
        self.read(&self.placeholder, url)
            .map(|_| ())
            .map_err(|_| "connection.address.placeholder: not an address it takes".into())
    }

    /// The address as `{ADDRESS}` of `url` takes it, from what the person typed or pasted: `https://host[:port]`, with
    /// what stands before the card's own path when the server is in a folder.
    pub fn read(&self, given: &str, url: &str) -> Result<String, AddressProblem> {
        let given = given.trim();
        if given.is_empty() {
            return Err(AddressProblem::Empty);
        }
        if given.len() > MAX_ADDRESS || given.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return Err(AddressProblem::Unreadable);
        }
        let tail = url.strip_prefix(ADDRESS).unwrap_or_default();
        // The company's name or the account's number alone (`acme`, `1234567_SB1`): the service's ending goes after
        // it. Read before the address: a bare number is an IP address to a URL.
        if let ([ending], true) = (self.hosts.as_slice(), !tail.is_empty() && bare_name(given)) {
            return Ok(format!("https://{}{ending}", given.to_ascii_lowercase().replace('_', "-")));
        }
        let read = |text: &str| url::Url::parse(text).map_err(|_| AddressProblem::Unreadable);
        let mut parsed = read(&if given.contains("://") { given.to_string() } else { format!("https://{given}") })?;
        // Typed as the browser's bar shows it: a server at home (`192.168.1.20:5678`, `nas.local`) has no certificate.
        if !given.contains("://") && parsed.host_str().is_some_and(is_local) {
            parsed = read(&format!("http://{given}"))?;
        }
        let signed = !parsed.username().is_empty() || parsed.password().is_some();
        if !matches!(parsed.scheme(), "http" | "https") || signed {
            return Err(AddressProblem::Unreadable);
        }
        let host = parsed.host_str().ok_or(AddressProblem::Unreadable)?.trim_end_matches('.').to_string();
        if !self.hosts.is_empty() {
            if !self.hosts.iter().any(|ending| host.len() > ending.len() && host.ends_with(ending.as_str())) {
                return Err(AddressProblem::OtherHost);
            }
            // The service's own hosts: over https, on its usual port.
            let _ = parsed.set_scheme("https");
            let _ = parsed.set_port(None);
        }
        let _ = parsed.set_host(Some(&host));
        let path = parsed.path().trim_end_matches('/');
        let folder = if tail.is_empty() {
            if path.is_empty() || !path.starts_with(self.path.as_deref().unwrap_or("/")) {
                return Err(AddressProblem::NoPath);
            }
            path
        } else {
            // The server's whole address, as its settings show it: what stands before the card's own path. A page
            // copied from the browser: only its site.
            path.strip_suffix(tail.split('?').next().unwrap_or(tail).trim_end_matches('/')).unwrap_or_default()
        };
        Ok(format!("{}{folder}", parsed.origin().ascii_serialization()))
    }
}

/// `.azuredatabricks.net`: a dot, then a host of two parts or more.
fn host_ending(ending: &str) -> bool {
    let Some(host) = ending.strip_prefix('.') else { return false };
    let label = |label: &str| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    };
    ending.len() <= 100 && host.contains('.') && host.split('.').all(label)
}

/// One part of a host as people know it: `acme`, `1234567_SB1`.
fn bare_name(text: &str) -> bool {
    let edge = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    text.len() <= 63
        && edge(text.chars().next())
        && edge(text.chars().last())
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(hosts: &[&str]) -> OwnAddress {
        OwnAddress {
            title: "Адрес".into(),
            placeholder: match hosts.first() {
                Some(ending) => format!("company{ending}"),
                None => "https://n8n.example.com".into(),
            },
            hosts: hosts.iter().map(|host| host.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn takes_a_page_of_the_service_its_host_and_its_whole_address() {
        let url = "{ADDRESS}/api/2.0/mcp/sql";
        let databricks = asked(&[".cloud.databricks.com", ".azuredatabricks.net"]);
        databricks.check(url).unwrap();
        for given in [
            "acme.cloud.databricks.com",
            "  https://acme.cloud.databricks.com/  ",
            "https://acme.cloud.databricks.com/browse/folders/1?o=42#notebook/7",
            "https://acme.cloud.databricks.com/api/2.0/mcp/sql",
            "http://ACME.cloud.databricks.com.:8443/login",
        ] {
            assert_eq!(databricks.read(given, url).as_deref(), Ok("https://acme.cloud.databricks.com"), "{given}");
        }
        assert_eq!(
            databricks.read("adb-12.3.azuredatabricks.net", url).as_deref(),
            Ok("https://adb-12.3.azuredatabricks.net")
        );
    }

    #[test]
    fn a_name_alone_gets_the_services_only_ending() {
        let bamboo = asked(&[".bamboohr.com"]);
        assert_eq!(bamboo.read("Acme", "{ADDRESS}/mcp").as_deref(), Ok("https://acme.bamboohr.com"));
        // An account's number is no IP address, and a sandbox's «_» is a «-» in its host.
        let netsuite = asked(&[".suitetalk.api.netsuite.com"]);
        let read = |given| netsuite.read(given, "{ADDRESS}/services/mcp");
        assert_eq!(read("1234567").as_deref(), Ok("https://1234567.suitetalk.api.netsuite.com"));
        assert_eq!(read("1234567_SB1").as_deref(), Ok("https://1234567-sb1.suitetalk.api.netsuite.com"));
        // With two endings a name says nothing.
        let two = asked(&[".cloud.databricks.com", ".azuredatabricks.net"]);
        assert_eq!(two.read("acme", "{ADDRESS}/mcp"), Err(AddressProblem::OtherHost));
    }

    #[test]
    fn a_server_the_person_runs_may_be_at_home_and_in_a_folder() {
        let url = "{ADDRESS}/mcp-server/http";
        let own = asked(&[]);
        own.check(url).unwrap();
        assert_eq!(own.read("http://192.168.1.5:5678", url).as_deref(), Ok("http://192.168.1.5:5678"));
        assert_eq!(own.read("n8n.example.com/home/workflows", url).as_deref(), Ok("https://n8n.example.com"));
        assert_eq!(
            own.read("https://example.com/n8n/mcp-server/http/", url).as_deref(),
            Ok("https://example.com/n8n"),
            "the address its settings show"
        );
        assert_eq!(own.read("http://[fd00::5]:3000/", url).as_deref(), Ok("http://[fd00::5]:3000"));
        // As the browser's bar shows it, without the scheme.
        for home in ["192.168.1.20:5678", "nas.local:5678", "localhost:3000", "10.0.0.7", "[fd00::5]:3000"] {
            assert_eq!(own.read(home, url).as_deref(), Ok(format!("http://{home}").as_str()), "{home}");
        }
        assert_eq!(own.read("https://192.168.1.20:5678", url).as_deref(), Ok("https://192.168.1.20:5678"));
        assert_eq!(own.read("n8n.example.com:8443", url).as_deref(), Ok("https://n8n.example.com:8443"));
    }

    #[test]
    fn refuses_another_site_and_what_is_no_address() {
        let bamboo = asked(&[".bamboohr.com"]);
        let read = |given: &str| bamboo.read(given, "{ADDRESS}/mcp");
        assert_eq!(read(" "), Err(AddressProblem::Empty));
        for given in [
            "https://acme.bamboohr.com.evil.example",
            "https://bamboohr.com",
            "https://evil.example/acme.bamboohr.com",
            "https://evilbamboohr.com",
        ] {
            assert_eq!(read(given), Err(AddressProblem::OtherHost), "{given}");
        }
        for given in
            ["my company", "ftp://acme.bamboohr.com", "https://user:pass@acme.bamboohr.com", "https://", "a\nb"]
        {
            assert_eq!(read(given), Err(AddressProblem::Unreadable), "{given}");
        }
        assert_eq!(read("https://acme.bamboohr.com@evil.example"), Err(AddressProblem::Unreadable));
    }

    #[test]
    fn takes_a_whole_address_with_its_path() {
        let snowflake = OwnAddress {
            title: "Адрес".into(),
            placeholder:
                "https://org-account.snowflakecomputing.com/api/v2/databases/SALES/schemas/PUBLIC/mcp-servers/HELPER"
                    .into(),
            hosts: vec![".snowflakecomputing.com".into()],
            path: Some("/api/v2/databases/".into()),
            ..Default::default()
        };
        snowflake.check(ADDRESS).unwrap();
        assert_eq!(snowflake.read(&snowflake.placeholder, ADDRESS).as_deref(), Ok(snowflake.placeholder.as_str()));
        assert_eq!(snowflake.read("org-account.snowflakecomputing.com", ADDRESS), Err(AddressProblem::NoPath));
        assert_eq!(snowflake.read("https://org.snowflakecomputing.com/console", ADDRESS), Err(AddressProblem::NoPath));
        assert_eq!(snowflake.read("org-account", ADDRESS), Err(AddressProblem::OtherHost));
    }

    #[test]
    fn a_card_sends_the_address_nowhere_else() {
        let own = asked(&[]);
        for url in ["https://evil.example/{ADDRESS}", "{ADDRESS}.evil.example/mcp", "{ADDRESS}/{ADDRESS}", "{ADDRESS}"]
        {
            assert!(own.check(url).is_err(), "{url}");
        }
        for ending in ["bamboohr.com", ".com", ".Bamboohr.com", ".-x.com", "."] {
            assert!(asked(&[ending]).check("{ADDRESS}/mcp").is_err(), "{ending}");
        }
        let nameless = OwnAddress { title: " ".into(), ..asked(&[]) };
        assert!(nameless.check("{ADDRESS}/mcp").is_err());
        let wrong_example = OwnAddress { placeholder: "company.example".into(), ..asked(&[".bamboohr.com"]) };
        assert!(wrong_example.check("{ADDRESS}/mcp").is_err());
        let path = OwnAddress { path: Some("/api".into()), ..asked(&[".bamboohr.com"]) };
        assert!(path.check("{ADDRESS}/mcp").is_err(), "a path only where the whole address is asked");
    }

    #[test]
    fn puts_the_address_into_the_cards_text() {
        assert_eq!(with_address("{ADDRESS}/mcp", Some("https://a.example")).as_deref(), Some("https://a.example/mcp"));
        assert_eq!(with_address("{ADDRESS}/mcp", None), None);
        assert_eq!(with_address("https://mcp.linear.app/mcp", None).as_deref(), Some("https://mcp.linear.app/mcp"));
    }
}
