//! What the built-in agent may do (docs/plans/one-interface.md, stage 10, item 3; board `SetAgent`, «Что ему можно»):
//! «Открывать сайты», «Выполнять команды в своей машине», «Отправлять сообщения и покупать», «Заходить в домашнюю
//! сеть», each «Разрешать», «Спрашивать» or «Никогда». A setting of its own (`own_agent_rights`): the service's own
//! setting is written by its supervisor too, and the person's choice must never be written over by it.
//!
//! Who applies what:
//! - the proxy (proxy.rs), at every connection the machine opens: the sites and the home network. «Спрашивать» lets
//!   through the hosts the person allowed (`hosts`) and notes the others as asked, for the panel to show. This computer
//!   itself, loopback and link-local stay refused whatever is chosen;
//! - Hermes's approvals, which stay `manual` in its managed settings (config.rs), so every command Hermes counts as
//!   dangerous comes to DuoWave: with commands or sending «Никогда» DuoWave refuses it by itself, with both
//!   «Разрешать» it allows it, else the person is asked as before (crates/duowave-apps/src/mcp/agent_link.rs);
//! - the task's note tells the agent what it may not do, so it does not try (agent_link.rs, `OwnRules::note`).
//!
//! The defaults are today's behaviour exactly: sites allowed, commands and sending asked, the home network refused.
//!
//! A box without approvals (the light box, boxes.rs; docs/plans/own-agent/light-box-build.md, D1) works by commands
//! only: for it the commands right reads «Разрешать» whatever is stored (the stored one stays for Hermes), and its
//! tasks' note adds the box's own words.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::boxes::BoxKind;
use crate::core::settings::{SettingDefinition, SettingScope};
use crate::mcp::agent_link::OwnRules;
use crate::platform::http::ApiError;
use crate::settings::SettingsService;

pub const OWN_AGENT_RIGHTS: SettingDefinition<Rights> = SettingDefinition {
    key: "own_agent_rights",
    scope: SettingScope::Global,
    description: "Что можно встроенному агенту",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// The most hosts the person may allow while asking.
const HOSTS_MAX: usize = 200;

/// One right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Right {
    Allow,
    Ask,
    Never,
}

impl Right {
    pub fn parse(text: &str) -> Option<Right> {
        match text {
            "allow" => Some(Right::Allow),
            "ask" => Some(Right::Ask),
            "never" => Some(Right::Never),
            _ => None,
        }
    }
}

fn allow() -> Right {
    Right::Allow
}

fn ask() -> Right {
    Right::Ask
}

fn never() -> Right {
    Right::Never
}

/// The four rights, and the hosts the person allowed while sites or the home network ask. A right not stored reads as
/// its default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rights {
    #[serde(default = "allow")]
    pub sites: Right,
    #[serde(default = "ask")]
    pub commands: Right,
    #[serde(default = "ask")]
    pub purchases: Right,
    #[serde(default = "never")]
    pub home_network: Right,
    /// `example.com` (its subdomains too) or an address.
    #[serde(default)]
    pub hosts: Vec<String>,
}

impl Default for Rights {
    fn default() -> Self {
        Rights {
            sites: Right::Allow,
            commands: Right::Ask,
            purchases: Right::Ask,
            home_network: Right::Never,
            hosts: Vec::new(),
        }
    }
}

/// The rights as stored now.
pub fn read(settings: &SettingsService) -> Rights {
    settings.get(&OWN_AGENT_RIGHTS, None).unwrap_or_default()
}

/// A host as the person allows it: a name or an address, lower case, without a scheme, a path or a port.
pub fn host_of(given: &str) -> Option<String> {
    let mut host = given.trim().to_ascii_lowercase();
    if let Some((_, rest)) = host.split_once("://") {
        host = rest.to_string();
    }
    let host = host.split(['/', '?', '#']).next().unwrap_or_default();
    let host = match host.strip_prefix('[') {
        Some(inner) => inner.split(']').next().unwrap_or_default().to_string(),
        None => match host.rsplit_once(':') {
            // `name:port`, never an IPv6 address.
            Some((name, port)) if !name.contains(':') && port.bytes().all(|b| b.is_ascii_digit()) => name.to_string(),
            _ => host.to_string(),
        },
    };
    let host = host.trim_end_matches('.').to_string();
    if host.parse::<std::net::IpAddr>().is_ok() {
        return Some(host);
    }
    let name = !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                && !label.starts_with('-')
                && !label.ends_with('-')
        });
    name.then_some(host)
}

/// Whether the person allowed this host: the same, or a subdomain of an allowed name.
pub fn allowed(hosts: &[String], host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    hosts.iter().any(|allowed| host == *allowed || host.ends_with(&format!(".{allowed}")))
}

/// A part of the rights from the panel (`PUT /api/v1/own-agent/rights`) over the ones stored: what it does not name
/// stays. `hosts` replaces the list whole.
pub fn changed(mut rights: Rights, body: &Value) -> Result<Rights, ApiError> {
    let Some(given) = body.as_object() else {
        return Err(ApiError::bad_request(crate::tr!("Нужен объект с правами агента.")));
    };
    for (field, right) in [
        ("sites", &mut rights.sites),
        ("commands", &mut rights.commands),
        ("purchases", &mut rights.purchases),
        ("homeNetwork", &mut rights.home_network),
    ] {
        let Some(value) = given.get(field) else { continue };
        *right = value
            .as_str()
            .and_then(Right::parse)
            .ok_or_else(|| ApiError::bad_request(crate::tr!("{field}: allow, ask или never.", field = field)))?;
    }
    if let Some(hosts) = given.get("hosts") {
        let list =
            hosts.as_array().ok_or_else(|| ApiError::bad_request(crate::tr!("hosts: список адресов сайтов.")))?;
        let mut kept: Vec<String> = Vec::new();
        for host in list {
            let host = host.as_str().and_then(host_of).ok_or_else(|| {
                ApiError::bad_request(crate::tr!(
                    "Не похоже на адрес сайта: {host}",
                    host = host.as_str().unwrap_or_default()
                ))
            })?;
            if !kept.contains(&host) {
                kept.push(host);
            }
        }
        if kept.len() > HOSTS_MAX {
            return Err(ApiError::bad_request(crate::tr!("Не больше {max} сайтов.", max = HOSTS_MAX)));
        }
        rights.hosts = kept;
    }
    Ok(rights)
}

/// The rights as the chosen box applies them: commands allowed for a box without approvals.
pub fn effective(mut rights: Rights, kind: &BoxKind) -> Rights {
    if !kind.approvals {
        rights.commands = Right::Allow;
    }
    rights
}

/// Hermes's approval answered without the person: refused while commands or sending are «Никогда», allowed while both
/// are «Разрешать»; else the person is asked, as before the rights.
pub fn approval_by(rights: &Rights) -> Option<bool> {
    if rights.commands == Right::Never || rights.purchases == Right::Never {
        Some(false)
    } else if rights.commands == Right::Allow && rights.purchases == Right::Allow {
        Some(true)
    } else {
        None
    }
}

/// The right to send and buy as the task line says it (agent_link.rs, `ask_first`): allowed, closed, or asked first.
/// The line has one sentence for such steps, so «Никогда» is never «ask first» and «never» at once (the re-check of
/// 11.12, N37: both stood in work 381's note, and the agent took the task for one it may not do at all).
pub fn sending_by(rights: &Rights) -> Option<bool> {
    match rights.purchases {
        Right::Allow => Some(true),
        Right::Never => Some(false),
        Right::Ask => None,
    }
}

/// The words the task's note adds for the agent, in English as the rest of the note: only what differs from the
/// defaults, so a person who never chose has the note as before. Sending and buying are the task line's own sentence
/// (`sending_by`).
pub fn note_by(rights: &Rights) -> Option<String> {
    let mut said = Vec::new();
    match rights.sites {
        Right::Never => said.push("Web sites are closed to you: the person turned them off."),
        Right::Ask => said.push(
            "Only the web sites the person allowed open for you. For another one, ask the person to allow it in \
             DuoWave and wait.",
        ),
        Right::Allow => {}
    }
    if rights.commands == Right::Never {
        said.push("Do not run commands in your terminal: the person does not allow it.");
    }
    match rights.home_network {
        Right::Allow => said.push("You may reach devices of the home network, never this computer."),
        Right::Ask => said.push("Of the home network, only the addresses the person allowed open for you."),
        Right::Never => {}
    }
    (!said.is_empty()).then(|| said.join(" "))
}

/// What every box's agent is told of its machine (the hand check of 12.12: the agent ran a Hetzner app's server in its
/// machine at 127.0.0.1:8787 and called it ready; the person's browser could not reach it).
pub const IN_MACHINE: &str = "You work in a machine of your own: what you run there — a server, a page at localhost — \
the person cannot open from their computer or phone. Say so when it matters, and offer to make it in DuoWave.";

/// The note's words for a box: what its rights differ in, the machine it works in, then the box's own.
pub fn note_for(rights: &Rights, kind: &BoxKind) -> Option<String> {
    let said: Vec<String> = note_by(&effective(rights.clone(), kind))
        .into_iter()
        .chain(Some(IN_MACHINE.to_string()))
        .chain(Some(kind.note.to_string()))
        .filter(|words| !words.is_empty())
        .collect();
    (!said.is_empty()).then(|| said.join(" "))
}

/// The rights as the built-in agent's connection reads them (agent_link.rs): from the settings at each question and
/// each task, with the box chosen then.
pub struct StoredRules(pub Arc<SettingsService>);

impl OwnRules for StoredRules {
    fn approval(&self) -> Option<bool> {
        approval_by(&effective(read(&self.0), super::boxes::chosen(&self.0)))
    }

    fn sending(&self) -> Option<bool> {
        sending_by(&read(&self.0))
    }

    fn note(&self) -> Option<String> {
        note_for(&read(&self.0), super::boxes::chosen(&self.0))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::core::events::EventBus;
    use crate::storage::Db;

    #[test]
    fn the_defaults_are_todays_and_nothing_stored_reads_as_them() {
        let settings = SettingsService::new(Arc::new(Db::memory()), EventBus::new());
        let rights = read(&settings);
        assert_eq!(rights, Rights::default());
        assert_eq!(
            serde_json::to_value(&rights).unwrap(),
            json!({ "sites": "allow", "commands": "ask", "purchases": "ask", "homeNetwork": "never", "hosts": [] })
        );
        // Nothing changes for a person who never chose: the person is asked, and the note says nothing more.
        assert_eq!((approval_by(&rights), note_by(&rights)), (None, None));
        // A part stored by hand, or by a newer gateway: the rest reads as its default.
        let partial: Rights = serde_json::from_value(json!({ "sites": "never" })).unwrap();
        assert_eq!(partial, Rights { sites: Right::Never, ..Rights::default() });
    }

    #[test]
    fn a_part_from_the_panel_changes_only_what_it_names() {
        let changed_once = changed(Rights::default(), &json!({ "homeNetwork": "ask" })).unwrap();
        assert_eq!(changed_once, Rights { home_network: Right::Ask, ..Rights::default() });
        let both = changed(
            changed_once.clone(),
            &json!({ "commands": "allow", "hosts": ["https://Example.com/page", "example.com", "192.168.1.20", "nas.local:5000"] }),
        )
        .unwrap();
        assert_eq!(both.commands, Right::Allow);
        assert_eq!(both.home_network, Right::Ask, "kept");
        assert_eq!(both.hosts, ["example.com", "192.168.1.20", "nas.local"]);
        for wrong in [
            json!({ "sites": "maybe" }),
            json!({ "sites": 1 }),
            json!({ "hosts": "example.com" }),
            json!({ "hosts": ["exa mple.com"] }),
            json!({ "hosts": ["-bad.com"] }),
            json!([]),
        ] {
            assert_eq!(changed(Rights::default(), &wrong).unwrap_err().status.as_u16(), 400, "{wrong}");
        }
        let many: Vec<String> = (0..=HOSTS_MAX).map(|at| format!("site{at}.example")).collect();
        assert!(changed(Rights::default(), &json!({ "hosts": many })).is_err());
    }

    #[test]
    fn a_host_is_allowed_with_its_subdomains_and_an_address_as_it_is() {
        let hosts = vec!["example.com".to_string(), "10.0.0.5".to_string(), "::1".to_string()];
        assert!(
            allowed(&hosts, "example.com") && allowed(&hosts, "api.example.com.") && allowed(&hosts, "EXAMPLE.com")
        );
        assert!(!allowed(&hosts, "badexample.com") && !allowed(&hosts, "example.com.evil.org"));
        assert!(allowed(&hosts, "10.0.0.5") && !allowed(&hosts, "10.0.0.50"));
        assert_eq!(host_of("[::1]:8080"), Some("::1".into()));
        assert_eq!(host_of("http://[2606:4700::1]/"), Some("2606:4700::1".into()));
        assert_eq!(host_of("2606:4700::1"), Some("2606:4700::1".into()));
        assert_eq!(host_of(""), None);
    }

    #[test]
    fn approvals_are_answered_by_the_rights_and_the_note_says_what_differs() {
        let with = |commands, purchases| Rights { commands, purchases, ..Rights::default() };
        assert_eq!(approval_by(&with(Right::Allow, Right::Allow)), Some(true));
        assert_eq!(approval_by(&with(Right::Allow, Right::Ask)), None);
        assert_eq!(approval_by(&with(Right::Never, Right::Allow)), Some(false));
        assert_eq!(approval_by(&with(Right::Ask, Right::Never)), Some(false));
        let note = note_by(&Rights { sites: Right::Never, purchases: Right::Never, ..Rights::default() }).unwrap();
        assert!(note.contains("Web sites are closed") && !note.contains("buy"), "sending is the line's own: {note}");
        // The re-check of 11.12, N37: sending and buying are one decision of the task line, never two sentences.
        let sending = |purchases| sending_by(&Rights { purchases, ..Rights::default() });
        assert_eq!(
            (sending(Right::Allow), sending(Right::Ask), sending(Right::Never)),
            (Some(true), None, Some(false))
        );
        assert!(note_by(&Rights { home_network: Right::Allow, ..Rights::default() })
            .unwrap()
            .contains("never this computer"));
    }

    #[test]
    fn the_light_box_runs_commands_whatever_is_stored_and_its_note_says_how_to_install() {
        use super::super::boxes::{HERMES, LIGHT};
        let stored = Rights { commands: Right::Never, ..Rights::default() };
        assert_eq!(effective(stored.clone(), &HERMES), stored, "Hermes keeps the stored right");
        assert_eq!(effective(stored.clone(), &LIGHT).commands, Right::Allow);
        assert_eq!(note_for(&Rights::default(), &HERMES).as_deref(), Some(IN_MACHINE), "only its machine by default");
        let hermes = note_for(&stored, &HERMES).unwrap();
        assert!(hermes.contains("Do not run commands"), "{hermes}");
        let light = note_for(&stored, &LIGHT).unwrap();
        assert!(!light.contains("Do not run commands") && light.contains("~/.local"), "{light}");
        let sites = note_for(&Rights { sites: Right::Never, ..Rights::default() }, &LIGHT).unwrap();
        assert!(sites.starts_with("Web sites are closed") && sites.contains("apt-get"), "{sites}");
    }
}
