//! The devices' direct entry (docs/plans/self-host-phone-spec.md, 10.3): a phone at home or in a private network calls
//! the hub on its link port, with no relay between them. Here: where the entry is reached (`paths_of`), whether a call
//! is at home (`near_by`, the owner's variant Б), and the router's address that rule leaves out (`Routers`).
//!
//! - **The paths** go to the line and to `welcome`: the hub's addresses on its adapters, but the loopback, link-local
//!   and public ones, and a virtual machine's or a container's network (Docker, WSL, a VM's bridge). Only the family
//!   the port listens on, only the one address `BIND_ADDRESS` names, none in a container. `lan` first, then `private`
//!   (a VPN's adapter, or an address in 100.64.0.0/10), IPv4 before IPv6, at most `PATHS`.
//! - **At home** is a call from «Сети дома» that comes neither from one of this computer's own addresses nor from its
//!   router's: a forwarding program on this computer brings the internet from the computer's own address, and some
//!   routers bring a forwarded port's connections from the internet from the router's.
//! - **The router's address** is read from the system's route table, kept for `ROUTERS_FOR`: `netstat -rn` on a Mac,
//!   `route print` on Windows, /proc/net/route on Linux.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::sync::Mutex;

use crate::operations::networks::{in_list, in_networks, reaches, OwnAddress, PrivateKind, SHARED_RANGE};
use crate::stations::connect::station_connect::virtual_adapter;

/// The path of a call that came through the home's relay.
pub const RELAY: &str = "relay";
/// A path in the home network.
pub const LAN: &str = "lan";
/// A path in a private network: Tailscale, Headscale, NetBird, ZeroTier, WireGuard, a VPN.
pub const PRIVATE: &str = "private";
/// Addresses at most in the line and in `welcome`: the QR stays easy to read.
pub const PATHS: usize = 4;
/// The router's address is read again after this.
const ROUTERS_FOR: Duration = Duration::from_secs(30);
/// The route table's program has this long to answer (Linux reads the table from a file).
#[cfg(any(target_os = "macos", windows))]
const ROUTE_TABLE_WITHIN: Duration = Duration::from_secs(3);

/// A device's call on the link port, as its listener saw it: where it came from, and the address of this computer it
/// came to. Only the link port's listener inserts it, as an extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectCall {
    pub from: SocketAddr,
    pub local: SocketAddr,
}

/// A way to the hub's direct entry, as the line and `welcome` give it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DialPath {
    /// `lan` or `private`.
    pub kind: &'static str,
    /// The address and the port: `192.168.1.20:7781`, `[fd12:3456::20]:7781`.
    pub addr: String,
}

/// The kind of path an address of this computer is: a VPN's adapter, or the shared range Tailscale and NetBird give,
/// is a private network; the rest is the home network.
fn kind_of(reach_kind: PrivateKind, address: &str) -> &'static str {
    if reach_kind != PrivateKind::Lan || in_list(address, &[SHARED_RANGE]) {
        PRIVATE
    } else {
        LAN
    }
}

/// The paths of an entry that listens at `listening`, from this computer's addresses (`own`). None in a container:
/// its addresses are the container's, and the machine publishes the port as another one.
pub fn paths_of(own: &[OwnAddress], listening: SocketAddr, contained: bool) -> Vec<DialPath> {
    if contained || listening.port() == 0 {
        return Vec::new();
    }
    let bound = listening.ip();
    // An unspecified address listens on its family; `::` takes IPv4 too, but on Windows, where it is IPv6 only.
    let listens = |address: IpAddr| match bound {
        IpAddr::V4(any) if any.is_unspecified() => address.is_ipv4(),
        IpAddr::V6(any) if any.is_unspecified() => address.is_ipv6() || !cfg!(windows),
        one => address == one,
    };
    // The loopback adapter's addresses are this computer's alone, an alias there too (the pretend stations' 10.77.0.x).
    let loopback: Vec<&str> =
        own.iter().filter(|own| own.address.is_loopback()).map(|own| own.adapter.as_str()).collect();
    let mut found: Vec<(u8, bool, DialPath)> = reaches(own, &[])
        .into_iter()
        .filter(|reach| !reach.public && !loopback.contains(&reach.adapter.as_str()))
        .filter_map(|reach| {
            let address: IpAddr = reach.address.parse().ok()?;
            if !listens(address) {
                return None;
            }
            let kind = kind_of(reach.kind, &reach.address);
            // A virtual machine's or a container's network on this computer is no way for a phone.
            if kind == LAN && virtual_adapter(&reach.adapter) {
                return None;
            }
            // The home network's likeliest ranges first, as the key sheet ranks them (WSL and Docker take 172.x), the
            // private networks after them.
            let rank = if kind == PRIVATE {
                10
            } else if reach.address.starts_with("192.168.") {
                0
            } else if reach.address.starts_with("10.") {
                1
            } else {
                2
            };
            Some((
                rank,
                address.is_ipv6(),
                DialPath { kind, addr: SocketAddr::new(address, listening.port()).to_string() },
            ))
        })
        .collect();
    found.sort_by_key(|(rank, v6, _)| (*rank, *v6));
    let mut paths: Vec<DialPath> = Vec::new();
    for (_, _, path) in found {
        if paths.len() < PATHS && !paths.contains(&path) {
            paths.push(path);
        }
    }
    paths
}

/// The kind of path a call came by: the kind of this computer's address it came to.
pub fn via_of(own: &[OwnAddress], local: IpAddr) -> &'static str {
    let local = local.to_canonical();
    let named = own.iter().find(|own| own.address == local).map(|own| {
        let kind = crate::operations::networks::kind_of_adapter(&own.adapter);
        if kind == PrivateKind::Lan && own.tunnel {
            PrivateKind::Vpn
        } else {
            kind
        }
    });
    kind_of(named.unwrap_or(PrivateKind::Lan), &local.to_string())
}

/// A call from `from` is at home (variant Б): its address is in «Сети дома» (`home`), and it is neither one of this
/// computer's own (`own`, the loopback ones whatever the list says) nor one of its routers' (`routers`), nor a peer
/// that is never at home (the agent's container).
pub fn near_by(from: IpAddr, home: &[String], own: &[IpAddr], routers: &[IpAddr], never_home: bool) -> bool {
    let from = from.to_canonical();
    let mine = from.is_loopback() || from.is_unspecified() || own.iter().any(|own| own.to_canonical() == from);
    !never_home && !mine && !routers.contains(&from) && in_networks(&from.to_string(), home)
}

/// The routers this computer's default routes go through, read again after `ROUTERS_FOR`: calls that come together
/// wait for one reading.
#[derive(Default)]
pub struct Routers {
    kept: Mutex<Option<(Instant, Vec<IpAddr>)>>,
}

impl Routers {
    pub async fn now(&self) -> Vec<IpAddr> {
        let mut kept = self.kept.lock().await;
        match kept.as_ref() {
            Some((read, routers)) if read.elapsed() < ROUTERS_FOR => routers.clone(),
            _ => {
                let routers = read_routers().await;
                *kept = Some((Instant::now(), routers.clone()));
                routers
            }
        }
    }
}

/// A program's output, within `ROUTE_TABLE_WITHIN`; none when it cannot run or does not answer.
#[cfg(any(target_os = "macos", windows))]
async fn output(program: &str, args: &[&str]) -> Option<String> {
    let mut command = tokio::process::Command::new(program);
    command.args(args).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let answer = tokio::time::timeout(ROUTE_TABLE_WITHIN, command.output()).await.ok()?.ok()?;
    answer.status.success().then(|| String::from_utf8_lossy(&answer.stdout).into_owned())
}

async fn read_routers() -> Vec<IpAddr> {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/net/route").map(|table| routers_in_proc(&table)).unwrap_or_default()
    }
    #[cfg(target_os = "macos")]
    {
        output("netstat", &["-rn", "-f", "inet"]).await.map(|table| routers_in_netstat(&table)).unwrap_or_default()
    }
    #[cfg(windows)]
    {
        output("route", &["print", "-4"]).await.map(|table| routers_in_route_print(&table)).unwrap_or_default()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        Vec::new()
    }
}

fn pushed(mut routers: Vec<IpAddr>, router: IpAddr) -> Vec<IpAddr> {
    if !router.is_unspecified() && !routers.contains(&router) {
        routers.push(router);
    }
    routers
}

/// Linux's /proc/net/route: the gateways of the default routes that are up (destination and mask 0, flags
/// RTF_UP | RTF_GATEWAY), each a little-endian hex IPv4 address.
pub fn routers_in_proc(table: &str) -> Vec<IpAddr> {
    table.lines().skip(1).fold(Vec::new(), |routers, line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let (Some(destination), Some(gateway), Some(flags), Some(mask)) =
            (fields.get(1), fields.get(2), fields.get(3), fields.get(7))
        else {
            return routers;
        };
        let up = u32::from_str_radix(flags, 16).is_ok_and(|flags| flags & 3 == 3);
        let router = u32::from_str_radix(gateway, 16).ok().map(|raw| IpAddr::V4(Ipv4Addr::from(raw.to_le_bytes())));
        match router {
            Some(router) if up && *destination == "00000000" && *mask == "00000000" => pushed(routers, router),
            _ => routers,
        }
    })
}

/// A Mac's `netstat -rn -f inet`: the gateways of the `default` lines that are addresses (`link#18` is no router).
pub fn routers_in_netstat(table: &str) -> Vec<IpAddr> {
    table.lines().fold(Vec::new(), |routers, line| {
        let mut fields = line.split_whitespace();
        match (fields.next(), fields.next().and_then(|gateway| gateway.parse::<IpAddr>().ok())) {
            (Some("default"), Some(router)) => pushed(routers, router),
            _ => routers,
        }
    })
}

/// Windows's `route print -4`: the gateways of the lines for 0.0.0.0 with the mask 0.0.0.0, active and persistent
/// («On-link» is no router). The numbers read the same in every language of Windows.
pub fn routers_in_route_print(table: &str) -> Vec<IpAddr> {
    table.lines().fold(Vec::new(), |routers, line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        match (fields.first(), fields.get(1), fields.get(2).and_then(|gateway| gateway.parse::<IpAddr>().ok())) {
            (Some(&"0.0.0.0"), Some(&"0.0.0.0"), Some(router)) => pushed(routers, router),
            _ => routers,
        }
    })
}

/// The line's text for a device: the outside name when there is one, the paths, the outside key's fingerprint and
/// the connection key (docs/plans/self-host-phone-spec.md, 1).
pub fn line(host: Option<&str>, paths: &[DialPath], pin: &[u8; 32], key: &str) -> String {
    let mut fields: Vec<String> = Vec::new();
    if let Some(host) = host {
        fields.push(format!("host={host}"));
    }
    fields.extend(paths.iter().map(|path| format!("{}={}", path.kind, path.addr)));
    fields.push(format!("pin={}", hex::encode(pin)));
    fields.push(format!("key={key}"));
    format!("duowave://dial?{}", fields.join("&"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own(adapter: &str, address: &str, tunnel: bool) -> OwnAddress {
        OwnAddress { adapter: adapter.into(), address: address.parse().unwrap(), prefix: Some(24), tunnel }
    }

    fn path(kind: &'static str, addr: &str) -> DialPath {
        DialPath { kind, addr: addr.into() }
    }

    fn a_mac() -> Vec<OwnAddress> {
        vec![
            own("lo0", "127.0.0.1", false),
            own("lo0", "::1", false),
            own("lo0", "10.77.0.2", false),
            own("en0", "fe80::1c2b:3d4e:5f60:7182", false),
            own("en0", "192.168.1.20", false),
            own("en0", "fd12:3456::20", false),
            own("bridge100", "192.168.64.1", false),
            own("utun4", "100.101.102.103", true),
            own("en7", "10.0.0.15", false),
            own("en8", "203.0.113.7", false),
        ]
    }

    /// The vectors of docs/plans/self-host-phone-spec.md, 12: the same text the app's tests carry.
    #[test]
    fn the_lines_of_the_vectors() {
        let pin = [0x33; 32];
        let key = "00041061050R3GG28A1C60T3GF";
        let direct = [path(LAN, "192.168.1.20:7781"), path(PRIVATE, "100.101.102.103:7781")];
        assert_eq!(
            line(None, &direct, &pin, key),
            "duowave://dial?lan=192.168.1.20:7781&private=100.101.102.103:7781&pin=3333333333333333333333333333333333333333333333333333333333333333&key=00041061050R3GG28A1C60T3GF"
        );
        let every =
            [path(LAN, "192.168.1.20:7781"), path(LAN, "[fd12:3456::20]:7781"), path(PRIVATE, "100.101.102.103:7781")];
        assert_eq!(
            line(Some("k3xq9m2pfa.hubs.example"), &every, &pin, key),
            "duowave://dial?host=k3xq9m2pfa.hubs.example&lan=192.168.1.20:7781&lan=[fd12:3456::20]:7781&private=100.101.102.103:7781&pin=3333333333333333333333333333333333333333333333333333333333333333&key=00041061050R3GG28A1C60T3GF"
        );
        // Without paths the line is the relay's one, as before.
        assert_eq!(
            line(Some("k3xq9m2pfa.hubs.example"), &[], &pin, key),
            "duowave://dial?host=k3xq9m2pfa.hubs.example&pin=3333333333333333333333333333333333333333333333333333333333333333&key=00041061050R3GG28A1C60T3GF"
        );
    }

    #[test]
    fn the_paths_are_the_home_network_first_then_the_private_ones_where_the_port_listens() {
        let every_v4: SocketAddr = "0.0.0.0:7781".parse().unwrap();
        assert_eq!(
            paths_of(&a_mac(), every_v4, false),
            vec![path(LAN, "192.168.1.20:7781"), path(LAN, "10.0.0.15:7781"), path(PRIVATE, "100.101.102.103:7781")],
            "no loopback adapter, no link-local, no VM's bridge, no public address, IPv4 only"
        );
        let every: SocketAddr = "[::]:7781".parse().unwrap();
        let both = paths_of(&a_mac(), every, false);
        if cfg!(windows) {
            assert_eq!(both, vec![path(LAN, "[fd12:3456::20]:7781")]);
        } else {
            assert_eq!(
                both,
                vec![
                    path(LAN, "192.168.1.20:7781"),
                    path(LAN, "10.0.0.15:7781"),
                    path(LAN, "[fd12:3456::20]:7781"),
                    path(PRIVATE, "100.101.102.103:7781"),
                ],
                "IPv4 before IPv6, at most four"
            );
        }
        let one: SocketAddr = "100.101.102.103:7781".parse().unwrap();
        assert_eq!(paths_of(&a_mac(), one, false), vec![path(PRIVATE, "100.101.102.103:7781")], "BIND_ADDRESS");
        let local: SocketAddr = "127.0.0.1:7781".parse().unwrap();
        assert_eq!(paths_of(&a_mac(), local, false), vec![], "a port on the loopback alone is no way for a phone");
        assert_eq!(paths_of(&a_mac(), every_v4, true), vec![], "a container's addresses are not the machine's");
        assert_eq!(paths_of(&a_mac(), "0.0.0.0:0".parse().unwrap(), false), vec![], "a port not bound");
        let tailscale_on_linux = [own("eth0", "192.168.1.30", false), own("tailscale0", "100.64.0.9", false)];
        assert_eq!(
            paths_of(&tailscale_on_linux, every_v4, false),
            vec![path(LAN, "192.168.1.30:7781"), path(PRIVATE, "100.64.0.9:7781")]
        );
    }

    #[test]
    fn a_call_says_the_path_it_came_by() {
        assert_eq!(via_of(&a_mac(), "192.168.1.20".parse().unwrap()), LAN);
        assert_eq!(via_of(&a_mac(), "100.101.102.103".parse().unwrap()), PRIVATE);
        assert_eq!(via_of(&a_mac(), "::ffff:192.168.1.20".parse().unwrap()), LAN, "an IPv4 address on a dual socket");
        assert_eq!(via_of(&[], "100.64.0.9".parse().unwrap()), PRIVATE, "the shared range, the adapter gone");
    }

    /// The owner's variant Б: at home is «Сети дома», but this computer's own addresses and its router's.
    #[test]
    fn a_call_from_the_home_networks_is_at_home_but_from_this_computer_or_the_router() {
        let home = vec!["private".to_string()];
        let own: Vec<IpAddr> = vec!["192.168.1.20".parse().unwrap(), "172.17.0.1".parse().unwrap()];
        let routers: Vec<IpAddr> = vec!["192.168.1.1".parse().unwrap()];
        let near = |from: &str| near_by(from.parse().unwrap(), &home, &own, &routers, false);
        assert!(near("192.168.1.31"), "a phone on the home Wi-Fi");
        assert!(near("::ffff:192.168.1.31"), "the same on a dual socket");
        assert!(!near("192.168.1.1"), "the router: it may bring the internet from a forwarded port");
        assert!(!near("192.168.1.20"), "this computer: a forwarding program on it");
        assert!(!near("172.17.0.1"), "Docker's bridge on this computer");
        assert!(!near("127.0.0.1"), "the loopback, listed or not");
        assert!(!near("127.0.0.2"));
        assert!(!near("100.101.102.103"), "Tailscale's range counts only when the admin adds it");
        assert!(!near("198.51.100.9"), "the internet");
        let with_tailscale = vec!["private".to_string(), SHARED_RANGE.to_string()];
        assert!(near_by("100.101.102.104".parse().unwrap(), &with_tailscale, &own, &routers, false));
        assert!(!near_by("192.168.1.31".parse().unwrap(), &home, &own, &routers, true), "the agent's container");
    }

    #[test]
    fn the_routers_read_from_each_systems_route_table() {
        let proc = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
                    wlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
                    wlan0\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0\n\
                    eth0\t00000000\t0100000A\t0001\t0\t0\t100\t00000000\t0\t0\t0\n";
        assert_eq!(
            routers_in_proc(proc),
            vec!["192.168.1.1".parse::<IpAddr>().unwrap()],
            "a route that is down passed by"
        );

        let netstat =
            "Routing tables\n\nInternet:\nDestination        Gateway            Flags               Netif Expire\n\
                       default            192.168.1.1        UGScg                 en0       \n\
                       default            link#18            UCSIg             bridge100      !\n\
                       default            10.0.0.1           UGScIg                en7       \n\
                       127                127.0.0.1          UCS                   lo0       \n";
        assert_eq!(
            routers_in_netstat(netstat),
            vec!["192.168.1.1".parse::<IpAddr>().unwrap(), "10.0.0.1".parse::<IpAddr>().unwrap()]
        );

        let route_print = "===========================================================================\n\
                           IPv4 Route Table\n\
                           ===========================================================================\n\
                           Active Routes:\n\
                           Network Destination        Netmask          Gateway       Interface  Metric\n\
                           \x20         0.0.0.0          0.0.0.0      192.168.1.1     192.168.1.20     25\n\
                           \x20       127.0.0.0        255.0.0.0         On-link         127.0.0.1    331\n\
                           \x20     192.168.1.0    255.255.255.0         On-link      192.168.1.20    281\n\
                           ===========================================================================\n\
                           Persistent Routes:\n\
                           \x20 Network Address          Netmask  Gateway Address  Metric\n\
                           \x20         0.0.0.0          0.0.0.0      192.168.1.1  Default\n";
        assert_eq!(routers_in_route_print(route_print), vec!["192.168.1.1".parse::<IpAddr>().unwrap()]);
    }
}
