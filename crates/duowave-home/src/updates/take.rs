//! An update of the station put in by a process of its own (docs/plans/station-update-low-memory.md, part 2).
//!
//! The gateway that received the archive holds 40–100 MB, and the heavier a version is, the less room it leaves for the
//! one that would repair it (public issue 20). So it only receives and checks the archive, writes an `Order` and becomes
//! `duowave serve --take-update <order>` — exec, the same process for the station's service, which knows its gateway by
//! `serve`. That process has no database, no apps and no server: it counts the room with the heavy gateway gone, unpacks
//! the new program into memory, asks it its version, writes the trial's mark and becomes it (`updates::trial`). Whatever
//! fails, it becomes the program on the disk again, and that gateway tells why (`NotTaken`, in /health for the computer).
//! Should it be killed itself, the service starts the program on the disk, which finds the order still there.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::incoming::Mapped;
use super::{install, trial};
use crate::placement::station_fs::{self, StationFs};

/// The option of `duowave serve` that makes it this process.
pub const OPTION: &str = "--take-update";
/// What a gateway of this build holds once it serves, KB: the small process counts it as taken.
pub const GATEWAY_KB: u64 = 48 * 1024;

/// What the gateway that received an update leaves for the process that puts it in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Order {
    pub version: String,
    /// The archive, its signature and release checked already.
    pub archive: PathBuf,
    /// What stays for the system and Alice, KB.
    pub reserve_kb: u64,
    /// What the station's apps held, KB: whether the trial starts them.
    pub apps_kb: u64,
    /// The household's language, for what the unpacking may say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

/// Why an update was not put in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "reason")]
pub enum Why {
    Memory {
        room: trial::Room,
    },
    Disk {
        room: trial::Room,
    },
    /// The new program did not unpack, or did not answer as itself.
    Program {
        said: String,
    },
    /// The process that puts it in ended midway.
    Cut,
}

impl Why {
    /// For a program to read; `memory` is `placement::peer::SHORT_OF_MEMORY`.
    pub fn reason(&self) -> &'static str {
        match self {
            Why::Memory { .. } => crate::placement::peer::SHORT_OF_MEMORY,
            Why::Disk { .. } => "disk",
            Why::Program { .. } => "program",
            Why::Cut => "cut",
        }
    }

    /// For people.
    pub fn text(&self) -> String {
        match self {
            Why::Memory { room } => room.no_memory(),
            Why::Disk { room } => room.no_room(),
            Why::Program { said } => said.clone(),
            Why::Cut => crate::tr!(services::update_was_cut),
        }
    }
}

/// The last update that was not put in, until the next one or a restart of the station.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotTaken {
    pub version: String,
    /// RFC 3339.
    pub at: String,
    pub why: Why,
    /// The gateway that started after it wrote it down (`hub.update`): once, however often it starts again.
    #[serde(default)]
    pub told: bool,
}

impl NotTaken {
    pub fn new(version: &str, why: Why) -> NotTaken {
        NotTaken { version: version.to_string(), at: crate::utils::time::now_iso(), why, told: false }
    }
}

/// The order at `path` carried out: the program to become, and whether it is a trial from memory.
pub fn take(fs: &StationFs, path: &Path) -> (PathBuf, bool) {
    let disk = fs.program_on_disk();
    let order: Order = match std::fs::read(path)
        .map_err(|error| error.to_string())
        .and_then(|text| serde_json::from_slice(&text).map_err(|error| error.to_string()))
    {
        Ok(order) => order,
        Err(error) => {
            tracing::warn!("update: the order {} does not read: {error}", path.display());
            return (disk, false);
        }
    };
    crate::locale::text::remember_household(order.language.clone());
    let taken = put_in(fs, &order, &disk);
    let _ = std::fs::remove_file(&order.archive);
    let next = match taken {
        Ok(Some(program)) => (program, true),
        Ok(None) => (disk, false),
        Err(why) => {
            tracing::warn!("update {}: not put in: {}", order.version, why.text());
            fs.set_not_taken(&NotTaken::new(&order.version, why));
            (disk, false)
        }
    };
    let _ = std::fs::remove_file(path);
    next
}

/// The new program in memory with its trial's mark (Some), or in its place on the disk (None).
fn put_in(fs: &StationFs, order: &Order, disk: &Path) -> Result<Option<PathBuf>, Why> {
    let failed = |said: String| Why::Program { said };
    let archive = Mapped::open(&order.archive).map_err(|error| failed(error.to_string()))?;
    let here = trial::Room::on_station(fs, &archive, disk, order.reserve_kb).map_err(failed)?;
    let archive_kb = (archive.len() as u64).div_ceil(1024);
    let with_apps = here.with_gateway(archive_kb, GATEWAY_KB + order.apps_kb);
    let without = here.with_gateway(archive_kb, GATEWAY_KB);
    tracing::info!(
        "update {}: {} MB of memory without the gateway, the new program takes {} MB",
        order.version,
        here.available_kb.unwrap_or(0) / 1024,
        here.new_kb / 1024
    );
    match with_apps.way() {
        trial::Way::Trial => begin_trial(fs, order, &archive, disk, false, &here),
        trial::Way::Beside => beside(fs, order, &archive, disk),
        trial::Way::PauseApps if without.memory_fits() => {
            tracing::warn!(
                "update {}: memory is short for the trial, the station's apps are off for it",
                order.version
            );
            begin_trial(fs, order, &archive, disk, true, &here)
        }
        trial::Way::PauseApps => Err(Why::Memory { room: without }),
        trial::Way::NoRoom => Err(Why::Disk { room: here }),
    }
}

/// As before the trial: the new program written beside the one on the disk, which stays as `.previous` — the safety
/// net's way back (station-client/gateway.sh) — until the new one has run ten minutes.
fn beside(fs: &StationFs, order: &Order, archive: &[u8], disk: &Path) -> Result<Option<PathBuf>, Why> {
    let previous = install::replace_from_archive(disk, archive, "duowave").map_err(|said| Why::Program { said })?;
    fs.mark_updated(&order.version);
    tracing::info!("update {} installed beside the one before ({})", order.version, previous.display());
    Ok(None)
}

/// The new program into memory, asked its version, its mark written: this process becomes it, and the program on the
/// disk stays the way back (src/updates/trial.rs).
fn begin_trial(
    fs: &StationFs,
    order: &Order,
    archive: &[u8],
    disk: &Path,
    apps_paused: bool,
    room: &trial::Room,
) -> Result<Option<PathBuf>, Why> {
    let version = &order.version;
    let target = fs.trial_dir().join(format!("duowave-{version}"));
    let (_, sha256) = install::unpack_to(archive, "duowave", &target)
        .map_err(|error| Why::Program { said: crate::tr!(services::new_version_did_not, error = error) })?;
    if let Err(problem) = install::answers_version(&target, version, trial::ANSWER_WAIT) {
        let _ = std::fs::remove_file(&target);
        return match problem {
            // Programs are not run from memory here: the update goes beside the old program, if the disk allows.
            install::NotAnswered::NotRun(why) if room.free_kb.unwrap_or(u64::MAX) >= room.disk_beside() => {
                tracing::warn!("update {version}: no trial from memory ({why}) — beside the one before");
                beside(fs, order, archive, disk)
            }
            problem => Err(Why::Program { said: crate::tr!(services::new_version_failed, why = problem.message()) }),
        };
    }
    // The program on the disk is the way back now: the one kept before it, and the mark that named it, go.
    let _ = std::fs::remove_file(install::previous_of(disk));
    let _ = std::fs::remove_file(fs.path(station_fs::UPDATED));
    let target = std::fs::canonicalize(&target).unwrap_or(target);
    let mark = trial::Trying {
        version: version.clone(),
        program: target.clone(),
        sha256,
        started: trial::now_seconds(),
        boot: fs.boot_id(),
        apps_paused,
    };
    if let Err(said) = fs.set_trial(&mark) {
        let _ = std::fs::remove_file(&target);
        return Err(Why::Program { said });
    }
    fs.clear_trial_failed();
    tracing::info!(
        "update {version}: tried from memory for {} minutes; the program on the disk stays the way back",
        trial::TRIAL.as_secs() / 60
    );
    Ok(Some(target))
}

/// `duowave serve --take-update <order>`: returns only when no program could be started, and then the station's service
/// starts the one on the disk.
pub fn run(order: &Path) -> std::io::Error {
    let fs = StationFs::real();
    let serve = ["serve".to_string()];
    let (program, trial) = take(&fs, order);
    let error = install::become_program(&program, &serve);
    if !trial {
        return error;
    }
    tracing::warn!("update: {} did not start: {error}", program.display());
    if let Some(mark) = fs.trial() {
        fs.set_not_taken(&NotTaken::new(&mark.version, Why::Program { said: format!("restart: {error}") }));
    }
    fs.clear_trial();
    let _ = std::fs::remove_file(&program);
    install::become_program(&fs.program_on_disk(), &serve)
}

#[cfg(all(test, unix))] // the station's own update (Linux): the programs here are scripts, which Windows does not run
mod tests {
    use super::super::feed::platform_key;
    use super::super::testing::{program_answering, release_archive, Station};
    use super::*;

    const MB: u64 = 1024;

    /// The order for `program` on this station, as the gateway leaves it.
    fn order(station: &Station, program: &[u8], apps_kb: u64) -> (StationFs, PathBuf) {
        let fs = StationFs::at(station.root.path());
        std::fs::create_dir_all(fs.updates_dir()).unwrap();
        let archive = fs.updates_dir().join("archive-1");
        std::fs::write(&archive, release_archive("99.0.0", &platform_key(), program)).unwrap();
        let order = Order { version: "99.0.0".into(), archive, reserve_kb: 40 * MB, apps_kb, language: None };
        std::fs::write(fs.update_order(), serde_json::to_vec(&order).unwrap()).unwrap();
        let path = fs.update_order();
        (fs, path)
    }

    /// Nothing of the update is left in memory but the word on why it did not go.
    fn left(fs: &StationFs) -> Vec<String> {
        let names = |dir: PathBuf| {
            std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.file_name().into_string().unwrap())
                .collect::<Vec<_>>()
        };
        let mut all = names(fs.trial_dir());
        all.extend(names(fs.updates_dir()));
        all.retain(|name| name != "duowave-updates");
        all.sort();
        all
    }

    #[test]
    fn the_new_version_is_tried_from_memory_and_the_archive_goes() {
        let station = Station::new(140 * MB);
        let (fs, path) = order(&station, &program_answering("99.0.0"), 0);
        let (program, trial) = take(&fs, &path);
        assert!(trial && program.ends_with("duowave-99.0.0"), "{program:?}");
        let mark = fs.trial().unwrap();
        assert_eq!((mark.version.as_str(), mark.apps_paused, mark.program), ("99.0.0", false, program));
        assert_eq!(left(&fs), ["duowave-99.0.0"]);
        assert_eq!(fs.not_taken(), None);
    }

    #[test]
    fn the_apps_stay_off_for_a_trial_that_has_no_memory_for_them() {
        // A test's disk has room for both programs: such an update would go beside the old one instead.
        let room = trial::Room {
            new_kb: 34 * MB,
            old_kb: 33 * MB,
            free_kb: Some(20 * MB),
            available_kb: Some(120 * MB),
            reserve_kb: 40 * MB,
        };
        assert_eq!(room.with_gateway(18 * MB, GATEWAY_KB).way(), trial::Way::Trial);
        let with_apps = room.with_gateway(18 * MB, GATEWAY_KB + 30 * MB);
        assert_eq!(with_apps.way(), trial::Way::PauseApps);
        assert!(room.with_gateway(18 * MB, GATEWAY_KB).memory_fits());
    }

    #[test]
    fn short_of_memory_with_a_roomy_disk_it_goes_beside_the_one_before() {
        let station = Station::new(50 * MB);
        let (fs, path) = order(&station, &program_answering("99.0.0"), 0);
        let old = std::fs::read(station.program()).unwrap();
        let (program, trial) = take(&fs, &path);
        assert_eq!((program, trial), (fs.program_on_disk(), false));
        assert_eq!(std::fs::read(station.program()).unwrap(), program_answering("99.0.0"));
        assert_eq!(std::fs::read(install::previous_of(&station.program())).unwrap(), old, "the way back");
        assert!(fs.path(station_fs::UPDATED).exists() && fs.trial().is_none());
        assert!(left(&fs).is_empty(), "{:?}", left(&fs));
    }

    #[test]
    fn a_program_that_is_not_the_version_named_leaves_the_old_one_and_says_why() {
        let station = Station::new(140 * MB);
        let (fs, path) = order(&station, &program_answering("98.0.0"), 0);
        let old = std::fs::read(station.program()).unwrap();
        assert_eq!(take(&fs, &path), (fs.program_on_disk(), false));
        assert_eq!(std::fs::read(station.program()).unwrap(), old);
        let not_taken = fs.not_taken().unwrap();
        assert_eq!((not_taken.version.as_str(), not_taken.why.reason()), ("99.0.0", "program"));
        assert!(not_taken.why.text().contains("98.0.0"), "{}", not_taken.why.text());
        assert!(fs.trial().is_none());
        assert_eq!(left(&fs), ["not-taken"]);
    }

    #[test]
    fn an_order_that_does_not_read_starts_the_program_on_the_disk() {
        let station = Station::new(140 * MB);
        let fs = StationFs::at(station.root.path());
        assert_eq!(take(&fs, &fs.update_order()), (fs.program_on_disk(), false));
    }

    #[test]
    fn why_it_was_not_taken_survives_the_file() {
        let room = trial::Room {
            new_kb: 34 * MB,
            old_kb: 33 * MB,
            free_kb: Some(35 * MB),
            available_kb: Some(22 * MB),
            reserve_kb: 40 * MB,
        };
        for why in [Why::Memory { room }, Why::Disk { room }, Why::Program { said: "x".into() }, Why::Cut] {
            let written = serde_json::to_string(&NotTaken::new("99.0.0", why.clone())).unwrap();
            let read: NotTaken = serde_json::from_str(&written).unwrap();
            assert_eq!(read.why, why);
            assert!(written.contains(&format!("\"reason\":\"{}\"", why.reason())), "{written}");
            assert!(!why.text().is_empty());
        }
        assert!(Why::Memory { room }.text().contains("74"), "{}", Why::Memory { room }.text());
    }
}
