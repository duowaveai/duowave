//! The machine's way to the internet (docs/plans/own-agent/home-agent.md, stage 1): an HTTP proxy at DuoWave's end of
//! the line (vsock port 3128; inside the machine HTTPS_PROXY names it). CONNECT for https, an absolute address for
//! plain http. Each host it opened, or was refused, goes to `net.log`.
//!
//! What goes through is the person's choice (rights.rs; docs/plans/one-interface.md, stage 10), judged on every address
//! a name resolves to: the internet by «Открывать сайты», the home network by «Заходить в домашнюю сеть» — by default
//! the internet is open and the house is refused. While one of them asks, only the hosts the person allowed pass, and
//! the others are noted as asked. This computer itself — loopback, its own addresses —, link-local and the reserved
//! ranges are refused whatever is chosen.

use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use serde_json::json;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;

use super::rights::{self, Right, Rights};

/// The longest request head taken.
const HEAD_MAX: usize = 16 * 1024;
/// How long a connection to a host may take.
const DIAL: Duration = Duration::from_secs(15);
/// `net.log` past this goes to `net.log.1`.
const LOG_MAX: u64 = 5 * 1024 * 1024;
/// The hosts asked and refused kept for the panel, the newest first.
const ASKED_MAX: usize = 20;

/// What the proxy lets through, made from the rights at each connection.
#[derive(Debug, Clone)]
pub struct Rules {
    pub sites: Right,
    pub home: Right,
    /// The hosts the person allowed while asking.
    pub hosts: Vec<String>,
    /// This computer's own addresses: never reached.
    pub own: Vec<IpAddr>,
    /// This module's tests: loopback is reached as the internet would be.
    pub loopback: bool,
}

impl Default for Rules {
    /// As before the rights: the internet open, the house refused.
    fn default() -> Self {
        Rules::of(&Rights::default(), Vec::new())
    }
}

impl Rules {
    pub fn of(rights: &Rights, own: Vec<IpAddr>) -> Rules {
        Rules { sites: rights.sites, home: rights.home_network, hosts: rights.hosts.clone(), own, loopback: false }
    }

    /// The rights as stored now, and this computer's addresses as its interfaces say.
    pub fn now(rights: &Rights) -> Rules {
        let own = crate::stations::connect::station_connect::host_interfaces()
            .into_iter()
            .filter_map(|iface| iface.address.parse::<IpAddr>().ok())
            .collect();
        Rules::of(rights, own)
    }

    /// Whether a host of this place passes by the right that governs it: asked — only when the person allowed it.
    fn passes(&self, place: Place, host: &str) -> bool {
        let right = match place {
            Place::Internet => self.sites,
            Place::Home => self.home,
            Place::Closed => return false,
        };
        match right {
            Right::Allow => true,
            Right::Ask => rights::allowed(&self.hosts, host),
            Right::Never => false,
        }
    }

    /// Where an address is for these rules: this computer's own addresses are closed (loopback is the internet in this
    /// module's tests).
    fn place(&self, ip: IpAddr) -> Place {
        match place_of(ip) {
            _ if self.loopback && ip.is_loopback() => Place::Internet,
            _ if self.own.contains(&ip) => Place::Closed,
            place => place,
        }
    }

    /// The right that governs a place.
    fn right(&self, place: Place) -> Right {
        if place == Place::Internet {
            self.sites
        } else {
            self.home
        }
    }
}

/// Where an address is, as the rights see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// The internet: «Открывать сайты».
    Internet,
    /// The home network: «Заходить в домашнюю сеть».
    Home,
    /// This computer, link-local, multicast, the reserved ranges: never.
    Closed,
}

/// Where the hosts the agent opened are written, one JSON line each; the hosts refused while asking are kept too.
pub struct NetLog {
    file: Option<PathBuf>,
    turn: Mutex<()>,
    asked: Mutex<VecDeque<String>>,
}

impl NetLog {
    pub fn new(file: Option<PathBuf>) -> NetLog {
        NetLog { file, turn: Mutex::new(()), asked: Mutex::new(VecDeque::new()) }
    }

    /// A host refused while its right asks: first in the list, once.
    fn note_asked(&self, host: &str) {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let mut asked = self.asked.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        asked.retain(|known| *known != host);
        asked.push_front(host);
        asked.truncate(ASKED_MAX);
    }

    /// The hosts refused while asking, the newest first, but the ones the person has allowed since.
    pub fn asked(&self, hosts: &[String]) -> Vec<String> {
        let asked = self.asked.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        asked.iter().filter(|host| !rights::allowed(hosts, host)).cloned().collect()
    }

    fn write(&self, way: &str, host: &str, port: u16, refused: Option<&str>) {
        let Some(file) = &self.file else { return };
        let _turn = self.turn.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if std::fs::metadata(file).is_ok_and(|meta| meta.len() > LOG_MAX) {
            let _ = std::fs::rename(file, file.with_extension("log.1"));
        }
        let line =
            json!({ "at": crate::utils::time::now_iso(), "way": way, "host": host, "port": port, "refused": refused });
        if let Ok(mut out) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
            use std::io::Write;
            let _ = writeln!(out, "{line}");
        }
    }
}

/// An address the machine may not reach by default: the home network, this computer, link-local, multicast and the
/// reserved ranges. IPv4 inside IPv6 is judged as IPv4.
pub fn refused(ip: IpAddr) -> bool {
    place_of(ip) != Place::Internet
}

/// Where an address is. IPv4 inside IPv6 is judged as IPv4.
fn place_of(ip: IpAddr) -> Place {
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

/// A host's name that is this computer by itself.
fn this_computer_name(host: &str) -> bool {
    host == "localhost" || host.ends_with(".localhost")
}

/// A host's name that is the house's by itself.
fn local_name(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    this_computer_name(&host) || host.ends_with(".local") || host.ends_with(".home.arpa")
}

/// Why a host was refused, for the agent and its log.
fn refusal(host: &str, place: Place, right: Right) -> String {
    match (place, right) {
        (Place::Closed, _) => format!("{host} is this computer or a closed address"),
        (Place::Home, Right::Ask) | (Place::Internet, Right::Ask) => {
            format!("{host} needs the person's yes: ask them to allow it in DuoWave")
        }
        (Place::Home, _) => format!("{host} is in the home network"),
        (Place::Internet, _) => format!("{host}: web sites are closed to the agent"),
    }
}

/// A connection to `host:port` through the rules: every address the name gives is judged, the allowed ones tried. A
/// host refused while its right asks is noted for the panel.
async fn open(host: &str, port: u16, rules: &Rules, log: &NetLog) -> Result<TcpStream, String> {
    let name = host.trim_end_matches('.').to_ascii_lowercase();
    let refuse = |place: Place| {
        let right = rules.right(place);
        if right == Right::Ask && place != Place::Closed {
            log.note_asked(&name);
        }
        refusal(host, place, right)
    };
    if this_computer_name(&name) && !rules.loopback {
        return Err(refuse(Place::Closed));
    }
    if local_name(&name) && !rules.passes(Place::Home, &name) {
        return Err(refuse(Place::Home));
    }
    let addresses: Vec<SocketAddr> = tokio::time::timeout(DIAL, tokio::net::lookup_host((host, port)))
        .await
        .map_err(|_| format!("{host}: no answer from the name service"))?
        .map_err(|error| format!("{host}: {error}"))?
        .collect();
    let allowed: Vec<SocketAddr> =
        addresses.iter().copied().filter(|address| rules.passes(rules.place(address.ip()), &name)).collect();
    if allowed.is_empty() {
        return Err(match addresses.first() {
            None => format!("{host}: no address"),
            Some(first) => refuse(rules.place(first.ip())),
        });
    }
    let mut last = String::new();
    for address in allowed {
        match tokio::time::timeout(DIAL, TcpStream::connect(address)).await {
            Ok(Ok(stream)) => return Ok(stream),
            Ok(Err(error)) => last = error.to_string(),
            Err(_) => last = "no answer".into(),
        }
    }
    Err(format!("{host}: {last}"))
}

/// `host:port`, IPv6 in brackets.
fn split_authority(authority: &str, default_port: u16) -> Option<(String, u16)> {
    if let Some(rest) = authority.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        let port = match after.strip_prefix(':') {
            Some(port) => port.parse().ok()?,
            None => default_port,
        };
        return Some((host.to_string(), port));
    }
    match authority.rsplit_once(':') {
        Some((host, port)) => Some((host.to_string(), port.parse().ok()?)),
        None => Some((authority.to_string(), default_port)),
    }
}

async fn answer<S: AsyncWrite + Unpin>(client: &mut S, status: &str, words: &str) {
    let reply = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{words}",
        words.len()
    );
    let _ = client.write_all(reply.as_bytes()).await;
    let _ = client.shutdown().await;
}

/// One connection from the machine.
pub async fn serve<S: AsyncRead + AsyncWrite + Unpin>(mut client: S, log: &NetLog, rules: Rules) {
    let mut head = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    let end = loop {
        if let Some(at) = head.windows(4).position(|window| window == b"\r\n\r\n") {
            break at + 4;
        }
        if head.len() > HEAD_MAX {
            return answer(&mut client, "431 Request Header Fields Too Large", "too long").await;
        }
        match client.read(&mut chunk).await {
            Ok(0) | Err(_) => return,
            Ok(read) => head.extend_from_slice(&chunk[..read]),
        }
    };
    let rest = head.split_off(end);
    let text = String::from_utf8_lossy(&head).to_string();
    let mut lines = text.split("\r\n");
    let first = lines.next().unwrap_or_default();
    let mut parts = first.split(' ');
    let (method, target, version) =
        (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    if method.eq_ignore_ascii_case("CONNECT") {
        let Some((host, port)) = split_authority(target, 443) else {
            return answer(&mut client, "400 Bad Request", "host:port").await;
        };
        let mut upstream = match open(&host, port, &rules, log).await {
            Ok(upstream) => upstream,
            Err(why) => {
                log.write("connect", &host, port, Some(&why));
                return answer(&mut client, "403 Forbidden", &why).await;
            }
        };
        log.write("connect", &host, port, None);
        if client.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").await.is_err() {
            return;
        }
        if !rest.is_empty() && upstream.write_all(&rest).await.is_err() {
            return;
        }
        let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
        return;
    }
    // Plain http: `GET http://host/path HTTP/1.1`, sent on as `GET /path` to the host.
    let Some(after) = target.strip_prefix("http://") else {
        return answer(&mut client, "400 Bad Request", "only CONNECT and http:// addresses").await;
    };
    let (authority, path) = match after.find('/') {
        Some(at) => (&after[..at], &after[at..]),
        None => (after, "/"),
    };
    let Some((host, port)) = split_authority(authority, 80) else {
        return answer(&mut client, "400 Bad Request", "host").await;
    };
    let mut upstream = match open(&host, port, &rules, log).await {
        Ok(upstream) => upstream,
        Err(why) => {
            log.write("http", &host, port, Some(&why));
            return answer(&mut client, "403 Forbidden", &why).await;
        }
    };
    log.write("http", &host, port, None);
    let mut request = format!("{method} {path} {version}\r\n");
    for line in lines.filter(|line| !line.is_empty()) {
        let name = line.split(':').next().unwrap_or("").trim().to_ascii_lowercase();
        if name.starts_with("proxy-") || name == "connection" {
            continue;
        }
        request.push_str(line);
        request.push_str("\r\n");
    }
    request.push_str("Connection: close\r\n\r\n");
    if upstream.write_all(request.as_bytes()).await.is_err() || upstream.write_all(&rest).await.is_err() {
        return;
    }
    let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_house_is_refused_and_the_internet_is_not() {
        for house in [
            "127.0.0.1",
            "10.0.0.5",
            "192.168.1.141",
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
    fn reads_authorities() {
        assert_eq!(split_authority("example.com:8443", 443), Some(("example.com".into(), 8443)));
        assert_eq!(split_authority("[2606:4700::1]:443", 443), Some(("2606:4700::1".into(), 443)));
        assert_eq!(split_authority("example.com", 80), Some(("example.com".into(), 80)));
    }

    async fn through(rules: Rules, request: String) -> (String, Option<tokio::task::JoinHandle<Vec<u8>>>) {
        let (mut machine, ours) = tokio::io::duplex(64 * 1024);
        let dir = tempfile::tempdir().unwrap();
        let log = NetLog::new(Some(dir.path().join("net.log")));
        let serving = tokio::spawn(async move {
            serve(ours, &log, rules).await;
            std::fs::read_to_string(dir.path().join("net.log")).unwrap_or_default()
        });
        machine.write_all(request.as_bytes()).await.unwrap();
        let mut got = vec![0u8; 4096];
        let read = machine.read(&mut got).await.unwrap();
        let reply = String::from_utf8_lossy(&got[..read]).to_string();
        drop(machine);
        let logged = serving.await.unwrap();
        (format!("{reply}\n--log--\n{logged}"), None)
    }

    #[tokio::test]
    async fn a_connect_to_the_house_is_refused_and_written_down() {
        let (reply, _) =
            through(Rules::default(), "CONNECT 127.0.0.1:7780 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n".into()).await;
        assert!(reply.starts_with("HTTP/1.1 403"), "{reply}");
        assert!(reply.contains("\"refused\":\"127.0.0.1 is this computer or a closed address\""), "{reply}");
        let (reply, _) =
            through(Rules::default(), "GET http://station.local/ HTTP/1.1\r\nHost: station.local\r\n\r\n".into()).await;
        assert!(reply.starts_with("HTTP/1.1 403"), "{reply}");
        assert!(reply.contains("station.local is in the home network"), "{reply}");
    }

    /// The rights at the proxy (docs/plans/one-interface.md, stage 10): addresses judged without the network.
    #[tokio::test]
    async fn the_rights_open_and_close_the_internet_and_the_house_and_never_this_computer() {
        let log = NetLog::new(None);
        let with = |sites, home, hosts: &[&str]| Rules {
            hosts: hosts.iter().map(|host| host.to_string()).collect(),
            own: vec!["192.168.1.30".parse().unwrap()],
            ..Rules::of(&Rights { sites, home_network: home, ..Rights::default() }, Vec::new())
        };
        let why = |rules: Rules, host: &'static str| {
            let log = &log;
            async move { open(host, 9, &rules, log).await.err().unwrap_or_default() }
        };
        // The defaults: the house is refused, as before the rights.
        assert!(why(Rules::default(), "10.0.0.5").await.ends_with("is in the home network"));
        assert!(why(Rules::default(), "nas.local").await.ends_with("is in the home network"));
        // Never: the internet is closed too.
        let closed = with(Right::Never, Right::Never, &[]);
        assert_eq!(why(closed, "1.1.1.1").await, "1.1.1.1: web sites are closed to the agent");
        // Asking: only the hosts the person allowed; the others are noted for the panel, the newest first.
        let asking = with(Right::Ask, Right::Ask, &["10.0.0.5"]);
        assert!(why(asking.clone(), "1.1.1.1").await.contains("needs the person's yes"));
        assert!(why(asking.clone(), "10.0.0.6").await.contains("needs the person's yes"));
        assert_eq!(log.asked(&[]), ["10.0.0.6", "1.1.1.1"]);
        assert_eq!(log.asked(&["1.1.1.1".to_string()]), ["10.0.0.6"], "allowed since");
        // This computer stays closed whatever is chosen: loopback, its own addresses, link-local, and nothing is asked.
        let open_all = with(Right::Allow, Right::Allow, &[]);
        for host in ["127.0.0.1", "localhost", "192.168.1.30", "169.254.169.254", "::1"] {
            assert!(why(open_all.clone(), host).await.contains("this computer or a closed address"), "{host}");
        }
        assert_eq!(log.asked(&[]).len(), 2);
        // What passes, judged without dialling: the house when allowed, or asked and allowed by the person.
        let home: IpAddr = "10.0.0.5".parse().unwrap();
        assert_eq!(open_all.place(home), Place::Home);
        assert!(open_all.passes(Place::Home, "10.0.0.5"));
        assert!(asking.passes(Place::Home, "10.0.0.5") && !asking.passes(Place::Home, "10.0.0.6"));
        assert!(!Rules::default().passes(Place::Home, "10.0.0.5"), "the default: never");
        assert!(Rules::default().passes(Place::Internet, "example.com"), "the default: the internet open");
        assert!(!open_all.passes(Place::Closed, "127.0.0.1"));
        assert_eq!(open_all.place("192.168.1.30".parse().unwrap()), Place::Closed, "this computer's own");
        assert_eq!(open_all.place("2606:4700::1111".parse().unwrap()), Place::Internet);
    }

    #[tokio::test]
    async fn a_connect_goes_through_and_plain_http_is_sent_on() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let mut seen = Vec::new();
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut buf = vec![0u8; 4096];
                let read = stream.read(&mut buf).await.unwrap();
                seen.push(String::from_utf8_lossy(&buf[..read]).to_string());
                stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi").await.unwrap();
            }
            seen
        });
        let open = Rules { loopback: true, ..Rules::default() };
        let (mut machine, ours) = tokio::io::duplex(64 * 1024);
        let log = NetLog::new(None);
        let rules = open.clone();
        let tunnel = tokio::spawn(async move { serve(ours, &log, rules).await });
        machine.write_all(format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\n\r\nPING").as_bytes()).await.unwrap();
        let mut got = vec![0u8; 4096];
        let mut reply = String::new();
        while !reply.contains("hi") {
            let read = machine.read(&mut got).await.unwrap();
            reply.push_str(&String::from_utf8_lossy(&got[..read]));
        }
        assert!(reply.starts_with("HTTP/1.1 200 Connection established\r\n\r\n"), "{reply}");
        drop(machine);
        let _ = tunnel.await;

        let (mut machine, ours) = tokio::io::duplex(64 * 1024);
        let log = NetLog::new(None);
        let plain = tokio::spawn(async move { serve(ours, &log, open).await });
        let request = format!(
            "GET http://127.0.0.1:{port}/page?q=1 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nProxy-Connection: keep-alive\r\n\r\n"
        );
        machine.write_all(request.as_bytes()).await.unwrap();
        let mut reply = String::new();
        while !reply.contains("hi") {
            let read = machine.read(&mut got).await.unwrap();
            reply.push_str(&String::from_utf8_lossy(&got[..read]));
        }
        drop(machine);
        let _ = plain.await;
        let seen = server.await.unwrap();
        assert_eq!(seen[0], "PING", "the tunnel carries the bytes after the head");
        assert!(seen[1].starts_with("GET /page?q=1 HTTP/1.1\r\n"), "{}", seen[1]);
        assert!(!seen[1].to_ascii_lowercase().contains("proxy-connection"), "{}", seen[1]);
        assert!(seen[1].contains("Connection: close"), "{}", seen[1]);
    }
}
