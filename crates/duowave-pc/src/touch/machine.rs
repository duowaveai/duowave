//! Whether this computer takes ScreenWave, «Управление экраном» (docs/plans/touch.md, «Компьютер»;
//! docs/plans/touch-windows-linux.md, «Which computer fits»). The place a press goes to is found by Dexter-1, a small
//! model that runs here: through MLX on Apple silicon, through CUDA on an NVIDIA card. A computer with neither is told
//! what is missing before anything is downloaded.
//!
//! - A Mac: Apple silicon and macOS 14. The model holds about 2.5 GB of memory while it works, up to 3.7 GB for a
//!   moment as it thinks (measured on v0.1.4).
//! - Windows and Linux, x64: a card from GeForce GTX 16 and RTX 20 on — PyTorch's packages for CUDA 12.8, which
//!   Dexter's lockfile pins, have nothing for older ones — with a driver of CUDA 12. The weights alone take 4.4 GB of
//!   the card's memory. The limits of 8 GB there and of 16 GB of memory are an estimate until a card's own trial
//!   answer replaces them. On Wayland the Linux has to be new enough for Dexter's program that sees the screen there.
//!
//! Who finds the place is one answer, `Machine::aim`: what is installed, whether a server is kept and how a session
//! opens follow from it, never from «is Dexter-1 here». So a way with no card, a seeing model asked by requests, joins
//! as one more arm of `Aim`, and the compiler names every place it has to fill.

use std::sync::Arc;

use serde::Serialize;

use super::catalog::{Model, DEXTER_1};
use crate::voice_lab::platform::{nvidia_cards, os_name, NvidiaCard, OsName, Probe, PROBE_TIMEOUT_MS};

/// Limits in MB: under `least` it does not run, under `easy` only with «Включить всё равно».
struct Limits {
    least: u64,
    easy: u64,
}

/// A Mac's memory, 8 and 16 GB: macOS names all of it.
const MAC_MEMORY: Limits = Limits { least: 8 * 1024, easy: 16 * 1024 };
/// The same 8 and 16 GB elsewhere: Windows and Linux name less than is on the box, as the firmware and a built-in
/// graphics chip keep a part.
const PC_MEMORY: Limits = Limits { least: 7 * 1024, easy: 14 * 1024 };
/// The card's own memory, 6 and 8 GB, as nvidia-smi names them (8188 for a card of 8 GB).
const CARD_MEMORY: Limits = Limits { least: 5_700, easy: 7_500 };
/// Dexter-1's server on a Mac needs macOS 14 (MLX's packages at its pin).
const MACOS_LEAST: u32 = 14;
/// The oldest generation PyTorch 2.10's packages for CUDA 12.8 run on that a home has: Turing (GTX 16, RTX 20).
const GENERATION_LEAST: (u32, u32) = (7, 5);
/// The oldest drivers of CUDA 12.x (NVIDIA's table «minor version compatibility»).
const DRIVER_LEAST_WINDOWS: (u32, u32) = (528, 33);
const DRIVER_LEAST_LINUX: (u32, u32) = (525, 60);
/// What Dexter's program for Wayland asks of the system's C library (catalog.rs, `WAYLAND_X64`): Ubuntu 24.04, Debian
/// 13 and Fedora 40 have it, Ubuntu 22.04 and Debian 12 do not.
const GLIBC_LEAST: (u32, u32) = (2, 38);
/// A Dexter server elsewhere, for checks only: a computer with no card runs the client alone and asks that server
/// (docs/plans/touch-windows-linux.md, step 7). Its whole address, as Dexter takes it: `ws://10.0.2.2:8106/ws`.
const SERVER_ENV: &str = "DUOWAVE_TOUCH_SERVER";

/// What this computer lacks for Dexter-1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Lack {
    /// A Mac with an Intel processor.
    AppleSilicon,
    /// macOS before 14.
    MacOs,
    /// Windows or Linux with no NVIDIA card.
    Card,
    /// A card of a generation PyTorch no longer builds for.
    OldCard,
    CardMemory,
    /// NVIDIA's driver is older than CUDA 12, does not work, or is not installed.
    Driver,
    Memory,
    /// A Linux too old for Dexter's program for Wayland; an X11 session needs none.
    OldLinux,
}

/// Whether this computer takes ScreenWave. On the page: `fit` and `lack`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "fit", content = "lack", rename_all = "camelCase")]
pub enum Fit {
    Fits,
    /// It runs, but barely: on only when the person said so.
    Tight(Lack),
    No(Lack),
}

/// Where Dexter-1 runs on this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    /// Apple silicon, through MLX.
    Mlx,
    /// The NVIDIA card of this number, as nvidia-smi counts them.
    Cuda(u32),
}

impl Device {
    /// The kind of it, for the event log.
    pub fn kind(self) -> &'static str {
        match self {
            Device::Mlx => "mlx",
            Device::Cuda(_) => "cuda",
        }
    }

    /// As the model's programs name it. A card is always their first one: they are shown no other (server.rs,
    /// `env_of`).
    pub fn torch(self) -> &'static str {
        match self {
            Device::Mlx => "mlx",
            Device::Cuda(_) => "cuda:0",
        }
    }
}

/// Who finds the place a press goes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Aim {
    /// A model on this computer: DuoWave installs it and keeps its server.
    Here(&'static Model, Device),
    /// Dexter's server behind an address, for checks only (`DUOWAVE_TOUCH_SERVER`): only the client is installed here.
    At(Arc<str>),
}

/// The card Dexter-1 would run on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    /// «NVIDIA GeForce RTX 4070».
    pub name: String,
    /// Whole gigabytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_gb: Option<u64>,
    #[serde(skip)]
    index: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Machine {
    /// «Apple M4 Max», «AMD Ryzen 7 5800X».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chip: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<Card>,
    /// Whole gigabytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_gb: Option<u64>,
    #[serde(flatten)]
    pub fit: Fit,
    #[serde(skip)]
    server: Option<Arc<str>>,
}

impl Machine {
    /// Who finds the place here; None — nobody can (a tight computer: until the person said so), and `why_not` says
    /// what is missing.
    pub fn aim(&self, tight_ok: bool) -> Option<Aim> {
        if let Some(server) = &self.server {
            return Some(Aim::At(server.clone()));
        }
        let runs = match self.fit {
            Fit::Fits => true,
            Fit::Tight(_) => tight_ok,
            Fit::No(_) => false,
        };
        let device = self.card.as_ref().map_or(Device::Mlx, |card| Device::Cuda(card.index));
        runs.then_some(Aim::Here(&DEXTER_1, device))
    }

    /// Why ScreenWave cannot run here, in the words of `lang`; None — it can.
    pub fn why_not(&self, tight_ok: bool, lang: &str) -> Option<String> {
        if self.aim(tight_ok).is_some() {
            return None;
        }
        let words = crate::talk::pack::of(lang).screen;
        let of = |line: &str, gb: Option<u64>| {
            crate::talk::pack::fill(line, &[("memory", &gb.unwrap_or_default().to_string())])
        };
        Some(match self.fit {
            Fit::Fits => return None,
            Fit::Tight(Lack::CardMemory) => {
                of(words.card_memory_tight, self.card.as_ref().and_then(|card| card.memory_gb))
            }
            Fit::Tight(_) => of(words.memory_tight, self.memory_gb),
            Fit::No(lack) => match lack {
                Lack::AppleSilicon => words.not_apple_silicon,
                Lack::MacOs => words.old_macos,
                Lack::Card => words.no_card,
                Lack::OldCard => words.old_card,
                Lack::CardMemory => words.card_memory_low,
                Lack::Driver => words.old_driver,
                Lack::Memory => words.memory_low,
                Lack::OldLinux => words.old_linux,
            }
            .to_string(),
        })
    }
}

/// This computer now.
pub async fn read(probe: &dyn Probe) -> Machine {
    let os = os_name(&probe.platform());
    let machine = match os {
        OsName::Darwin => mac(probe).await,
        _ => pc(probe, os).await,
    };
    let server = probe.env(SERVER_ENV).map(|server| server.trim().to_string()).filter(|server| !server.is_empty());
    match server {
        Some(server) => Machine { fit: Fit::Fits, server: Some(server.into()), ..machine },
        None => machine,
    }
}

async fn mac(probe: &dyn Probe) -> Machine {
    let ask = |name: &'static str| async move {
        let answer = probe.run("/usr/sbin/sysctl", &["-n", name], PROBE_TIMEOUT_MS).await;
        let text = answer.stdout.trim().to_string();
        (answer.ok() && !text.is_empty()).then_some(text)
    };
    let (chip, arm64, system) =
        tokio::join!(ask("machdep.cpu.brand_string"), ask("hw.optional.arm64"), ask("kern.osproductversion"));
    let memory = probe.total_mb();
    let old = system.as_deref().and_then(version).is_some_and(|(major, _)| major < MACOS_LEAST);
    let fit = match () {
        _ if arm64.as_deref() != Some("1") => Fit::No(Lack::AppleSilicon),
        _ if old => Fit::No(Lack::MacOs),
        _ => MAC_MEMORY.of(memory, Lack::Memory).unwrap_or(Fit::Fits),
    };
    Machine { chip, card: None, memory_gb: whole_gb(memory), fit, server: None }
}

async fn pc(probe: &dyn Probe, os: OsName) -> Machine {
    let (cards, chip) = tokio::join!(nvidia_cards(probe), chip(probe, os));
    let memory = probe.total_mb();
    let broken = cards.is_none();
    let card = best(cards.unwrap_or_default());
    let fit = match &card {
        // Dexter's packages are x64's, and so are NVIDIA's own for a home computer.
        _ if probe.arch() != "x64" => Fit::No(Lack::Card),
        None if broken || undriven(probe, os).await => Fit::No(Lack::Driver),
        None => Fit::No(Lack::Card),
        Some(card) => match of_card(card, memory, os) {
            Fit::Fits | Fit::Tight(_) if too_old_for_wayland(probe, os).await => Fit::No(Lack::OldLinux),
            fit => fit,
        },
    };
    Machine {
        chip,
        card: card.map(|card| Card {
            memory_gb: card.memory_mb.and_then(whole_gb),
            name: card.name,
            index: card.index,
        }),
        memory_gb: whole_gb(memory),
        fit,
        server: None,
    }
}

/// The verdict on a card. What the person cannot change comes first: a new driver for a card too old would be in vain.
fn of_card(card: &NvidiaCard, memory: u64, os: OsName) -> Fit {
    let driver_least = if os == OsName::Win32 { DRIVER_LEAST_WINDOWS } else { DRIVER_LEAST_LINUX };
    let of_the_card = card.memory_mb.and_then(|mb| CARD_MEMORY.of(mb, Lack::CardMemory));
    let of_memory = PC_MEMORY.of(memory, Lack::Memory);
    if too_old(card) {
        return Fit::No(Lack::OldCard);
    }
    for limit in [of_the_card, of_memory] {
        if let Some(no @ Fit::No(_)) = limit {
            return no;
        }
    }
    // A driver whose version is not read is not refused: the trial answer after the install tells.
    if card.driver.as_deref().and_then(version).is_some_and(|driver| driver < driver_least) {
        return Fit::No(Lack::Driver);
    }
    of_the_card.or(of_memory).unwrap_or(Fit::Fits)
}

/// Of several cards, one of a generation that runs, then the one with the most memory, then the first.
fn best(cards: Vec<NvidiaCard>) -> Option<NvidiaCard> {
    cards.into_iter().max_by_key(|card| (!too_old(card), card.memory_mb, std::cmp::Reverse(card.index)))
}

fn too_old(card: &NvidiaCard) -> bool {
    card.generation.is_some_and(|generation| generation < GENERATION_LEAST)
}

/// A card of NVIDIA's with no driver of NVIDIA's: a fresh Linux runs it on its own driver, which has no CUDA and no
/// nvidia-smi. Windows brings NVIDIA's driver by itself.
async fn undriven(probe: &dyn Probe, os: OsName) -> bool {
    if os != OsName::Linux {
        return false;
    }
    let listed = probe.run("lspci", &["-n", "-d", "10de:"], PROBE_TIMEOUT_MS).await;
    listed.ok() && !listed.stdout.trim().is_empty()
}

/// Whether this is a Wayland session, as Dexter tells it (session.rs, `spec_of`), on a Linux that Dexter's program for it
/// does not start on. One that does not name its C library's version is not refused.
async fn too_old_for_wayland(probe: &dyn Probe, os: OsName) -> bool {
    let wayland = match probe.env("XDG_SESSION_TYPE").as_deref() {
        Some("wayland") => true,
        Some("x11") => false,
        _ => probe.env("WAYLAND_DISPLAY").is_some_and(|display| !display.is_empty()),
    };
    if os != OsName::Linux || !wayland {
        return false;
    }
    let told = probe.run("getconf", &["GNU_LIBC_VERSION"], PROBE_TIMEOUT_MS).await;
    told.stdout.trim().strip_prefix("glibc ").and_then(version).is_some_and(|glibc| glibc < GLIBC_LEAST)
}

/// The processor's name: `/proc/cpuinfo` on Linux, the registry on Windows.
async fn chip(probe: &dyn Probe, os: OsName) -> Option<String> {
    const KEY: &str = r"HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0";
    if os != OsName::Win32 {
        return probe.cpus().1.filter(|name| !name.is_empty());
    }
    let answer = probe.run("reg", &["query", KEY, "/v", "ProcessorNameString"], PROBE_TIMEOUT_MS).await;
    let (_, name) = answer.stdout.split_once("REG_SZ")?;
    let name = name.lines().next()?.trim();
    (!name.is_empty()).then(|| name.to_string())
}

impl Limits {
    /// The verdict on `mb` of memory; None — enough. 0 — the system did not say: not refused for it.
    fn of(&self, mb: u64, lack: Lack) -> Option<Fit> {
        match mb {
            0 => None,
            mb if mb < self.least => Some(Fit::No(lack)),
            mb if mb < self.easy => Some(Fit::Tight(lack)),
            _ => None,
        }
    }
}

fn whole_gb(mb: u64) -> Option<u64> {
    (mb > 0).then(|| mb.div_ceil(1024))
}

/// The first two numbers of a version: `550.54.14`, `14.5`, `27`.
fn version(text: &str) -> Option<(u32, u32)> {
    let mut parts = text.trim().split('.');
    let major = parts.next()?.parse().ok()?;
    Some((major, parts.next().and_then(|minor| minor.parse().ok()).unwrap_or(0)))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::voice_lab::platform::tests::Computer;

    const LIST: &str = "nvidia-smi --query-gpu=index,name,memory.total,driver_version";
    const GENERATIONS: &str = "nvidia-smi --query-gpu=index,compute_cap";

    fn mac(arm64: &'static str, system: &'static str) -> Computer {
        Computer::new("darwin")
            .arch("arm64")
            .ram(36_864)
            .answer("/usr/sbin/sysctl -n machdep.cpu.brand_string", Some("Apple M4 Max\n"))
            .answer("/usr/sbin/sysctl -n hw.optional.arm64", Some(arm64))
            .answer("/usr/sbin/sysctl -n kern.osproductversion", Some(system))
    }

    /// A Windows computer with these cards.
    fn windows(cards: &'static str, generations: Option<&'static str>) -> Computer {
        Computer::new("win32")
            .ram(16_200)
            .answer(LIST, Some(cards))
            .answer(GENERATIONS, generations)
            .answer("reg query", Some("\r\nHKEY…\r\n    ProcessorNameString    REG_SZ    AMD Ryzen 7 5800X\r\n\r\n"))
    }

    /// Dexter-1 on this device, or what the page is told.
    async fn told(computer: Computer) -> serde_json::Value {
        serde_json::to_value(read(&computer).await).unwrap()
    }

    #[tokio::test]
    async fn a_mac_takes_it_with_apple_silicon_macos_14_and_memory() {
        let machine = read(&mac("1\n", "14.0\n")).await;
        assert_eq!(machine.aim(false), Some(Aim::Here(&DEXTER_1, Device::Mlx)));
        assert_eq!((machine.chip.as_deref(), machine.memory_gb), (Some("Apple M4 Max"), Some(36)));
        assert_eq!(read(&mac("0\n", "14.0\n")).await.fit, Fit::No(Lack::AppleSilicon));
        assert_eq!(read(&mac("1\n", "13.7.8\n")).await.fit, Fit::No(Lack::MacOs));
        assert_eq!(read(&mac("1\n", "15.2\n").ram(16_384)).await.fit, Fit::Fits);
        assert_eq!(read(&mac("1\n", "15.2\n").ram(8_192)).await.fit, Fit::Tight(Lack::Memory));
        assert_eq!(read(&mac("1\n", "15.2\n").ram(4_096)).await.fit, Fit::No(Lack::Memory));
    }

    #[tokio::test]
    async fn windows_takes_it_with_a_fitting_card() {
        let machine = read(&windows("0, NVIDIA GeForce RTX 4060, 8188, 566.36\n", Some("0, 8.9\n"))).await;
        assert_eq!(machine.aim(false), Some(Aim::Here(&DEXTER_1, Device::Cuda(0))));
        assert_eq!(machine.why_not(false, "ru"), None);
        assert_eq!(
            serde_json::to_value(&machine).unwrap(),
            serde_json::json!({
                "chip": "AMD Ryzen 7 5800X",
                "card": {"name": "NVIDIA GeForce RTX 4060", "memoryGb": 8},
                "memoryGb": 16,
                "fit": "fits",
            })
        );
    }

    #[tokio::test]
    async fn a_card_that_does_not_fit_names_what_is_missing() {
        let of = |cards, generations| async move { read(&windows(cards, generations)).await.fit };
        let old = of("0, NVIDIA GeForce GTX 1060 6GB, 6144, 472.12\n", Some("0, 6.1\n")).await;
        assert_eq!(old, Fit::No(Lack::OldCard), "a new driver would not help an old card");
        let driver = of("0, NVIDIA GeForce RTX 3060, 12288, 472.12\n", None).await;
        assert_eq!(driver, Fit::No(Lack::Driver));
        let small = of("0, NVIDIA GeForce RTX 3050 Laptop GPU, 4096, 566.36\n", Some("0, 8.6\n")).await;
        assert_eq!(small, Fit::No(Lack::CardMemory));
        let tight = of("0, NVIDIA GeForce RTX 2060, 6144, 566.36\n", Some("0, 7.5\n")).await;
        assert_eq!(tight, Fit::Tight(Lack::CardMemory));
        let unknown = of("0, NVIDIA GeForce RTX 3060, 12288, 566.36\n", None).await;
        assert_eq!(unknown, Fit::Fits, "a generation not told is left to the trial answer");
    }

    #[tokio::test]
    async fn the_best_of_two_cards_is_taken() {
        let two = "0, NVIDIA GeForce GTX 1080 Ti, 11264, 566.36\n1, NVIDIA GeForce RTX 3070, 8192, 566.36\n";
        let machine = read(&windows(two, Some("0, 6.1\n1, 8.6\n"))).await;
        assert_eq!(machine.aim(false), Some(Aim::Here(&DEXTER_1, Device::Cuda(1))));
    }

    #[tokio::test]
    async fn a_computer_with_no_card_is_told_so_and_one_with_no_driver_too() {
        let bare = Computer::new("win32").ram(16_200);
        assert_eq!(told(bare).await, serde_json::json!({"memoryGb": 16, "fit": "no", "lack": "card"}));
        let arm = windows("0, NVIDIA GeForce RTX 4060, 8188, 566.36\n", None).arch("arm64");
        assert_eq!(read(&arm).await.fit, Fit::No(Lack::Card));
        let linux = || Computer::new("linux").ram(32_000);
        assert_eq!(read(&linux()).await.fit, Fit::No(Lack::Card));
        let nouveau = linux().answer("lspci -n -d 10de:", Some("01:00.0 0300: 10de:2504 (rev a1)\n"));
        assert_eq!(read(&nouveau).await.fit, Fit::No(Lack::Driver));
        // nvidia-smi is here: it cannot reach its driver, or the driver sees no card.
        let smi = |code| Computer::new("win32").ram(16_200).fail(LIST, code);
        assert_eq!(read(&smi(9)).await.fit, Fit::No(Lack::Driver));
        assert_eq!(read(&smi(6)).await.fit, Fit::No(Lack::Card));
    }

    #[tokio::test]
    async fn wayland_asks_for_a_newer_linux() {
        let linux = |glibc: &'static str, session: &'static [(&'static str, &'static str)]| {
            let computer = Computer::new("linux")
                .ram(32_000)
                .answer(LIST, Some("0, NVIDIA GeForce RTX 4060, 8188, 570.133.07\n"))
                .answer(GENERATIONS, Some("0, 8.9\n"))
                .answer("getconf GNU_LIBC_VERSION", Some(glibc));
            session.iter().fold(computer, |computer, (name, value)| computer.var(name, value))
        };
        const WAYLAND: &[(&str, &str)] = &[("XDG_SESSION_TYPE", "wayland"), ("WAYLAND_DISPLAY", "wayland-0")];
        const X11: &[(&str, &str)] = &[("XDG_SESSION_TYPE", "x11"), ("WAYLAND_DISPLAY", "wayland-0")];
        for (glibc, session, fit) in [
            ("glibc 2.39\n", WAYLAND, Fit::Fits),
            ("glibc 2.35\n", WAYLAND, Fit::No(Lack::OldLinux)),
            ("glibc 2.35\n", &[("WAYLAND_DISPLAY", "wayland-0")], Fit::No(Lack::OldLinux)),
            ("glibc 2.35\n", X11, Fit::Fits),
            ("", WAYLAND, Fit::Fits),
        ] {
            assert_eq!(read(&linux(glibc, session)).await.fit, fit, "{glibc} {session:?}");
        }
    }

    #[tokio::test]
    async fn little_memory_beside_a_good_card() {
        let of = |mb| async move {
            let card = windows("0, NVIDIA GeForce RTX 4070, 12282, 566.36\n", Some("0, 8.9\n"));
            read(&card.ram(mb)).await.fit
        };
        assert_eq!(of(15_100).await, Fit::Fits, "16 GB, a part of it the firmware's");
        assert_eq!(of(7_900).await, Fit::Tight(Lack::Memory));
        assert_eq!(of(4_000).await, Fit::No(Lack::Memory));
    }

    #[tokio::test]
    async fn a_server_elsewhere_needs_no_card() {
        let vm = Computer::new("win32").arch("arm64").ram(8_000).var(SERVER_ENV, " ws://10.0.2.2:8106/ws ");
        let machine = read(&vm).await;
        assert_eq!(machine.aim(false), Some(Aim::At("ws://10.0.2.2:8106/ws".into())));
        assert_eq!(machine.why_not(false, "en"), None);
    }

    #[tokio::test]
    async fn a_tight_computer_runs_only_when_the_person_said_so() {
        let tight = read(&mac("1\n", "15.2\n").ram(8_192)).await;
        let said = crate::talk::pack::of("ru").screen.memory_tight.replace("{memory}", "8");
        assert_eq!(tight.why_not(false, "ru"), Some(said));
        assert_eq!(tight.aim(true), Some(Aim::Here(&DEXTER_1, Device::Mlx)));
        let card = read(&windows("0, NVIDIA GeForce RTX 2060, 6144, 566.36\n", Some("0, 7.5\n"))).await;
        let said = crate::talk::pack::of("en").screen.card_memory_tight.replace("{memory}", "6");
        assert_eq!(card.why_not(false, "en"), Some(said));
        let low = read(&mac("1\n", "15.2\n").ram(4_096)).await;
        assert_eq!(low.why_not(true, "en").as_deref(), Some(crate::talk::pack::of("en").screen.memory_low));
    }

    /// Every lack has words of its own, in every language of the packs built in.
    #[test]
    fn every_lack_has_its_own_words() {
        for lang in ["ru", "en"] {
            let lacks = [
                Lack::AppleSilicon,
                Lack::MacOs,
                Lack::Card,
                Lack::OldCard,
                Lack::CardMemory,
                Lack::Driver,
                Lack::Memory,
                Lack::OldLinux,
            ];
            let machine = |lack| Machine { chip: None, card: None, memory_gb: None, fit: Fit::No(lack), server: None };
            let said: std::collections::BTreeSet<String> =
                lacks.iter().filter_map(|lack| machine(*lack).why_not(true, lang)).collect();
            assert_eq!(said.len(), lacks.len(), "{lang}: {said:?}");
        }
    }
}
