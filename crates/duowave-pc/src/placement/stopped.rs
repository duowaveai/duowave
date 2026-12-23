//! An update of a station's gateway over SSH with that gateway stopped (docs/plans/station-update-low-memory.md,
//! part 1): for a station that refuses this computer's archive because its running gateway leaves too little memory for
//! it (issue #20 of the public repository). The gateway gives that memory back only when it ends, and a version already
//! out cannot be taught to end first: the computer does it from outside.
//!
//! Every risky step is done by the station itself, by station-client/update-stopped.sh, away from the SSH session: the
//! stop, the copy of the old program in memory, the check of the new one, its start and the way back. The computer
//! looks first, starts it, writes the program when the station is ready, and reads how it goes. Whatever happens to
//! the link, the station ends with a gateway that runs.
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures::future::BoxFuture;
use sha2::{Digest, Sha256};
use tokio::time::Instant;

use super::moves::MovesService;
use super::payload::Payload;
use crate::stations::connect::station_connect::problem_of;
use crate::stations::connect::station_shell::StationShell;
use crate::updates::trial::Room;

/// The station's part, from the repository.
pub const SCRIPT: &str = include_str!("../../../../station-client/update-stopped.sh");
/// Where the script and the old program's copy lie while the update goes: memory.
const BACK: &str = "/tmp/duowave-back";
/// The look: the script from the command's input, nothing written on the station.
const LOOK: &str = "sh -s look";

/// Memory that comes back between the station's refusal and the look over SSH, besides the archive itself: buffers, a
/// cache. Within it «there is enough now» does not mean that there was enough then.
const SLACK_KB: u64 = 16 * 1024;

/// How long the steps may take.
#[derive(Debug, Clone, Copy)]
pub struct StoppedTiming {
    /// From the start to `ready`: the stop takes 15 s at most, the copy a few more.
    pub ready_ms: u64,
    /// From the new program sent to the end: its check, its start with a minute to answer, or the way back.
    pub end_ms: u64,
    pub poll_ms: u64,
    /// A lost link is tried again after this.
    pub again_ms: u64,
}

impl Default for StoppedTiming {
    fn default() -> StoppedTiming {
        StoppedTiming { ready_ms: 90_000, end_ms: 240_000, poll_ms: 1000, again_ms: 5000 }
    }
}

/// What the watch over a station's gateway asks for when the station refused its archive.
pub trait StoppedUpdates: Send + Sync {
    /// Whether this way is for this refusal. `named` — the station itself said that memory is the reason. None — it is
    /// not: the refusal stands as the station said it. Changes nothing on the station.
    fn helps<'a>(
        &'a self,
        address: &'a str,
        payload: &'a Payload,
        named: bool,
    ) -> BoxFuture<'a, Result<Option<Look>, String>>;

    /// Whether the station's sound card plays something now.
    fn playing<'a>(&'a self, address: &'a str) -> BoxFuture<'a, Result<bool, String>>;

    /// The update: ends once the new version answers, or with why it did not go.
    fn update<'a>(&'a self, address: &'a str, payload: &'a Payload) -> BoxFuture<'a, Result<(), String>>;
}

/// What the station says of itself (`update-stopped.sh look`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Look {
    pub machine: String,
    /// DuoWave's service is on it.
    pub service: bool,
    /// Who put it there: `pc`, `yam`, nothing for one installed by hand.
    pub managed: String,
    /// The program its service runs.
    pub bin: String,
    /// That program is there and in DuoWave's own folder.
    pub ours: bool,
    /// A version is on trial now.
    pub trying: bool,
    /// An update of this kind goes now.
    pub going: bool,
    /// Its sound card plays.
    pub playing: bool,
    pub old_kb: u64,
    /// What earlier updates left, removed by this one.
    pub left_kb: u64,
    pub free_kb: Option<u64>,
    pub available_kb: Option<u64>,
    pub reserve_kb: u64,
}

impl Look {
    fn read(said: &str) -> Look {
        let mut look = Look::default();
        for (name, value) in said.lines().filter_map(|line| line.trim().split_once('=')) {
            let (yes, number) = (value == "yes", value.parse::<u64>().ok());
            match name {
                "machine" => look.machine = value.into(),
                "service" => look.service = yes,
                "managed" => look.managed = value.into(),
                "bin" => look.bin = value.into(),
                "ours" => look.ours = yes,
                "trying" => look.trying = yes,
                "going" => look.going = yes,
                "playing" => look.playing = yes,
                "old_kb" => look.old_kb = number.unwrap_or(0),
                "left_kb" => look.left_kb = number.unwrap_or(0),
                "free_kb" => look.free_kb = number,
                "available_kb" => look.available_kb = number,
                "reserve_kb" => look.reserve_kb = number.unwrap_or(0),
                _ => {}
            }
        }
        look
    }

    /// The room as the station counted it when it refused: it held the archive, the look finds it gone.
    fn room(&self, new_kb: u64, archive_kb: u64) -> Room {
        Room {
            new_kb,
            old_kb: self.old_kb,
            free_kb: self.free_kb.map(|free| free + self.left_kb),
            available_kb: self.available_kb.map(|available| available.saturating_sub(archive_kb)),
            reserve_kb: self.reserve_kb,
        }
    }

    /// This way helps: a gateway of ours in its own place, nothing under way there, the disk has room for the new
    /// version in the old one's place, and memory is what the station lacked.
    fn helped(&self, new_kb: u64, archive_kb: u64, named: bool) -> bool {
        let ours = self.service && self.ours && self.managed != "yam" && self.machine == "aarch64";
        if !ours || self.trying || self.going {
            return false;
        }
        let room = self.room(new_kb, archive_kb);
        let disk = room.free_kb.is_some_and(|free| free >= room.disk_for_trial());
        let short = room.available_kb.is_some_and(|available| available < room.memory_for_trial() + SLACK_KB);
        disk && (named || short)
    }
}

/// How far the station is (`/tmp/duowave-back/state`).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stage {
    /// Stopping, checking, starting, putting the version before back.
    Going,
    /// It waits for the new program.
    Ready,
    /// The new version answers.
    Runs,
    /// The version before is back: why.
    Back(String),
    /// The version before runs from memory only: why.
    Lost(String),
}

impl Stage {
    fn read(said: &str) -> Option<Stage> {
        let mut words = said.split_whitespace();
        let state = words.next()?;
        let mut why = || words.next().unwrap_or_default().to_string();
        Some(match state {
            "ready" => Stage::Ready,
            "trying" | "done" => Stage::Runs,
            "back" => Stage::Back(why()),
            "lost" => Stage::Lost(why()),
            _ => Stage::Going,
        })
    }

    fn over(&self) -> bool {
        matches!(self, Stage::Runs | Stage::Back(_) | Stage::Lost(_))
    }
}

/// Why the new version did not stay, for people.
fn words(why: &str) -> String {
    match why {
        "memory" => crate::tr!(placement::update_stopped_memory),
        "disk" => crate::tr!(placement::update_stopped_disk),
        "link" => crate::tr!(placement::update_stopped_link),
        "damaged" => crate::tr!(placement::update_stopped_damaged),
        _ => crate::tr!(placement::update_stopped_crashed),
    }
}

/// The new program for a station: its bytes, their sum, its size.
struct Program {
    bytes: Vec<u8>,
    sha256: String,
    kb: u64,
}

impl Program {
    fn of(payload: &Payload) -> Result<Program, String> {
        let bytes = payload.program()?;
        Ok(Program { sha256: hex::encode(Sha256::digest(&bytes)), kb: (bytes.len() as u64).div_ceil(1024), bytes })
    }
}

/// One change of a station's gateway at a time: held while an update of this kind goes (`MovesService::start` asks).
pub(super) struct Going<'a>(&'a AtomicBool);

impl<'a> Going<'a> {
    pub(super) fn begin(flag: &'a AtomicBool) -> Option<Going<'a>> {
        (!flag.swap(true, Ordering::SeqCst)).then_some(Going(flag))
    }
}

impl Drop for Going<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

impl MovesService {
    async fn look_over_ssh(&self, address: &str) -> anyhow::Result<Look> {
        let shell = self.open(address).await?;
        let said = self.run_ok(shell.as_ref(), LOOK, Some(SCRIPT)).await;
        shell.close().await;
        Ok(Look::read(&said?))
    }

    async fn stopped_update(&self, address: &str, payload: &Payload) -> anyhow::Result<()> {
        let program = Program::of(payload).map_err(|error| anyhow::anyhow!(error))?;
        let version = payload.version.trim_start_matches('v');
        let shell = self.open(address).await?;
        let bin = Look::read(&self.run_ok(shell.as_ref(), LOOK, Some(SCRIPT)).await?).bin;
        // It goes into a command below; the look said it is in DuoWave's own folder.
        if !bin.chars().all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c)) {
            anyhow::bail!("not a path to write: {bin}");
        }
        let deliver = format!("mkdir -p {BACK} && cat > {BACK}/update.sh");
        self.run_ok(shell.as_ref(), &deliver, Some(SCRIPT)).await?;
        let start = format!("sh {BACK}/update.sh start '{version}' {} {}", program.sha256, program.kb);
        let started = shell.run(&start, None).await?;
        match started.code {
            0 => {}
            3 => anyhow::bail!(crate::tr!(placement::speaker_is_already)),
            code => anyhow::bail!("update-stopped.sh: {code} {}", started.stderr.trim()),
        }
        tracing::info!("placement: the station's gateway is stopped for its update to {version}");
        // From here the station goes on by itself, and so nothing below is an error of its own: only what it says.
        let timing = self.stopped_timing();
        let mut link = Link { moves: self, address, shell: Some(shell) };
        let mut stage = link.until(timing.ready_ms, |stage| *stage == Stage::Ready || stage.over()).await;
        if stage == Some(Stage::Ready) {
            let sent = link.send(&format!("{bin}.new"), &program.bytes).await;
            if let Err(error) = sent {
                tracing::warn!("placement: the new program did not reach the station: {error}");
                link.say(&format!(": > {BACK}/give-up")).await;
            }
            stage = link.until(timing.end_ms, Stage::over).await;
        }
        link.close().await;
        match stage {
            Some(Stage::Runs) => Ok(()),
            Some(Stage::Back(why)) => anyhow::bail!(words(&why)),
            Some(Stage::Lost(why)) => {
                anyhow::bail!("{} {}", words(&why), crate::tr!(placement::update_stopped_from_memory))
            }
            _ => anyhow::bail!(crate::tr!(placement::update_stopped_unknown)),
        }
    }
}

impl StoppedUpdates for MovesService {
    fn helps<'a>(
        &'a self,
        address: &'a str,
        payload: &'a Payload,
        named: bool,
    ) -> BoxFuture<'a, Result<Option<Look>, String>> {
        Box::pin(async move {
            let new_kb = Program::of(payload)?.kb;
            let look = self.look_over_ssh(address).await.map_err(|error| said(&error))?;
            let helped = look.helped(new_kb, (payload.archive.len() as u64).div_ceil(1024), named);
            tracing::info!(
                "placement: the station at {address} refused {}: {} — {look:?}",
                payload.version,
                if helped { "memory is short, it goes with its gateway stopped" } else { "not for memory" }
            );
            Ok(helped.then_some(look))
        })
    }

    fn playing<'a>(&'a self, address: &'a str) -> BoxFuture<'a, Result<bool, String>> {
        Box::pin(
            async move { self.look_over_ssh(address).await.map(|look| look.playing).map_err(|error| said(&error)) },
        )
    }

    fn update<'a>(&'a self, address: &'a str, payload: &'a Payload) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let Some(_going) = self.begin_stopped() else {
                return Err(crate::tr!(placement::move_is_already));
            };
            self.stopped_update(address, payload).await.map_err(|error| said(&error))
        })
    }
}

/// An SSH problem as people read it; anything else as it was said.
fn said(error: &anyhow::Error) -> String {
    super::setup::said_of(&problem_of(error))
}

/// The shell of an update under way: opened again when the link breaks, the station goes on meanwhile.
struct Link<'a> {
    moves: &'a MovesService,
    address: &'a str,
    shell: Option<Box<dyn StationShell>>,
}

impl Link<'_> {
    /// Reads the state until it is the one waited for; None when the time is up.
    async fn until(&mut self, ms: u64, enough: impl Fn(&Stage) -> bool) -> Option<Stage> {
        let timing = self.moves.stopped_timing();
        let deadline = Instant::now() + Duration::from_millis(ms);
        loop {
            let said = self.say(&format!("cat {BACK}/state")).await;
            let pause = if said.is_some() { timing.poll_ms } else { timing.again_ms };
            if let Some(stage) = said.as_deref().and_then(Stage::read).filter(|stage| enough(stage)) {
                return Some(stage);
            }
            if Instant::now() >= deadline {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(pause)).await;
        }
    }

    /// One command's output; None when the link is gone (the next call opens it again) or the command failed.
    async fn say(&mut self, command: &str) -> Option<String> {
        if self.shell.is_none() {
            self.shell = self.moves.open(self.address).await.ok();
        }
        match self.shell.as_ref()?.run(command, None).await {
            Ok(result) => (result.code == 0).then_some(result.stdout),
            Err(_) => {
                self.close().await;
                None
            }
        }
    }

    async fn send(&mut self, path: &str, bytes: &[u8]) -> anyhow::Result<()> {
        let Some(shell) = self.shell.as_ref() else { anyhow::bail!("no link") };
        let sent = shell.upload(path, bytes).await;
        if sent.is_err() {
            self.close().await;
        }
        sent
    }

    async fn close(&mut self) {
        if let Some(shell) = self.shell.take() {
            shell.close().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1024;

    /// The speaker of issue #20: 0.38.0 on it, 52 MB free of 238 while it held the archive, 35 MB free on the disk.
    fn issue_20() -> Look {
        Look::read(
            "machine=aarch64\nservice=yes\nmanaged=pc\nbin=/data/opt/duowave/bin/duowave\nours=yes\nold_kb=33792\n\
             left_kb=0\nfree_kb=35840\navailable_kb=71680\nreserve_kb=40960\n",
        )
    }

    #[test]
    fn the_speaker_of_issue_20_gets_its_update_this_way() {
        let look = issue_20();
        let room = look.room(34 * MB, 18 * MB);
        assert_eq!((room.available_kb, room.memory_for_trial()), (Some(52 * MB), 74 * MB), "as the speaker counted");
        assert!(look.helped(34 * MB, 18 * MB, false));
        // A look a little later finds some more memory free: it was short all the same.
        assert!(Look { available_kb: Some(100 * MB), ..look.clone() }.helped(34 * MB, 18 * MB, false));
    }

    #[test]
    fn another_reason_or_another_program_is_not_for_this_way() {
        let look = issue_20();
        let helped = |look: &Look| look.helped(34 * MB, 18 * MB, false);
        let plenty = Look { available_kb: Some(150 * MB), ..look.clone() };
        assert!(!helped(&plenty), "there was enough memory: the refusal is about something else");
        assert!(plenty.helped(34 * MB, 18 * MB, true), "the speaker itself named the reason");
        assert!(!helped(&Look { free_kb: Some(5 * MB), ..look.clone() }), "the disk is what lacks");
        assert!(!helped(&Look { trying: true, ..look.clone() }), "a version is on trial there");
        assert!(!helped(&Look { going: true, ..look.clone() }), "such an update goes already");
        assert!(!helped(&Look { managed: "yam".into(), ..look.clone() }), "YAM updates it");
        assert!(!helped(&Look { ours: false, ..look.clone() }), "a program from elsewhere");
        assert!(!helped(&Look { machine: "armv7l".into(), ..look }), "another machine");
        assert!(!helped(&Look::read("machine=aarch64\n")), "no DuoWave there");
    }

    #[test]
    fn the_states_of_the_script_are_read() {
        assert_eq!(Stage::read("ready\n"), Some(Stage::Ready));
        assert_eq!(Stage::read("trying\n"), Some(Stage::Runs));
        assert_eq!(Stage::read("done\n"), Some(Stage::Runs));
        assert_eq!(Stage::read("returning link\n"), Some(Stage::Going));
        assert_eq!(Stage::read("back crashed\n"), Some(Stage::Back("crashed".into())));
        assert_eq!(Stage::read("lost crashed\n"), Some(Stage::Lost("crashed".into())));
        assert_eq!(Stage::read(""), None);
        // Every state the script writes is one of these, and every way back has its words.
        for why in ["memory", "disk", "link", "damaged", "wrong", "crashed"] {
            assert!(SCRIPT.contains(&format!("back {why} ")), "{why}");
            assert!(!words(why).is_empty());
        }
    }

    /// The computer's side against the very script, run by the sh of this machine on a pretend station in a folder.
    #[cfg(unix)] // the station's script under sh: it runs on the station alone, Windows has no sh
    mod with_the_script {
        use std::os::unix::fs::PermissionsExt as _;
        use std::path::{Path, PathBuf};
        use std::sync::atomic::AtomicUsize;
        use std::sync::Arc;

        use super::*;
        use crate::placement::moves::tests::computer_over;
        use crate::placement::payload::{PayloadSource, STATION_PLATFORM};
        use crate::stations::connect::discovery::NoBanner;
        use crate::stations::connect::station_shell::{ShellOpener, ShellOptions, ShellResult};
        use crate::updates::testing::{program_answering, release_archive};

        struct Station {
            dir: tempfile::TempDir,
            /// Uploads that break the link midway, still to come.
            broken: AtomicUsize,
            opened: AtomicUsize,
        }

        impl Station {
            /// 0.38.0 on it and running; `starts` — whether what it is given starts and answers.
            fn new(starts: bool) -> Arc<Station> {
                let dir = tempfile::Builder::new().prefix("stopped-").tempdir().unwrap();
                let root = dir.path().to_path_buf();
                for folder in ["duowave/bin", "duowave/gateway", "proc", "tools"] {
                    std::fs::create_dir_all(root.join(folder)).unwrap();
                }
                let bin = root.join("duowave/bin/duowave");
                std::fs::write(&bin, program_answering("0.38.0")).unwrap();
                std::fs::write(root.join("old"), program_answering("0.38.0")).unwrap();
                std::fs::write(root.join("duowave/gateway-bin"), format!("{}\n", bin.display())).unwrap();
                std::fs::write(root.join("duowave/managed-by"), "pc\n").unwrap();
                std::fs::write(root.join("proc/meminfo"), "MemAvailable:   71680 kB\n").unwrap();
                std::fs::write(root.join("running"), "0.38.0\n").unwrap();
                let running = root.join("running").display().to_string();
                let old = if starts { "" } else { "| grep 0.38.0 " };
                let service = format!(
                    "#!/bin/sh\ncase $1 in\nstop) rm -f {running} ;;\nstart) {bin} version | cut -d' ' -f2 {old}> \
                     {running} ;;\nesac\nexit 0\n",
                    bin = bin.display()
                );
                std::fs::write(root.join("duowave/gateway.sh"), service).unwrap();
                std::fs::write(root.join("tools/uname"), "#!/bin/sh\necho aarch64\n").unwrap();
                let df = "#!/bin/sh\necho 'Filesystem 1K-blocks Used Available Use% Mounted on'\n\
                          echo '/dev/ubi0_5 87000 52000 35000 60% /data'\n";
                std::fs::write(root.join("tools/df"), df).unwrap();
                for file in ["duowave/bin/duowave", "tools/uname", "tools/df"] {
                    std::fs::set_permissions(root.join(file), std::fs::Permissions::from_mode(0o755)).unwrap();
                }
                Arc::new(Station { dir, broken: AtomicUsize::new(0), opened: AtomicUsize::new(0) })
            }

            fn file(&self, path: &str) -> PathBuf {
                self.dir.path().join(path)
            }

            fn runs(&self) -> String {
                std::fs::read_to_string(self.file("running")).unwrap_or_default().trim().to_string()
            }

            fn old_in_place(&self) -> bool {
                std::fs::read(self.file("duowave/bin/duowave")).ok() == std::fs::read(self.file("old")).ok()
            }

            async fn run(&self, command: &str, input: Option<&str>) -> ShellResult {
                use tokio::io::AsyncWriteExt as _;
                let inherited = std::env::var("PATH").unwrap_or_default();
                let back = self.file("back").display().to_string();
                let health = format!(
                    "echo \"{{\\\"build\\\":{{\\\"version\\\":\\\"$(cat {})\\\"}}}}\"",
                    self.file("running").display()
                );
                let mut child = tokio::process::Command::new("sh")
                    .args(["-c", &command.replace(BACK, &back)])
                    .env("PATH", format!("{}:{inherited}", self.file("tools").display()))
                    .env("DUOWAVE_DIR", self.file("duowave"))
                    .env("DUOWAVE_BACK", &back)
                    .env("DUOWAVE_PROC", self.file("proc"))
                    .env("DUOWAVE_HEALTH_CMD", health)
                    .env("DUOWAVE_HEALTH_WAIT_SECS", "1")
                    .env("DUOWAVE_UPLOAD_WAIT_SECS", "1")
                    .env("DUOWAVE_TRIAL_SECS", "0")
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .unwrap();
                let mut stdin = child.stdin.take().unwrap();
                stdin.write_all(input.unwrap_or_default().as_bytes()).await.unwrap();
                drop(stdin);
                let output = child.wait_with_output().await.unwrap();
                ShellResult {
                    code: output.status.code().unwrap_or(-1),
                    stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                    stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
                }
            }
        }

        struct Shell(Arc<Station>);

        impl StationShell for Shell {
            fn run<'a>(
                &'a self,
                command: &'a str,
                input: Option<&'a str>,
            ) -> BoxFuture<'a, anyhow::Result<ShellResult>> {
                Box::pin(async move { Ok(self.0.run(command, input).await) })
            }
            fn fingerprint(&self) -> &str {
                "SHA256:station"
            }
            fn close(&self) -> BoxFuture<'_, ()> {
                Box::pin(async {})
            }
            fn upload<'a>(&'a self, path: &'a str, bytes: &'a [u8]) -> BoxFuture<'a, anyhow::Result<()>> {
                Box::pin(async move {
                    let coming = format!("{path}.incoming");
                    let left = &self.0.broken;
                    if left.load(Ordering::SeqCst) > 0 {
                        left.fetch_sub(1, Ordering::SeqCst);
                        std::fs::write(coming, &bytes[..bytes.len() / 2]).unwrap();
                        anyhow::bail!("the link broke");
                    }
                    std::fs::write(&coming, bytes).unwrap();
                    std::fs::rename(coming, Path::new(path)).unwrap();
                    Ok(())
                })
            }
        }

        struct Opener(Arc<Station>);

        impl ShellOpener for Opener {
            fn banner<'a>(&'a self, _address: &'a str, _port: u16) -> BoxFuture<'a, Result<String, NoBanner>> {
                Box::pin(async { Ok("SSH-2.0-dropbear".into()) })
            }
            fn open<'a>(
                &'a self,
                _address: &'a str,
                _options: ShellOptions,
            ) -> BoxFuture<'a, anyhow::Result<Box<dyn StationShell>>> {
                self.0.opened.fetch_add(1, Ordering::SeqCst);
                let station = self.0.clone();
                Box::pin(async move { Ok(Box::new(Shell(station)) as Box<dyn StationShell>) })
            }
        }

        fn build(version: &str) -> Payload {
            Payload {
                archive: release_archive(version, STATION_PLATFORM, &program_answering(version)),
                signature: "checked by the loader".into(),
                version: version.into(),
                source: PayloadSource::BuiltIn,
            }
        }

        #[tokio::test]
        async fn the_new_version_runs_and_only_then_the_update_is_over() {
            let station = Station::new(true);
            let computer = computer_over(Arc::new(Opener(station.clone())));
            let payload = build("0.40.2");
            let helps = computer.moves.helps("127.0.0.1", &payload, true).await.unwrap();
            assert_eq!(helps.map(|look| (look.ours, look.free_kb)), Some((true, Some(35_000))));
            assert_eq!(station.runs(), "0.38.0", "the look changes nothing");
            assert!(!computer.moves.playing("127.0.0.1").await.unwrap());
            computer.moves.update("127.0.0.1", &payload).await.unwrap();
            assert_eq!(station.runs(), "0.40.2");
            assert!(!station.old_in_place());
            assert!(computer.moves.begin_stopped().is_some(), "the next change may go");
        }

        #[tokio::test]
        async fn a_link_that_breaks_leaves_the_version_before_and_says_so() {
            let station = Station::new(true);
            station.broken.store(1, Ordering::SeqCst);
            let computer = computer_over(Arc::new(Opener(station.clone())));
            let error = computer.moves.update("127.0.0.1", &build("0.40.2")).await.unwrap_err();
            assert_eq!(error, words("link"));
            assert_eq!((station.runs().as_str(), station.old_in_place()), ("0.38.0", true));
            assert!(station.opened.load(Ordering::SeqCst) >= 2, "opened again to read how it ended");
        }

        #[tokio::test]
        async fn a_version_that_does_not_start_gives_way_and_is_remembered() {
            let station = Station::new(false);
            let computer = computer_over(Arc::new(Opener(station.clone())));
            let error = computer.moves.update("127.0.0.1", &build("0.40.2")).await.unwrap_err();
            assert_eq!(error, words("crashed"));
            assert_eq!((station.runs().as_str(), station.old_in_place()), ("0.38.0", true));
            let mark = std::fs::read_to_string(station.file("duowave/trial-failed")).unwrap();
            let failed: crate::updates::trial::TrialFailed = serde_json::from_str(&mark).unwrap();
            assert_eq!((failed.version.as_str(), failed.crashed()), ("0.40.2", true));
        }

        #[tokio::test]
        async fn one_change_of_a_station_at_a_time() {
            let station = Station::new(true);
            let computer = computer_over(Arc::new(Opener(station.clone())));
            let _going = computer.moves.begin_stopped().unwrap();
            let error = computer.moves.update("127.0.0.1", &build("0.40.2")).await.unwrap_err();
            assert_eq!(error, crate::tr!(placement::move_is_already));
            assert_eq!(station.runs(), "0.38.0");
        }
    }
}
