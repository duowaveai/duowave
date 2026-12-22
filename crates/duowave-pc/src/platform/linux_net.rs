//! The Linux firewall as it matters to a computer on the home network (owner 19.12): Linux asks no program about the
//! local network the way macOS does, so what keeps a speaker, a phone or a hub away is a firewall turned on — ufw
//! (Ubuntu, Mint) or firewalld (Fedora, openSUSE) — with this gateway's ports closed. mDNS, the way devices are found,
//! comes back on UDP 5353 and is closed the same way.
//!
//! - `look()`: which firewall runs and whether this gateway's ports and mDNS are let in. firewalld answers a plain
//!   user (`firewall-cmd --query-…`). ufw tells its rules only to root, so for ufw the answer is its own files (turned on,
//!   incoming dropped by default) and this gateway's mark of the ports it opened before. None off Linux, or with no
//!   firewall on.
//! - `allow()`: the ports and mDNS let in from the home networks only (10/8, 172.16/12, 192.168/16): one system
//!   password window (pkexec), only when the person presses the button. Other networks stay closed.
//!
//! The ports are the gateway's HTTP port and the link port beside it, told by the gateway when it binds them.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// The home networks the allowance is for: a café's network stays closed.
const HOME_NETWORKS: [&str; 3] = ["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16"];

/// mDNS' port, where devices answer «who is there».
const MDNS_PORT: u16 = 5353;

/// How long one firewall command may take; pkexec waits for the person, so the allowance has longer.
const LOOK_WAIT: Duration = Duration::from_secs(5);
const ALLOW_WAIT: Duration = Duration::from_secs(180);

/// The mark of the ports this gateway let in through ufw, in the state folder.
const MARK_FILE: &str = "linux-firewall-open";

static PORTS: Mutex<Vec<u16>> = Mutex::new(Vec::new());
static MARK_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Which firewall runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ufw,
    Firewalld,
}

/// What the firewall says about this gateway.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinuxFirewall {
    pub kind: Kind,
    /// This gateway's ports and mDNS are let in.
    pub open: bool,
}

/// A port this gateway listens on, told when it is bound.
pub fn listening(port: u16) {
    if port == 0 {
        return;
    }
    let mut ports = PORTS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if !ports.contains(&port) {
        ports.push(port);
        ports.sort_unstable();
    }
}

/// Where the ufw mark is kept: the gateway's state folder; none keeps no mark.
pub fn set_mark_dir(dir: Option<&Path>) {
    if let Some(dir) = dir {
        let _ = MARK_DIR.set(dir.to_path_buf());
    }
}

fn ports() -> Vec<u16> {
    PORTS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
}

/// The look, on Linux; None elsewhere, with no firewall on, or before the gateway told its ports.
pub async fn look() -> Option<LinuxFirewall> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let ports = ports();
    if ports.is_empty() {
        return None;
    }
    if firewalld_running().await {
        let mut open = run("firewall-cmd", &["--query-service=mdns"]).await.is_ok();
        for port in &ports {
            if !open {
                break;
            }
            let rule = rich_rule(HOME_NETWORKS[2], *port, "tcp");
            let by_rule = run("firewall-cmd", &[&format!("--query-rich-rule={rule}")]).await.is_ok();
            open = by_rule || run("firewall-cmd", &[&format!("--query-port={port}/tcp")]).await.is_ok();
        }
        return Some(LinuxFirewall { kind: Kind::Firewalld, open });
    }
    let conf = std::fs::read_to_string("/etc/ufw/ufw.conf").unwrap_or_default();
    let defaults = std::fs::read_to_string("/etc/default/ufw").unwrap_or_default();
    if !ufw_closed(&conf, &defaults) {
        return None;
    }
    let marked = MARK_DIR.get().and_then(|dir| std::fs::read_to_string(dir.join(MARK_FILE)).ok()).unwrap_or_default();
    Some(LinuxFirewall { kind: Kind::Ufw, open: marked_open(&marked, &ports) })
}

/// The ports and mDNS let in from the home networks: one pkexec window. Err when the person declined it, there is no
/// firewall to open, or the command failed.
pub async fn allow() -> Result<(), String> {
    let Some(firewall) = look().await else {
        return Err(crate::tr!(services::linux_firewall_none));
    };
    let ports = ports();
    let script = match firewall.kind {
        Kind::Firewalld => firewalld_script(&ports),
        Kind::Ufw => ufw_script(&ports),
    };
    let output =
        tokio::time::timeout(ALLOW_WAIT, tokio::process::Command::new("pkexec").args(["sh", "-c", &script]).output())
            .await
            .map_err(|_| crate::tr!(services::linux_firewall_declined))?
            .map_err(|error| crate::tr!(services::linux_firewall_no_pkexec, error = error))?;
    match output.status.code() {
        Some(0) => {}
        // pkexec: 126 — the person closed the window, 127 — not allowed.
        Some(126 | 127) => return Err(crate::tr!(services::linux_firewall_declined)),
        _ => {
            let said = String::from_utf8_lossy(&output.stderr);
            let said = said.trim().chars().take(300).collect::<String>();
            return Err(crate::tr!(services::linux_firewall_failed, said = said));
        }
    }
    if firewall.kind == Kind::Ufw {
        if let Some(dir) = MARK_DIR.get() {
            let line = ports.iter().map(u16::to_string).collect::<Vec<_>>().join(" ");
            if let Err(error) = std::fs::write(dir.join(MARK_FILE), line) {
                tracing::warn!("linux firewall: the mark was not written: {error}");
            }
        }
    }
    tracing::info!("linux firewall: {:?} let the ports {ports:?} and mDNS in from the home networks", firewall.kind);
    Ok(())
}

async fn firewalld_running() -> bool {
    run("firewall-cmd", &["--state"]).await.is_ok_and(|said| said.trim() == "running")
}

/// A command's output when it ended well.
async fn run(program: &str, args: &[&str]) -> Result<String, ()> {
    let output = tokio::time::timeout(LOOK_WAIT, crate::utils::process::quiet(program).args(args).output()).await;
    match output {
        Ok(Ok(output)) if output.status.success() => Ok(String::from_utf8_lossy(&output.stdout).into_owned()),
        _ => Err(()),
    }
}

/// ufw is on and drops (or rejects) what comes in by default.
fn ufw_closed(conf: &str, defaults: &str) -> bool {
    let on = value(conf, "ENABLED").is_some_and(|enabled| enabled.eq_ignore_ascii_case("yes"));
    let input = value(defaults, "DEFAULT_INPUT_POLICY").unwrap_or_default();
    on && (input.eq_ignore_ascii_case("DROP") || input.eq_ignore_ascii_case("REJECT"))
}

/// `KEY=value` or `KEY="value"` of a shell-like file.
fn value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (name, value) = line.trim().split_once('=')?;
        (name.trim() == key).then(|| value.trim().trim_matches('"').to_string())
    })
}

/// Every port of now is in the mark of the ports opened before.
fn marked_open(mark: &str, ports: &[u16]) -> bool {
    let marked: Vec<u16> = mark.split_whitespace().filter_map(|port| port.parse().ok()).collect();
    !ports.is_empty() && ports.iter().all(|port| marked.contains(port))
}

fn rich_rule(network: &str, port: u16, protocol: &str) -> String {
    format!("rule family=ipv4 source address={network} port port={port} protocol={protocol} accept")
}

fn firewalld_script(ports: &[u16]) -> String {
    let mut rules = Vec::new();
    for network in HOME_NETWORKS {
        for port in ports {
            rules.push(format!("--add-rich-rule='{}'", rich_rule(network, *port, "tcp")));
        }
    }
    format!("firewall-cmd --permanent --add-service=mdns {rules} && firewall-cmd --reload", rules = rules.join(" "))
}

fn ufw_script(ports: &[u16]) -> String {
    let mut lines = Vec::new();
    for network in HOME_NETWORKS {
        for port in ports {
            lines.push(format!("ufw allow from {network} to any port {port} proto tcp comment DuoWave"));
        }
        lines.push(format!("ufw allow from {network} to any port {MDNS_PORT} proto udp comment DuoWave"));
    }
    lines.join(" && ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ufw_is_closed_when_on_and_dropping() {
        let on = "# comment\nENABLED=yes\nLOGLEVEL=low\n";
        assert!(ufw_closed(on, "DEFAULT_INPUT_POLICY=\"DROP\"\n"));
        assert!(ufw_closed(on, "DEFAULT_INPUT_POLICY=\"REJECT\""));
        assert!(!ufw_closed(on, "DEFAULT_INPUT_POLICY=\"ACCEPT\""));
        assert!(!ufw_closed("ENABLED=no\n", "DEFAULT_INPUT_POLICY=\"DROP\""));
        assert!(!ufw_closed("", ""));
    }

    #[test]
    fn the_mark_covers_every_port_of_now() {
        assert!(marked_open("7780 7781", &[7780, 7781]));
        assert!(!marked_open("7780", &[7780, 7781]), "the link port came later");
        assert!(!marked_open("", &[7780]));
        assert!(!marked_open("7780", &[]));
    }

    #[test]
    fn the_allowance_is_for_home_networks_only() {
        let ufw = ufw_script(&[7780]);
        assert!(ufw.contains("ufw allow from 192.168.0.0/16 to any port 7780 proto tcp"));
        assert!(ufw.contains("ufw allow from 10.0.0.0/8 to any port 5353 proto udp"));
        assert!(!ufw.contains("allow 7780"), "never from anywhere");
        let firewalld = firewalld_script(&[7780]);
        assert!(firewalld.starts_with("firewall-cmd --permanent --add-service=mdns "));
        assert!(firewalld.contains("source address=172.16.0.0/12 port port=7780 protocol=tcp accept"));
        assert!(firewalld.ends_with("&& firewall-cmd --reload"));
    }

    #[test]
    fn the_ports_are_kept_once_each() {
        listening(0);
        listening(7790);
        listening(7790);
        assert_eq!(ports().iter().filter(|port| **port == 7790).count(), 1);
    }
}
