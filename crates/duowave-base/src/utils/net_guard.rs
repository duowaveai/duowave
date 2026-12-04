//! What an address on the way out may be: nothing in the home network, on this computer or a station. Two ways out are
//! judged by it, the same way: the built-in agent's machine at its proxy (duowave-pc, own_agent/proxy.rs;
//! docs/plans/own-agent/home-agent.md, stage 1), and the pictures and files DuoWave takes itself for an agent's card,
//! every address on their way, the redirects too (duowave-apps, mcp/agent_media.rs; docs/plans/own-agent/result-cards.md,
//! «Pictures and files»). It lived in the proxy before the cards, and moved here so that both have one judge.
//!
//! An address is judged by what it is: the internet; the home network (the private ranges, the shared address space of
//! carrier NAT and a home's own tunnels, IPv6's unique local and site local); or closed (loopback, link-local,
//! multicast, broadcast, the documentation, benchmarking and reserved ranges). IPv4 inside IPv6, mapped or NAT64's, is
//! judged as IPv4. A name is judged by itself first: `localhost` and `*.localhost` are this computer, `*.local` and
//! `*.home.arpa` the house's. Any other name goes by every address it resolves to, which the caller looks up. This
//! computer's own addresses (its interfaces') are the caller's to add: the proxy and the downloads both refuse them.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Where an address is, as the rights see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The internet: «Открывать сайты».
    Internet,
    /// The home network: «Заходить в домашнюю сеть».
    Home,
    /// This computer, link-local, multicast, the reserved ranges: never.
    Closed,
}

/// An address the way out may not reach by default: the home network, this computer, link-local, multicast and the
/// reserved ranges. IPv4 inside IPv6 is judged as IPv4.
pub fn refused(ip: IpAddr) -> bool {
    place_of(ip) != Place::Internet
}

/// Where an address is. IPv4 inside IPv6 is judged as IPv4.
pub fn place_of(ip: IpAddr) -> Place {
    match ip {
        IpAddr::V4(v4) => place_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return place_v4(v4);
            }
            let segments = v6.segments();
            // NAT64 (64:ff9b::/96) carries an IPv4 address.
            if segments[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                let [a, b] = segments[6].to_be_bytes();
                let [c, d] = segments[7].to_be_bytes();
                return place_v4(Ipv4Addr::new(a, b, c, d));
            }
            if v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (segments[0] & 0xffc0) == 0xfe80 // link local
                || (segments[0] == 0x2001 && segments[1] == 0x0db8) // documentation
                || v6 == Ipv6Addr::new(0, 0, 0, 0, 0, 0, 0, 1)
            {
                Place::Closed
            } else if (segments[0] & 0xfe00) == 0xfc00 // unique local
                || (segments[0] & 0xffc0) == 0xfec0
            // site local
            {
                Place::Home
            } else {
                Place::Internet
            }
        }
    }
}

fn place_v4(ip: Ipv4Addr) -> Place {
    let [a, b, ..] = ip.octets();
    if ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
        || a == 0
        || (a == 198 && (18..20).contains(&b)) // benchmarking
        || (a == 192 && b == 0 && ip.octets()[2] == 0) // IETF protocol assignments
        || a >= 240
    // reserved
    {
        Place::Closed
    } else if ip.is_private() || (a == 100 && (64..128).contains(&b)) {
        // The home network, and the shared address space (carrier NAT, a home's own tunnels).
        Place::Home
    } else {
        Place::Internet
    }
}

/// A host's name that is this computer by itself. The name as `local_name` reads it: lower case, no dot at its end.
pub fn this_computer_name(host: &str) -> bool {
    host == "localhost" || host.ends_with(".localhost")
}

/// A host's name that is the house's by itself: this computer's, `*.local` (Bonjour), `*.home.arpa`.
pub fn local_name(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    this_computer_name(&host) || host.ends_with(".local") || host.ends_with(".home.arpa")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_house_is_refused_and_the_internet_is_not() {
        for house in [
            "127.0.0.1",
            "10.0.0.5",
            "192.168.1.30",
            "172.16.0.1",
            "169.254.1.1",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.251",
            "255.255.255.255",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:192.168.1.1",
            "64:ff9b::a00:1",
        ] {
            assert!(refused(house.parse().unwrap()), "{house}");
        }
        for out in ["1.1.1.1", "140.82.112.3", "2606:4700:4700::1111", "::ffff:8.8.8.8", "64:ff9b::808:808"] {
            assert!(!refused(out.parse().unwrap()), "{out}");
        }
        assert!(local_name("station.local") && local_name("localhost") && !local_name("api.openai.com"));
    }

    #[test]
    fn the_house_and_this_computer_are_told_apart() {
        let place = |ip: &str| place_of(ip.parse().unwrap());
        for home in ["10.0.0.5", "192.168.0.20", "172.31.255.1", "100.100.0.1", "fd12:3456::1", "fec0::1"] {
            assert_eq!(place(home), Place::Home, "{home}");
        }
        let closed = ["127.0.0.1", "169.254.169.254", "198.18.0.1", "192.0.0.8", "240.0.0.1", "2001:db8::1", "ff02::1"];
        for closed in closed {
            assert_eq!(place(closed), Place::Closed, "{closed}");
        }
        assert_eq!(place("::ffff:10.0.0.5"), Place::Home, "IPv4 inside IPv6 is judged as IPv4");
        // A name by itself: as it is written, with a dot at its end or in capitals.
        assert!(this_computer_name("localhost") && this_computer_name("app.localhost"));
        assert!(!this_computer_name("localhost.example.com"));
        for local in ["NAS.local.", "printer.home.arpa", "Foo.LOCALHOST"] {
            assert!(local_name(local), "{local}");
        }
        assert!(!local_name("local.example.com") && !local_name("example.com"));
    }
}
