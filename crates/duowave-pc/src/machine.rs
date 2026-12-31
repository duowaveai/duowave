//! This computer as the first steps and the models' advice see it (docs/plans/simpler-hub.md, 6a–6c): its system, its
//! chip, its memory, its GPU, its free disk, whether it is a laptop, and one tier — strong, normal or weak — decided
//! here and nowhere else (`tier`). The gateway's `GET /api/v1/machine` adds who runs it and where the hub is.
//!
//! - **The tier.** Strong: 16 GB of RAM or more, with Apple silicon or an NVIDIA GPU. Weak: under 8 GB of RAM, or under
//!   3 GB of free disk. Normal: everything else. The RAM is rounded to whole gigabytes, so a «16 GB» computer whose
//!   system keeps a little for itself is still 16. In a container its memory limit counts as its RAM.
//! - **A laptop** is told by its battery, never by the model's name (6b). A Mac: an internal battery among the power
//!   sources IOKit lists (`pmset -g batt` prints them: `InternalBattery-0`; a UPS has its own name). Windows: a system
//!   battery (`GetSystemPowerStatus`) and a portable chassis (types 8, 9, 10, 14, 30, 31, 32): a UPS on USB shows as a
//!   battery too. Linux: a `Battery` in `/sys/class/power_supply` whose scope is not `Device` (a mouse's), and the
//!   chassis in `/sys/class/dmi/id/chassis_type`. A container is no laptop. Not known — None, which the panel takes
//!   as no laptop.

use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use serde::Serialize;

use crate::voice_lab::platform::{GpuKind, OsName, PlatformInfo, Probe, SystemProbe};

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
/// RAM from this many gigabytes up, with a GPU that counts, makes a strong computer.
pub const STRONG_RAM_GB: u64 = 16;
/// Less RAM than this makes a weak computer.
pub const WEAK_RAM_GB: u64 = 8;
/// Less free disk than this makes a weak computer: the better models would not fit.
pub const WEAK_DISK_GB: f64 = 3.0;
/// The chassis types of a portable computer (SMBIOS): portable, laptop, notebook, sub notebook, tablet, convertible,
/// detachable.
pub const PORTABLE_CHASSIS: [u32; 7] = [8, 9, 10, 14, 30, 31, 32];
/// How long a system command that tells the battery or the chassis may take.
const ASK_FOR: Duration = Duration::from_secs(5);

/// How much this computer can run by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    Strong,
    Normal,
    Weak,
}

impl Tier {
    /// The language's better recognition model is taken by itself (6c): on a normal or a strong computer.
    pub fn takes_better(self) -> bool {
        self != Tier::Weak
    }
}

/// The tier: the one rule every advice follows. Weak comes first: a big computer with a full disk cannot take the
/// better models either. Unknown RAM is not weak by itself.
pub fn tier(ram_gb: Option<u64>, gpu: GpuKind, free_disk_gb: Option<f64>) -> Tier {
    if ram_gb.is_some_and(|ram| ram < WEAK_RAM_GB) || free_disk_gb.is_some_and(|free| free < WEAK_DISK_GB) {
        return Tier::Weak;
    }
    if ram_gb.is_some_and(|ram| ram >= STRONG_RAM_GB) && matches!(gpu, GpuKind::Apple | GpuKind::Nvidia) {
        return Tier::Strong;
    }
    Tier::Normal
}

/// This computer's facts.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Facts {
    /// The DuoWave app runs this gateway (`DUOWAVE_MANAGED=desktop`).
    pub app: bool,
    /// `mac`, `windows`, `linux`.
    pub os: &'static str,
    /// `arm64`, `x64`.
    pub arch: String,
    /// «Apple M4 Max», «AMD Ryzen 7 5800X».
    pub chip: Option<String>,
    /// Whole gigabytes; in a container its memory limit.
    pub ram_gb: Option<u64>,
    pub gpu: GpuKind,
    /// Free disk where the gateway keeps its data and models, gigabytes to one decimal.
    pub free_disk_gb: Option<f64>,
    /// None: not known (the panel takes it as no laptop).
    pub laptop: Option<bool>,
    /// What it looks like, for its picture: `laptop`, `mini`, `imac`, `pc`; none in a container.
    pub form: Option<&'static str>,
    pub tier: Tier,
}

/// The facts now: the voice lab's reading of the computer (it reads the GPU once), the RAM, the free disk where
/// `data_dir` is, and the battery.
pub async fn read(platform: &PlatformInfo, data_dir: &Path) -> Facts {
    let ram_gb = ram_gb(platform.docker);
    let free_disk_gb = free_disk_gb(data_dir);
    let _ = GPU.set(platform.gpu.kind);
    let laptop = if platform.docker { Some(false) } else { laptop().await };
    let form = if platform.docker { None } else { form().await };
    Facts {
        app: crate::permissions::routes::desktop(),
        os: crate::permissions::os(),
        arch: platform.arch.clone(),
        chip: platform.cpu_name.clone().filter(|chip| !chip.trim().is_empty()),
        ram_gb,
        gpu: platform.gpu.kind,
        free_disk_gb,
        laptop,
        form,
        tier: tier(ram_gb, platform.gpu.kind, free_disk_gb),
    }
}

/// The GPU as the voice lab read it, once `read` ran.
static GPU: OnceLock<GpuKind> = OnceLock::new();

/// The tier with no command run, for what decides at once (the recognition model, 6c): the RAM and the free disk
/// now, and the GPU as read before — Apple silicon is known without asking. Weak or not is all it needs to be right
/// about: both rules read only the RAM and the disk.
pub fn tier_now(data_dir: &Path) -> Tier {
    let gpu = GPU.get().copied().unwrap_or(if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        GpuKind::Apple
    } else {
        GpuKind::None
    });
    tier(ram_gb(in_container()), gpu, free_disk_gb(data_dir))
}

fn in_container() -> bool {
    crate::stations::connect::station_connect::in_container()
}

/// The RAM in whole gigabytes, rounded; in a container no more than its limit.
fn ram_gb(container: bool) -> Option<u64> {
    let total = SystemProbe.memory_bytes().1;
    let limit = if container {
        container_limit(read_text(CGROUP_V2).as_deref(), read_text(CGROUP_V1).as_deref())
    } else {
        None
    };
    let bytes = limit.map_or(total, |limit| if total == 0 { limit } else { limit.min(total) });
    (bytes > 0).then(|| (bytes as f64 / GIB).round() as u64)
}

const CGROUP_V2: &str = "/sys/fs/cgroup/memory.max";
const CGROUP_V1: &str = "/sys/fs/cgroup/memory/memory.limit_in_bytes";

fn read_text(path: &str) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// A container's memory limit, bytes: cgroup v2's `memory.max` («max» — none), else v1's `memory.limit_in_bytes`
/// (a number near 2^63 — none).
pub fn container_limit(v2: Option<&str>, v1: Option<&str>) -> Option<u64> {
    let number = |text: Option<&str>| text.map(str::trim).and_then(|text| text.parse::<u64>().ok());
    number(v2).or_else(|| number(v1)).filter(|bytes| *bytes > 0 && *bytes < (1 << 62))
}

/// Free disk where `dir` is, gigabytes to one decimal.
fn free_disk_gb(dir: &Path) -> Option<f64> {
    let mb = crate::operations::system_memory::free_disk_mb(dir)?;
    Some((mb as f64 / 1024.0 * 10.0).round() / 10.0)
}

/// Tells the rest of the program what this computer looks like (`core::build::own_form`): once, at the start.
pub async fn tell_form() {
    if in_container() {
        return;
    }
    if let Some(form) = form().await {
        crate::core::build::set_own_form(form);
    }
}

/// What this computer looks like.
async fn form() -> Option<&'static str> {
    let family = tokio::task::spawn_blocking(mac_family).await.ok().flatten();
    form_of(family.as_deref(), laptop().await)
}

fn mac_family() -> Option<String> {
    cfg!(target_os = "macos").then(crate::core::identity::home::mac_family).flatten()
}

/// The form by a Mac's family («MacBook Air», «Mac mini», «iMac»), else by the battery: a Mac of a family not known
/// that has none stands on a table, any other computer without one is a box with a monitor.
pub fn form_of(family: Option<&str>, laptop: Option<bool>) -> Option<&'static str> {
    match family {
        Some(family) if family.starts_with("MacBook") => Some("laptop"),
        // A Studio is the same box, only higher.
        Some("Mac mini" | "Mac Studio") => Some("mini"),
        Some("Mac Pro") => Some("pc"),
        Some(family) if family.starts_with("iMac") => Some("imac"),
        _ => match laptop? {
            true => Some("laptop"),
            false if cfg!(target_os = "macos") => Some("imac"),
            false => Some("pc"),
        },
    }
}

/// Whether this computer is a laptop, read once: a battery does not come and go.
async fn laptop() -> Option<bool> {
    static KNOWN: tokio::sync::OnceCell<Option<bool>> = tokio::sync::OnceCell::const_new();
    *KNOWN.get_or_init(read_laptop).await
}

async fn read_laptop() -> Option<bool> {
    match crate::voice_lab::platform::os_name(&SystemProbe.platform()) {
        OsName::Darwin => run("/usr/bin/pmset", &["-g", "batt"]).await.map(|printed| mac_laptop(&printed)),
        OsName::Win32 => {
            let chassis = run("powershell", &["-NoProfile", "-NonInteractive", "-Command", WINDOWS_CHASSIS]).await;
            windows_laptop(windows::battery_flag(), chassis.as_deref().map(parse_chassis_types).as_deref())
        }
        OsName::Linux => tokio::task::spawn_blocking(read_linux).await.ok().flatten(),
        OsName::Other => None,
    }
}

const WINDOWS_CHASSIS: &str = "(Get-CimInstance -ClassName Win32_SystemEnclosure).ChassisTypes";

async fn run(program: &str, args: &[&str]) -> Option<String> {
    let mut command = crate::utils::process::quiet(program);
    command.args(args).stdin(std::process::Stdio::null()).kill_on_drop(true);
    let output = tokio::time::timeout(ASK_FOR, command.output()).await.ok()?.ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// A Mac: `pmset -g batt` lists the power sources; an internal battery is a laptop. A UPS is listed by its own name.
pub fn mac_laptop(printed: &str) -> bool {
    printed.lines().any(|line| line.trim_start().starts_with("-InternalBattery-"))
}

/// The chassis types as PowerShell prints them, one number a line.
pub fn parse_chassis_types(printed: &str) -> Vec<u32> {
    printed.split_whitespace().filter_map(|word| word.parse().ok()).collect()
}

/// Windows: a system battery (`BatteryFlag` 128 — none, 255 — not known) and a portable chassis. With the chassis
/// unread, no battery says no laptop and a battery says nothing sure (a UPS on USB is one too).
pub fn windows_laptop(battery_flag: Option<u8>, chassis: Option<&[u32]>) -> Option<bool> {
    let battery = match battery_flag? {
        255 => return None,
        flag => flag & 128 == 0,
    };
    if !battery {
        return Some(false);
    }
    chassis
        .filter(|chassis| !chassis.is_empty())
        .map(|chassis| chassis.iter().any(|kind| PORTABLE_CHASSIS.contains(kind)))
}

/// One entry of `/sys/class/power_supply`: its `type` and its `scope` (absent for most).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Supply {
    pub kind: String,
    pub scope: Option<String>,
}

/// Linux: a system battery (`Battery`, scope not `Device`); with the chassis known, it must be a portable one. No
/// power supply folder at all — not known.
pub fn linux_laptop(supplies: Option<&[Supply]>, chassis: Option<u32>) -> Option<bool> {
    let supplies = supplies?;
    let battery = supplies
        .iter()
        .any(|supply| supply.kind.trim() == "Battery" && supply.scope.as_deref().map(str::trim) != Some("Device"));
    if !battery {
        return Some(false);
    }
    Some(chassis.is_none_or(|chassis| PORTABLE_CHASSIS.contains(&chassis)))
}

fn read_linux() -> Option<bool> {
    let supplies = std::fs::read_dir("/sys/class/power_supply").ok().map(|entries| {
        entries
            .flatten()
            .map(|entry| Supply {
                kind: std::fs::read_to_string(entry.path().join("type")).unwrap_or_default(),
                scope: std::fs::read_to_string(entry.path().join("scope")).ok(),
            })
            .collect::<Vec<_>>()
    });
    let chassis = read_text("/sys/class/dmi/id/chassis_type").and_then(|text| text.trim().parse().ok());
    linux_laptop(supplies.as_deref(), chassis)
}

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    /// `SYSTEM_POWER_STATUS.BatteryFlag`; None when the call fails.
    pub fn battery_flag() -> Option<u8> {
        // SAFETY: a zeroed SYSTEM_POWER_STATUS for the call to fill.
        unsafe {
            let mut status: SYSTEM_POWER_STATUS = std::mem::zeroed();
            (GetSystemPowerStatus(&mut status) != 0).then_some(status.BatteryFlag)
        }
    }
}

#[cfg(not(windows))]
mod windows {
    pub fn battery_flag() -> Option<u8> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tier_follows_the_ram_the_gpu_and_the_disk() {
        assert_eq!(tier(Some(16), GpuKind::Apple, Some(200.0)), Tier::Strong);
        assert_eq!(tier(Some(32), GpuKind::Nvidia, Some(50.0)), Tier::Strong);
        assert_eq!(tier(Some(64), GpuKind::None, Some(50.0)), Tier::Normal, "no GPU that counts");
        assert_eq!(tier(Some(8), GpuKind::Apple, Some(50.0)), Tier::Normal, "8 GB is not weak");
        assert_eq!(tier(Some(15), GpuKind::Apple, Some(50.0)), Tier::Normal);
        assert_eq!(tier(Some(7), GpuKind::Nvidia, Some(50.0)), Tier::Weak);
        assert_eq!(tier(Some(64), GpuKind::Apple, Some(2.9)), Tier::Weak, "a full disk takes no better model");
        assert_eq!(tier(Some(16), GpuKind::Apple, Some(3.0)), Tier::Strong);
        assert_eq!(tier(None, GpuKind::Apple, None), Tier::Normal, "nothing known is not weak");
        assert!(Tier::Normal.takes_better() && Tier::Strong.takes_better() && !Tier::Weak.takes_better());
        assert_eq!(serde_json::to_value(Tier::Strong).unwrap(), serde_json::json!("strong"));
    }

    #[test]
    fn a_computer_looks_as_its_family_and_its_battery_say() {
        assert_eq!(form_of(Some("MacBook Air"), Some(true)), Some("laptop"));
        assert_eq!(form_of(Some("Mac mini"), Some(false)), Some("mini"));
        assert_eq!(form_of(Some("Mac Studio"), Some(false)), Some("mini"), "the same box, only higher");
        assert_eq!(form_of(Some("iMac Pro"), Some(false)), Some("imac"));
        assert_eq!(form_of(Some("Mac Pro"), Some(false)), Some("pc"));
        assert_eq!(form_of(None, Some(true)), Some("laptop"));
        let on_a_table = if cfg!(target_os = "macos") { "imac" } else { "pc" };
        assert_eq!(form_of(None, Some(false)), Some(on_a_table));
        assert_eq!(form_of(Some("Mac"), Some(true)), Some("laptop"), "a family not known: by the battery");
        assert_eq!(form_of(None, None), None, "nothing known is not said");
        for form in ["laptop", "mini", "imac", "pc"] {
            assert_eq!(crate::core::build::known_form(form), Some(form));
        }
        assert_eq!(crate::core::build::known_form("tower"), None);
    }

    #[test]
    fn a_container_s_limit_is_its_ram() {
        assert_eq!(container_limit(Some("4294967296\n"), None), Some(4 << 30));
        assert_eq!(container_limit(Some("max\n"), None), None, "no limit");
        assert_eq!(container_limit(None, Some("2147483648")), Some(2 << 30), "cgroup v1");
        assert_eq!(container_limit(None, Some("9223372036854771712")), None, "v1 without a limit");
        assert_eq!(container_limit(None, None), None);
    }

    #[test]
    fn a_mac_with_an_internal_battery_is_a_laptop_and_a_ups_is_not() {
        let laptop = "Now drawing from 'AC Power'\n -InternalBattery-0 (id=4653155)\t100%; charged; 0:00 remaining present: true\n";
        assert!(mac_laptop(laptop));
        assert!(!mac_laptop("Now drawing from 'AC Power'\n"), "a Mac mini");
        let ups = "Now drawing from 'AC Power'\n -Back-UPS ES 700 (id=1234)\t100%; charging present: true\n";
        assert!(!mac_laptop(ups), "a UPS is no laptop");
    }

    #[test]
    fn windows_needs_a_system_battery_and_a_portable_chassis() {
        assert_eq!(parse_chassis_types("10\r\n"), vec![10]);
        assert_eq!(parse_chassis_types("3\n23\n"), vec![3, 23]);
        assert_eq!(windows_laptop(Some(1), Some(&[10])), Some(true), "a notebook with its battery");
        assert_eq!(windows_laptop(Some(8), Some(&[31])), Some(true), "a convertible, charging");
        assert_eq!(windows_laptop(Some(128), Some(&[3])), Some(false), "a desktop without a battery");
        assert_eq!(windows_laptop(Some(128), None), Some(false));
        assert_eq!(windows_laptop(Some(1), Some(&[3])), Some(false), "a desktop with a UPS on USB");
        assert_eq!(windows_laptop(Some(1), None), None, "a battery without the chassis is not sure");
        assert_eq!(windows_laptop(Some(255), Some(&[10])), None, "the system does not know");
        assert_eq!(windows_laptop(None, Some(&[10])), None);
    }

    #[test]
    fn linux_counts_a_system_battery_and_not_a_mouse_s() {
        let supply =
            |kind: &str, scope: Option<&str>| Supply { kind: format!("{kind}\n"), scope: scope.map(str::to_string) };
        let laptop = [supply("Mains", None), supply("Battery", None)];
        assert_eq!(linux_laptop(Some(&laptop), Some(10)), Some(true));
        assert_eq!(linux_laptop(Some(&laptop), None), Some(true), "the chassis unread");
        assert_eq!(linux_laptop(Some(&laptop), Some(3)), Some(false), "a desktop's chassis");
        let mouse = [supply("Mains", None), supply("Battery", Some("Device\n"))];
        assert_eq!(linux_laptop(Some(&mouse), Some(9)), Some(false), "a mouse's battery");
        assert_eq!(linux_laptop(Some(&[]), Some(3)), Some(false), "no battery at all");
        assert_eq!(linux_laptop(None, Some(10)), None, "nothing to read");
    }
}
