//! This machine's network adapters: its addresses with their adapters, which of them are no home network, and whether
//! the gateway runs in a container.

/// An adapter that is not the home network itself: WSL and Hyper-V's switches, Docker's, VirtualBox, VMware and
/// Parallels' host-only ones, a VPN's tunnel (Windows test 21.11: a PC with WSL — the station must be given the Wi-Fi's
/// address).
pub fn virtual_adapter(name: &str) -> bool {
    let name = name.to_lowercase();
    [
        "vethernet",
        "wsl",
        "hyper-v",
        "docker",
        "virtualbox",
        "vboxnet",
        "vmware",
        "vmnet",
        "vnic",
        "tap",
        "tun",
        "wintun",
        "wireguard",
        "openvpn",
        "zerotier",
        "tailscale",
        "utun",
        "bridge",
        "loopback",
        "npcap",
    ]
    .iter()
    .any(|word| name.contains(word))
}

/// This machine's addresses with their adapters and prefixes, for «Сети дома» and the list of the hub's addresses
/// (docs/plans/self-host.md, decision 6).
pub fn own_networks() -> Vec<crate::operations::networks::OwnAddress> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .map(|iface| crate::operations::networks::OwnAddress {
            adapter: iface.name.clone(),
            address: iface.ip(),
            prefix: Some(match &iface.addr {
                if_addrs::IfAddr::V4(v4) => v4.prefixlen,
                if_addrs::IfAddr::V6(v6) => v6.prefixlen,
            }),
            tunnel: iface.is_p2p(),
        })
        .collect()
}

/// Whether the gateway runs in a container: then its addresses are the bridge's, not the home's.
pub fn in_container() -> bool {
    std::path::Path::new("/.dockerenv").exists() || std::env::var_os("container").is_some()
}
