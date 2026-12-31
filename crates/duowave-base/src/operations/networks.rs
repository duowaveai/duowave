//! Who may reach the debug API, the station's HTTP and the first-run setup: addresses in the listed networks (CIDR),
//! "private" for the home and loopback ones. And whether a service's address is at home, so what is sent there
//! stays in the house (DESIGN.md: whatever leaves it is amber).

use std::net::IpAddr;

use axum::http::HeaderMap;

const PRIVATE: &[&str] = &[
    "127.0.0.0/8",
    "10.0.0.0/8",
    "172.16.0.0/12",
    "192.168.0.0/16",
    "169.254.0.0/16",
    "::1/128",
    "fc00::/7",
    "fe80::/10",
];

pub const LOOPBACK: &[&str] = &["127.0.0.0/8", "::1/128"];

/// The range Tailscale, Headscale and NetBird give their devices by default (RFC 6598). Carriers use it for their own
/// NAT too, so it is home only when the admin adds it, never by default (docs/plans/self-host.md, decision 6).
pub const SHARED_RANGE: &str = "100.64.0.0/10";

/// The networks that count as home: the ones `.env` names (DEBUG_API_ALLOW, "private" by default), and the ones the
/// admin added in «Люди и доступ» → «Сети дома» (docs/plans/self-host.md, decision 6). Read on every request, changed from
/// the panel without a restart.
pub struct HomeNetworks {
    base: Vec<String>,
    added: std::sync::RwLock<std::sync::Arc<Vec<String>>>,
    all: std::sync::RwLock<std::sync::Arc<Vec<String>>>,
}

impl HomeNetworks {
    pub fn new(base: Vec<String>) -> HomeNetworks {
        let all = std::sync::Arc::new(base.clone());
        HomeNetworks { base, added: Default::default(), all: std::sync::RwLock::new(all) }
    }

    /// The networks `.env` names.
    pub fn base(&self) -> &[String] {
        &self.base
    }

    /// The networks the admin added.
    pub fn added(&self) -> std::sync::Arc<Vec<String>> {
        self.added.read().map(|added| added.clone()).unwrap_or_default()
    }

    /// Every network that counts as home: `.env`'s, then the added ones it does not hold already.
    pub fn all(&self) -> std::sync::Arc<Vec<String>> {
        self.all.read().map(|all| all.clone()).unwrap_or_else(|_| std::sync::Arc::new(self.base.clone()))
    }

    /// The networks of this process's gateway: the added ones count for `is_local_url` too. Only the gateway that
    /// serves calls it (app.rs), never a test's.
    pub fn serve(self: &std::sync::Arc<Self>) {
        if let Ok(mut slot) = SERVED.write() {
            *slot = Some(self.clone());
        }
    }

    /// The admin's list, as stored: a typo is dropped here too (`invalid_networks` names it), so it never counts.
    pub fn set_added(&self, added: &[String]) {
        let invalid = invalid_networks(added);
        let mut kept: Vec<String> = Vec::new();
        for network in added {
            let network = network.trim().to_string();
            if !network.is_empty() && !invalid.contains(&network) && !kept.contains(&network) {
                kept.push(network);
            }
        }
        let mut all = self.base.clone();
        all.extend(kept.iter().filter(|network| !self.base.contains(network)).cloned());
        if let Ok(mut slot) = self.added.write() {
            *slot = std::sync::Arc::new(kept);
        }
        if let Ok(mut slot) = self.all.write() {
            *slot = std::sync::Arc::new(all);
        }
    }
}

/// The networks of the gateway this process serves (`HomeNetworks::serve`).
static SERVED: std::sync::RwLock<Option<std::sync::Arc<HomeNetworks>>> = std::sync::RwLock::new(None);

/// The networks the admin added in «Сети дома», of the gateway this process serves: a service at such an address is at
/// home too (`is_local_url`). `.env`'s list does not count here: it may open the debug API wide on purpose.
fn added_home_networks() -> std::sync::Arc<Vec<String>> {
    SERVED.read().ok().and_then(|served| served.as_ref().map(|home| home.added())).unwrap_or_default()
}

/// The widest network «Сети дома» takes outside the private and shared ranges: an IPv4 /16, an IPv6 /48. Wider is a
/// piece of the internet, not a network of one's own.
pub fn too_wide(network: &str) -> bool {
    let network = network.trim();
    if network == "private" {
        return false;
    }
    let within: Vec<&str> = PRIVATE.iter().copied().chain([SHARED_RANGE]).collect();
    let listed = [network.to_string()];
    !beyond(&listed, &within).is_empty() && !wider_than(&listed, 16, 48).is_empty()
}

/// Which private network an adapter belongs to, by its name. The hub is tied to none of them: the kind only names the
/// row in «Сети дома» and orders the list of the hub's addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PrivateKind {
    Tailscale,
    Netbird,
    Zerotier,
    Wireguard,
    /// A tunnel of some other VPN (utun on a Mac, tun, OpenVPN).
    Vpn,
    /// The home network, or an adapter of no VPN.
    Lan,
}

/// The kind of an adapter by its name: tailscale0, wt0, zt…, wg0, utun3. On a Mac every VPN's adapter is a utun.
pub fn kind_of_adapter(name: &str) -> PrivateKind {
    let name = name.to_ascii_lowercase();
    if name.contains("tailscale") {
        PrivateKind::Tailscale
    } else if name.starts_with("wt") || name.contains("netbird") {
        PrivateKind::Netbird
    } else if name.starts_with("zt") || name.contains("zerotier") {
        PrivateKind::Zerotier
    } else if name.starts_with("wg") || name.contains("wireguard") {
        PrivateKind::Wireguard
    } else if ["utun", "tun", "tap", "ppp", "ipsec", "openvpn", "nordlynx", "wintun"]
        .iter()
        .any(|word| name.contains(word))
    {
        PrivateKind::Vpn
    } else {
        PrivateKind::Lan
    }
}

/// One address of this computer, as its system lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnAddress {
    /// The adapter's name: en0, tailscale0, wt0, «Wi-Fi».
    pub adapter: String,
    pub address: IpAddr,
    /// The adapter's network prefix, when the system gives one.
    pub prefix: Option<u8>,
    /// A point-to-point adapter: a VPN's tunnel.
    pub tunnel: bool,
}

/// An address of the hub where other devices may reach it, for «Сети дома» and the list of the home's addresses.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reach {
    pub adapter: String,
    pub address: String,
    pub kind: PrivateKind,
    /// The network to add so that devices in it count as home; None when it is the internet itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network: Option<String>,
    /// Devices in this network count as home already.
    pub home: bool,
    /// An address on the internet: whoever finds it reaches the hub.
    pub public: bool,
}

/// The hub's addresses that face the internet: a public IPv4, and a public IPv6 on an adapter that has no private
/// IPv4 beside it. A home computer has a public IPv6 too, but its router lets nobody in to it; a rented server has no
/// router, its adapter carries the public IPv4 itself.
pub fn exposed(reaches: &[Reach]) -> Vec<String> {
    let behind_router = |adapter: &str| {
        reaches.iter().any(|reach| reach.adapter == adapter && !reach.public && !reach.address.contains(':'))
    };
    reaches
        .iter()
        .filter(|reach| reach.public && (!reach.address.contains(':') || !behind_router(&reach.adapter)))
        .map(|reach| reach.address.clone())
        .collect()
}

/// The network an address sits in, written as a CIDR: its adapter's prefix, the shared range for 100.64/10, the
/// address alone when the system gives no prefix.
fn network_of(address: IpAddr, prefix: Option<u8>) -> String {
    if in_list(&address.to_string(), &[SHARED_RANGE]) {
        return SHARED_RANGE.to_string();
    }
    let (value, width) = match address {
        IpAddr::V4(v4) => (u32::from(v4) as u128, 32u32),
        IpAddr::V6(v6) => (u128::from(v6), 128u32),
    };
    let bits = prefix.map(u32::from).filter(|bits| *bits <= width).unwrap_or(width);
    let base = if bits == 0 { 0 } else { (value >> (width - bits)) << (width - bits) };
    let base: IpAddr = if width == 32 {
        IpAddr::V4(std::net::Ipv4Addr::from(base as u32))
    } else {
        IpAddr::V6(std::net::Ipv6Addr::from(base))
    };
    format!("{base}/{bits}")
}

/// Where the hub may be reached, from its own addresses: every address but the loopback and link-local ones, private
/// networks first (a VPN's before the home network's), then the home network, the internet last. `home` lists the
/// networks that count as home now.
pub fn reaches(own: &[OwnAddress], home: &[String]) -> Vec<Reach> {
    let mut found: Vec<Reach> = own
        .iter()
        .filter(|own| {
            let address = own.address.to_string();
            !own.address.is_loopback()
                && !own.address.is_unspecified()
                && !own.address.is_multicast()
                && !in_list(&address, &["169.254.0.0/16", "fe80::/10"])
        })
        .map(|own| {
            let address = own.address.to_string();
            let named = kind_of_adapter(&own.adapter);
            let kind = if named == PrivateKind::Lan && own.tunnel { PrivateKind::Vpn } else { named };
            let shared = in_list(&address, &[SHARED_RANGE]);
            let private = in_networks(&address, &["private".to_string()]);
            let public = !shared && !private;
            // A public address of a VPN's adapter is that VPN's network; a public one of the home's is the internet.
            let network = (!public || kind != PrivateKind::Lan).then(|| network_of(own.address, own.prefix));
            Reach {
                adapter: own.adapter.clone(),
                address,
                kind,
                network,
                home: in_networks(&own.address.to_string(), home),
                public: public && kind == PrivateKind::Lan,
            }
        })
        .collect();
    let rank = |reach: &Reach| {
        let order = match (reach.public, reach.kind) {
            (true, _) => 3,
            (false, PrivateKind::Lan) => 1,
            (false, _) => 0,
        };
        (order, reach.address.contains(':'))
    };
    found.sort_by_key(rank);
    found
}

/// Names that only resolve inside a home: mDNS and the usual router zones.
pub fn local_name(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    ["localhost", "local", "lan", "home", "internal", "home.arpa"]
        .iter()
        .any(|zone| host == *zone || host.ends_with(&format!(".{zone}")))
}

/// An address as a number and its width: IPv4 in 32 bits, IPv6 in 128; IPv4-mapped IPv6 as IPv4.
fn parse(address: &str) -> Option<(u128, u32)> {
    let plain = address.strip_prefix("::ffff:").or_else(|| address.strip_prefix("::FFFF:")).unwrap_or(address);
    match plain.trim_matches(['[', ']']).parse::<IpAddr>().ok()? {
        IpAddr::V4(v4) => Some((u32::from(v4) as u128, 32)),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => Some((u32::from(v4) as u128, 32)),
            None => Some((u128::from(v6), 128)),
        },
    }
}

/// A CIDR prefix length: an integer from 0 to `max`; the whole address when none is written.
fn prefix(text: Option<&str>, max: u32) -> Option<u32> {
    match text {
        None => Some(max),
        Some(text) if !text.is_empty() && text.len() <= 3 && text.bytes().all(|b| b.is_ascii_digit()) => {
            text.parse().ok().filter(|bits| *bits <= max)
        }
        _ => None,
    }
}

fn in_network(address: (u128, u32), network: &str) -> bool {
    let (base, bits) = match network.split_once('/') {
        Some((base, bits)) => (base, Some(bits)),
        None => (network, None),
    };
    let Some((base, width)) = parse(base) else { return false };
    if width != address.1 {
        return false;
    }
    // A prefix that is not one (a typo in DEBUG_API_ALLOW) matches nothing: closed, not open.
    let Some(bits) = prefix(bits, width) else { return false };
    if bits == 0 {
        return true;
    }
    let shift = width - bits;
    (address.0 >> shift) == (base >> shift)
}

/// Whether an address (IPv4, IPv6, or IPv4-mapped) is in one of the networks.
pub fn in_networks(address: &str, networks: &[String]) -> bool {
    let Some(parsed) = parse(address) else { return false };
    networks.iter().any(|network| {
        if network == "private" {
            PRIVATE.iter().any(|private| in_network(parsed, private))
        } else {
            in_network(parsed, network)
        }
    })
}

/// The same, for a fixed list.
pub fn in_list(address: &str, networks: &[&str]) -> bool {
    let Some(parsed) = parse(address) else { return false };
    networks.iter().any(|network| in_network(parsed, network))
}

/// The entries of a list that are not a network (a typo): for the startup log.
pub fn invalid_networks(networks: &[String]) -> Vec<String> {
    networks
        .iter()
        .filter(|network| {
            if *network == "private" {
                return false;
            }
            let (base, bits) = match network.split_once('/') {
                Some((base, bits)) => (base, Some(bits)),
                None => (network.as_str(), None),
            };
            match parse(base) {
                Some((_, width)) => prefix(bits, width).is_none(),
                None => true,
            }
        })
        .cloned()
        .collect()
}

/// The entries of a list that reach beyond these networks — outside all of them, or wider than the one they start in —
/// for the startup log of the link's proxies (pc). "private" (every home network) and a typo count as beyond
/// (`invalid_networks` names a typo).
pub fn beyond(networks: &[String], within: &[&str]) -> Vec<String> {
    let network_of = |network: &str| {
        let (base, bits) = match network.split_once('/') {
            Some((base, bits)) => (base, Some(bits)),
            None => (network, None),
        };
        let address = parse(base)?;
        Some((address, prefix(bits, address.1)?))
    };
    networks
        .iter()
        .filter(|network| {
            let Some((address, bits)) = network_of(network) else { return true };
            !within.iter().any(|outer| {
                network_of(outer).is_some_and(|(_, outer_bits)| outer_bits <= bits) && in_network(address, outer)
            })
        })
        .cloned()
        .collect()
}

/// The entries of a list wider than an IPv4 network of `v4` bits or an IPv6 one of `v6` — "private" too —, for the
/// startup log of the link's proxies (pc). A typo is not counted here (`invalid_networks` names it).
pub fn wider_than(networks: &[String], v4: u32, v6: u32) -> Vec<String> {
    networks
        .iter()
        .filter(|network| {
            if *network == "private" {
                return true;
            }
            let (base, bits) = match network.split_once('/') {
                Some((base, bits)) => (base, Some(bits)),
                None => (network.as_str(), None),
            };
            let Some((_, width)) = parse(base) else { return false };
            prefix(bits, width).is_some_and(|bits| bits < if width == 32 { v4 } else { v6 })
        })
        .cloned()
        .collect()
}

/// Whether a service's address is this computer or the home network, so what is sent there stays in the house. No
/// address is nothing sent anywhere. A name without a dot — a Docker service (`asr`), a machine on the home network
/// (`raspberrypi`) — has no public DNS: it is at home too.
pub fn is_local_url(url: Option<&str>) -> bool {
    let Some(url) = url.filter(|url| !url.is_empty()) else { return true };
    let Ok(parsed) = url::Url::parse(url) else { return false };
    let Some(host) = parsed.host_str() else { return false };
    let host = host.trim_matches(['[', ']']);
    if !host.contains('.') && !host.contains(':') {
        return true;
    }
    local_name(host) || in_list(host, PRIVATE) || in_networks(host, &added_home_networks())
}

/// A request that came through a Cloudflare tunnel: cloudflared on this machine connects from loopback, but the one
/// asking is on the internet. Its headers say so.
pub fn via_tunnel(headers: &HeaderMap) -> bool {
    headers.contains_key("cf-connecting-ip") || headers.contains_key("cf-ray")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nets(list: &[&str]) -> Vec<String> {
        list.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn matches_networks_both_families() {
        assert!(in_networks("192.168.1.30", &nets(&["private"])));
        assert!(in_networks("::ffff:192.168.1.5", &nets(&["192.168.1.0/24"])));
        assert!(in_networks("::1", &nets(&["private"])));
        assert!(!in_networks("8.8.8.8", &nets(&["private"])));
        assert!(in_networks("10.1.2.3", &nets(&["10.0.0.0/8"])));
        assert!(!in_networks("10.1.2.3", &nets(&["10.0.0.0/33"])), "a typo matches nothing");
        assert!(in_networks("1.2.3.4", &nets(&["0.0.0.0/0"])));
        assert!(in_networks("fd00::1", &nets(&["private"])));
        assert!(!in_networks("not an ip", &nets(&["private"])));
        assert!(in_networks("192.168.1.7", &nets(&["192.168.1.7"])));
    }

    #[test]
    fn names_the_entries_beyond_some_networks() {
        let here = &["127.0.0.0/8", "::1/128", "172.16.0.0/12"];
        assert!(
            beyond(&nets(&["127.0.0.1", "::1", "172.17.0.0/16", "172.18.0.1", "::ffff:172.17.0.1"]), here).is_empty()
        );
        let out = ["192.0.2.5", "10.0.0.0/8", "172.0.0.0/8", "0.0.0.0/0", "fd00::/8", "private", "10.0.0.0/40"];
        assert_eq!(beyond(&nets(&out), here), nets(&out), "outside, wider, every home network, a typo");
    }

    #[test]
    fn lists_typos() {
        assert_eq!(
            invalid_networks(&nets(&["private", "10.0.0.0/8", "10.0.0.0/40", "home"])),
            vec!["10.0.0.0/40", "home"]
        );
    }

    #[test]
    fn home_networks_add_to_the_env_and_drop_typos() {
        let home = HomeNetworks::new(nets(&["private"]));
        assert!(!in_networks("100.101.102.103", &home.all()), "the shared range is not home by default");
        home.set_added(&nets(&[" 100.64.0.0/10 ", "private", "10.0.0.0/40", "100.64.0.0/10"]));
        assert_eq!(*home.added(), nets(&["100.64.0.0/10", "private"]), "trimmed, once each, no typo");
        assert_eq!(*home.all(), nets(&["private", "100.64.0.0/10"]), ".env's first, nothing twice");
        assert!(in_networks("100.101.102.103", &home.all()));
        home.set_added(&[]);
        assert_eq!(*home.all(), nets(&["private"]));
        assert_eq!(home.base(), nets(&["private"]).as_slice());
    }

    #[test]
    fn home_networks_take_no_piece_of_the_internet() {
        assert!(!too_wide("private"));
        assert!(!too_wide(SHARED_RANGE));
        assert!(!too_wide("10.0.0.0/8"));
        assert!(!too_wide("fd00::/8"));
        assert!(!too_wide("203.0.113.0/24"), "a VPN's own public range");
        assert!(!too_wide("198.51.0.0/16"));
        assert!(too_wide("0.0.0.0/0"));
        assert!(too_wide("8.0.0.0/8"));
        assert!(too_wide("100.0.0.0/8"), "wider than the shared range");
        assert!(too_wide("::/0"));
        assert!(too_wide("2001:db8::/32"));
        assert!(!too_wide("2001:db8:1::/48"));
    }

    #[test]
    fn adapters_are_named_by_their_network() {
        assert_eq!(kind_of_adapter("tailscale0"), PrivateKind::Tailscale);
        assert_eq!(kind_of_adapter("Tailscale"), PrivateKind::Tailscale);
        assert_eq!(kind_of_adapter("wt0"), PrivateKind::Netbird);
        assert_eq!(kind_of_adapter("ztabcdef12"), PrivateKind::Zerotier);
        assert_eq!(kind_of_adapter("wg0"), PrivateKind::Wireguard);
        assert_eq!(kind_of_adapter("utun4"), PrivateKind::Vpn);
        assert_eq!(kind_of_adapter("en0"), PrivateKind::Lan);
        assert_eq!(kind_of_adapter("eth0"), PrivateKind::Lan);
    }

    #[test]
    fn the_hubs_reaches_offer_private_networks_and_name_public_addresses() {
        let own = |adapter: &str, address: &str, prefix: Option<u8>, tunnel: bool| OwnAddress {
            adapter: adapter.to_string(),
            address: address.parse().unwrap(),
            prefix,
            tunnel,
        };
        let list = [
            own("lo", "127.0.0.1", Some(8), false),
            own("eth0", "203.0.113.7", Some(24), false),
            own("eth0", "fe80::1", Some(64), false),
            own("en0", "192.168.1.20", Some(24), false),
            own("tailscale0", "100.101.102.103", Some(32), true),
            own("tailscale0", "fd7a:115c:a1e0::1", Some(128), true),
            own("wg0", "10.8.0.1", Some(24), true),
            own("utun3", "198.51.100.9", Some(30), true),
        ];
        let found = reaches(&list, &nets(&["private"]));
        let addresses: Vec<&str> = found.iter().map(|reach| reach.address.as_str()).collect();
        assert_eq!(
            addresses,
            ["100.101.102.103", "10.8.0.1", "198.51.100.9", "fd7a:115c:a1e0::1", "192.168.1.20", "203.0.113.7"],
            "VPNs first, then the home network, the internet last; no loopback or link-local"
        );
        let tailscale = &found[0];
        assert_eq!(tailscale.kind, PrivateKind::Tailscale);
        assert_eq!(tailscale.network.as_deref(), Some(SHARED_RANGE));
        assert!(!tailscale.home && !tailscale.public);
        assert_eq!(found[1].network.as_deref(), Some("10.8.0.0/24"));
        assert!(found[1].home, "WireGuard's 10.x is home already");
        assert_eq!(found[2].kind, PrivateKind::Vpn);
        assert_eq!(found[2].network.as_deref(), Some("198.51.100.8/30"), "a VPN's public range is its network");
        assert!(!found[2].public);
        assert!(found[3].home, "Tailscale's IPv6 is inside fc00::/7");
        let internet = found.last().unwrap();
        assert!(internet.public && internet.network.is_none() && !internet.home);
        let added = reaches(&list, &nets(&["private", SHARED_RANGE]));
        assert!(added[0].home, "added, the tailnet is home");
        assert_eq!(exposed(&found), ["203.0.113.7"]);
    }

    #[test]
    fn a_home_computers_ipv6_is_behind_its_router_a_servers_is_not() {
        let own = |adapter: &str, address: &str| OwnAddress {
            adapter: adapter.to_string(),
            address: address.parse().unwrap(),
            prefix: Some(64),
            tunnel: false,
        };
        let home = [own("en0", "192.168.1.20"), own("en0", "2001:db8:1::20")];
        assert!(exposed(&reaches(&home, &nets(&["private"]))).is_empty());
        let server = [own("eth0", "203.0.113.7"), own("eth0", "2001:db8:2::7")];
        assert_eq!(exposed(&reaches(&server, &nets(&["private"]))), ["203.0.113.7", "2001:db8:2::7"]);
        let only_six = [own("eth0", "2001:db8:3::7"), own("wg0", "10.8.0.1")];
        assert_eq!(exposed(&reaches(&only_six, &nets(&["private"]))), ["2001:db8:3::7"]);
    }

    #[test]
    fn local_urls_stay_in_the_house() {
        assert!(is_local_url(None));
        assert!(is_local_url(Some("http://127.0.0.1:8090/v1")));
        assert!(is_local_url(Some("http://asr:8090/v1")));
        assert!(is_local_url(Some("http://nas.local:11434")));
        assert!(is_local_url(Some("http://192.168.1.10")));
        assert!(!is_local_url(Some("https://api.anthropic.com")));
        assert!(!is_local_url(Some("not a url")));
    }
}
