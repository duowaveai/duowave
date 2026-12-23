//! «Управление экраном»'s install (docs/plans/touch.md, «Установка»; docs/plans/touch-windows-linux.md, «The installer»),
//! after the person's tap and never before. What is installed follows from who finds the place (`machine::Aim`): the
//! client on every computer, and the model when it runs here. Both are descriptions (catalog.rs), so the steps are the
//! same for any model: the disk first, then the sources (source.rs), the environments uv builds from their own
//! lockfiles, and the model's files (model.rs) through the hearing core's downloader: a dropped download resumes, each
//! file is checked by its size and SHA-256. On a card the model then answers once (trial.rs). A part's record is written
//! last, as an environment's own mark is (`WHOLE`), so a half-made install is never taken for a whole one.
//!
//! A newer pin (another commit or another revision of the model) makes the install on disk an older one (`outdated`):
//! the page offers «Обновить», which brings only what changed (the model's files a new revision left as they were are
//! taken over from the older one's folder, `model::take_over`), and once that install is whole the older pin's
//! environments, sources and revision go (`drop_stale`).
//!
//! The folder (`DATA_DIR/touch`):
//! - `source/<commit>` — the programs' sources at a pinned commit;
//! - `env-mcp-<commit>`, `client.json` — the client (the screen, the mouse and the keys) and its record;
//! - `models/<id>/` — a model: `env-<commit>` its server's environment (for Dexter-1 PyTorch, MLX or CUDA,
//!   transformers, lerobot), `hub/` its files, laid out as Hugging Face's cache, `ready.json` its record;
//! - `python/` — Python 3.13 that uv keeps for both environments;
//! - `logs/` — the install's and the server's logs.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use super::catalog::{Environment, Model, Program, CLIENT, DEXTER_1};
use super::machine::{Aim, Device};
use super::trial::{self, Trial};
use super::{model, source};
use crate::speech::asr::local::download::{self, Expected};

/// The Python of both environments: the server's `requires-python` is `>=3.13,<3.14`.
pub const PYTHON: &str = "3.13";
/// The hearing models' spare on top of what a download needs.
const SPARE_BYTES: u64 = 200 * 1024 * 1024;
/// The file in an environment that says all of it is there. uv puts its Python in first: a DuoWave that ended while the
/// packages came left one with a Python and half of them.
pub(super) const WHOLE: &str = ".whole";

/// A step of the install, for the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "step")]
pub enum Step {
    /// The disk and the sources.
    Checking,
    /// uv builds an environment: the server's (`server`) or the client's.
    Environment { server: bool },
    /// The model's files: bytes so far of all of them.
    Model { bytes: u64, total: u64 },
    /// A file taken over from an older revision is checked by its SHA-256; at the end every file by its size, before
    /// the record.
    Verifying,
    /// The model answers once on the card.
    Trying,
}

/// The record of a whole part: the pins it was built for, and how the card answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ready {
    pub commit: String,
    /// A model's; the client has none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub revision: String,
    pub installed_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trial: Option<Trial>,
}

/// How a part stands on the disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stands {
    /// Not here, or half-made.
    Missing,
    /// Whole, for older pins.
    Older,
    Whole,
}

pub fn client_env(dir: &Path, client: &Environment) -> PathBuf {
    dir.join(format!("env-mcp-{}", client.sources.short()))
}

/// The folder of a model: its server's environment, its files, its record.
pub fn home_of(dir: &Path, model: &Model) -> PathBuf {
    dir.join("models").join(model.id)
}

pub fn server_env(dir: &Path, model: &Model) -> PathBuf {
    home_of(dir, model).join(format!("env-{}", model.server.sources.short()))
}

/// An environment's Python.
pub fn python_of(env: &Path) -> PathBuf {
    if cfg!(windows) {
        env.join("Scripts").join("python.exe")
    } else {
        env.join("bin").join("python")
    }
}

fn is_whole(env: &Path) -> bool {
    env.join(WHOLE).exists() && python_of(env).exists()
}

pub fn logs(dir: &Path) -> PathBuf {
    dir.join("logs")
}

fn client_record(dir: &Path) -> PathBuf {
    dir.join("client.json")
}

fn model_record(dir: &Path, model: &Model) -> PathBuf {
    home_of(dir, model).join("ready.json")
}

fn read_ready(record: &Path) -> Option<Ready> {
    std::fs::read(record).ok().and_then(|bytes| serde_json::from_slice::<Ready>(&bytes).ok())
}

fn write_ready(record: &Path, commit: &str, revision: &str, trial: Option<Trial>) -> Result<(), String> {
    let installed_at = crate::utils::time::now_ms();
    let ready = Ready { commit: commit.into(), revision: revision.into(), installed_at, trial };
    let bytes = serde_json::to_vec_pretty(&ready).map_err(|error| error.to_string())?;
    std::fs::write(record, bytes).map_err(|error| error.to_string())
}

/// An install made when there was one model (until 0.40) lay in the folder itself. The model's files, its environment
/// and its record go to the model's own folder by a rename: nothing comes down again.
pub fn settle(dir: &Path) {
    let home = home_of(dir, &DEXTER_1);
    if !dir.join("hub").is_dir() || home.join("hub").exists() {
        return;
    }
    let old_record = dir.join("ready.json");
    let client = read_ready(&old_record).filter(|_| !client_record(dir).exists());
    let moved = std::fs::create_dir_all(&home)
        .and_then(|()| std::fs::rename(dir.join("hub"), home.join("hub")))
        .and_then(|()| {
            for entry in std::fs::read_dir(dir)?.flatten() {
                let name = entry.file_name();
                if let Some(commit) = name.to_string_lossy().strip_prefix("env-server-") {
                    std::fs::rename(entry.path(), home.join(format!("env-{commit}")))?;
                }
            }
            match old_record.exists() {
                true => std::fs::rename(&old_record, home.join("ready.json")),
                false => Ok(()),
            }
        });
    if let Err(error) = moved {
        tracing::warn!(target: "touch", "the older install stays where it was: {error}");
        return;
    }
    if let Some(ready) = client {
        let _ = write_ready(&client_record(dir), &ready.commit, "", None);
    }
    tracing::info!(target: "touch", "{} moved to a folder of its own", DEXTER_1.name);
}

fn stand_of(dir: &Path, model: &Model) -> Stands {
    let pinned =
        |ready: &Ready| ready.commit == model.server.sources.commit && ready.revision == model.weights.revision;
    match read_ready(&model_record(dir, model)) {
        None => Stands::Missing,
        Some(ready) if !pinned(&ready) => Stands::Older,
        Some(_) if is_whole(&server_env(dir, model)) => match model::complete(&home_of(dir, model), &model.weights) {
            true => Stands::Whole,
            false => Stands::Missing,
        },
        Some(_) => Stands::Missing,
    }
}

/// Whether a model is here whole, for today's pins.
pub fn installed_model(dir: &Path, model: &Model) -> bool {
    stand_of(dir, model) == Stands::Whole
}

/// What an install works with.
pub struct Install<'a> {
    pub dir: &'a Path,
    /// The app's own (speech/tts/managed.rs, `find_uv`).
    pub uv: &'a str,
    pub http: &'a reqwest::Client,
    pub step: &'a (dyn Fn(Step) + Send + Sync),
    /// How the card answered, for the event log.
    pub tried: &'a (dyn Fn(&Result<Trial, trial::Failed>) + Send + Sync),
    pub cancel: &'a CancellationToken,
}

/// What has to be on the disk for a computer's aim.
#[derive(Debug, Clone, Copy)]
pub struct Parts {
    pub client: &'static Environment,
    /// The model that runs here; None — another computer's finds the place, and the client is all there is.
    pub model: Option<(&'static Model, Device)>,
}

impl Parts {
    pub fn of(aim: &Aim) -> Parts {
        let model = match aim {
            Aim::Here(model, device) => Some((*model, *device)),
            Aim::At(_) => None,
        };
        Parts { client: &CLIENT, model }
    }

    /// How the client and the model stand on the disk.
    fn stand(&self, dir: &Path) -> (Stands, Stands) {
        let client = match read_ready(&client_record(dir)) {
            None => Stands::Missing,
            Some(ready) if ready.commit != self.client.sources.commit => Stands::Older,
            Some(_) if is_whole(&client_env(dir, self.client)) => Stands::Whole,
            Some(_) => Stands::Missing,
        };
        (client, self.model.map_or(Stands::Whole, |(model, _)| stand_of(dir, model)))
    }

    /// Whether everything is here for today's pins.
    pub fn installed(&self, dir: &Path) -> bool {
        self.stand(dir) == (Stands::Whole, Stands::Whole)
    }

    /// Whether an install of older pins was whole here: this DuoWave takes a newer Dexter, and «Обновить» brings it.
    pub fn outdated(&self, dir: &Path) -> bool {
        let (client, model) = self.stand(dir);
        client == Stands::Older || model == Stands::Older
    }

    /// The environments with their places on the disk.
    fn environments(&self, dir: &Path) -> Vec<(&'static Environment, PathBuf)> {
        let mut environments = vec![(self.client, client_env(dir, self.client))];
        environments.extend(self.model.map(|(model, _)| (&model.server, server_env(dir, model))));
        environments
    }

    /// The model's files that are not here yet, in bytes.
    fn files_to_come(&self, dir: &Path) -> u64 {
        self.model.map_or(0, |(model, _)| {
            let home = home_of(dir, model);
            model.weights.bytes().saturating_sub(model::bytes_on_disk(&home, &model.weights))
        })
    }

    /// About what is still to come down.
    pub fn to_come(&self, dir: &Path) -> u64 {
        let environments = self.environments(dir);
        let missing = environments.iter().filter(|(_, place)| !is_whole(place));
        self.files_to_come(dir) + missing.map(|(environment, _)| environment.weight.down).sum::<u64>()
    }

    /// About what the rest of it still takes on the disk.
    fn will_take(&self, dir: &Path) -> u64 {
        let environments = self.environments(dir);
        let missing = environments.iter().filter(|(_, place)| !is_whole(place));
        self.files_to_come(dir) + missing.map(|(environment, _)| environment.weight.disk).sum::<u64>()
    }

    /// About what the whole of it takes on the disk: the model's files and the environments.
    pub fn on_disk(&self, dir: &Path) -> (u64, u64) {
        let files = self.model.map_or(0, |(model, _)| model.weights.bytes());
        (files, self.environments(dir).iter().map(|(environment, _)| environment.weight.disk).sum())
    }

    /// How the card answered at the end of the install.
    pub fn trial(&self, dir: &Path) -> Option<Trial> {
        read_ready(&model_record(dir, self.model?.0))?.trial
    }

    /// The whole install. Every step is reported; a stop leaves what came down for the next try.
    pub async fn install(&self, work: &Install<'_>) -> Result<(), String> {
        let dir = work.dir;
        (work.step)(Step::Checking);
        std::fs::create_dir_all(logs(dir)).map_err(|error| error.to_string())?;
        let need = self.will_take(dir) + SPARE_BYTES;
        let free = crate::voice_lab::platform::free_disk_bytes(dir);
        if free < need {
            return Err(crate::tr!(touch::it_will_not, need = gigabytes(need), free = gigabytes(free)));
        }
        environment(work, self.client, &client_env(dir, self.client), false).await?;
        write_ready(&client_record(dir), self.client.sources.commit, "", None)?;
        // A model that is whole already is left as it is, its trial with it.
        if let Some((model, device)) = self.model.filter(|(model, _)| !installed_model(dir, model)) {
            environment(work, &model.server, &server_env(dir, model), true).await?;
            files(work, model).await?;
            let trial = match device {
                Device::Mlx => None,
                Device::Cuda(_) => {
                    (work.step)(Step::Trying);
                    let answered = trial::run(dir, model, device, work.cancel).await;
                    (work.tried)(&answered);
                    Some(answered.map_err(|failed| failed.words())?)
                }
            };
            write_ready(&model_record(dir, model), model.server.sources.commit, model.weights.revision, trial)?;
        }
        // uv's downloads are in the environments now; its cache would only keep a second copy.
        let _ = std::fs::remove_dir_all(dir.join("cache"));
        self.drop_stale(dir);
        Ok(())
    }

    /// What older pins left beside today's install: the environments and sources of another commit, the folder of
    /// another revision of the model, and a fetch's unpacked folder that a stop left.
    fn stale(&self, dir: &Path) -> Vec<PathBuf> {
        let mut today = vec![client_env(dir, self.client), source::dir(dir, self.client.sources)];
        let mut found = Vec::new();
        let mut look = |folder: &Path, today: &[PathBuf], taken: &dyn Fn(&str) -> bool| {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                if taken(&entry.file_name().to_string_lossy()) && !today.contains(&path) {
                    found.push(path);
                }
            }
        };
        if let Some((model, _)) = self.model {
            let home = home_of(dir, model);
            today.extend([source::dir(dir, model.server.sources), server_env(dir, model)]);
            today.push(model::snapshot_dir(&home, &model.weights));
            look(&home, &today, &|name| name.starts_with("env-"));
            look(&model::snapshots_dir(&home, &model.weights), &today, &|_| true);
        }
        look(dir, &today, &|name| name.starts_with("env-"));
        look(&dir.join("source"), &today, &|_| true);
        found.sort();
        found
    }

    /// Removes what older pins left (`stale`), once today's install is whole. What cannot go now stays for the next
    /// install.
    fn drop_stale(&self, dir: &Path) {
        for path in self.stale(dir) {
            let gone = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
            if let Err(error) = gone {
                tracing::warn!(target: "touch", "an older Dexter's {} stays: {error}", path.display());
            }
        }
    }
}

/// Whether anything a model put on the disk is still here, for a computer that cannot run one any more: the page then
/// offers only to remove it.
pub fn left(dir: &Path) -> bool {
    std::fs::read_dir(dir.join("models")).is_ok_and(|mut models| models.next().is_some())
}

/// Everything «Управление экраном» put on disk goes: the model, the environments, the sources, the logs.
pub fn remove(dir: &Path) -> Result<(), String> {
    match patiently(|| std::fs::remove_dir_all(dir)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

/// The model's files, each by its hash, then the revision's name for the hub library.
async fn files(work: &Install<'_>, model: &'static Model) -> Result<(), String> {
    let (home, weights) = (home_of(work.dir, model), &model.weights);
    let total = weights.bytes();
    let mut before = 0u64;
    for file in weights.files {
        let target = model::place_of(&home, weights, file);
        // A file an older revision has already is only checked: nothing of it comes down.
        if model::take_over(&home, weights, file) {
            (work.step)(Step::Verifying);
        }
        let progress = |bytes: u64, _: u64| (work.step)(Step::Model { bytes: before + bytes, total });
        let address = [model::url_of(weights, file)];
        let expected = Expected { size: file.size, sha256: file.sha256 };
        let fetched = download::fetch(work.http, &address, &target, expected, &progress, work.cancel).await;
        fetched.map_err(|error| crate::speech::asr::local::words::download_error(&error))?;
        before += file.size;
    }
    (work.step)(Step::Verifying);
    let named = model::main_ref(&home, weights);
    if let Some(parent) = named.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(&named, weights.revision).map_err(|error| error.to_string())?;
    match model::complete(&home, weights) {
        true => Ok(()),
        false => Err(crate::tr!(touch::model_s_files)),
    }
}

/// Does `change` to files, on Windows again for some seconds while somebody holds one of them: an antivirus reads what
/// was just written, and a program that was ended lets go a moment later.
pub(super) fn patiently(change: impl Fn() -> std::io::Result<()>) -> std::io::Result<()> {
    /// Access denied, two kinds of «used by another process», and a folder whose files are not gone yet.
    const HELD: [i32; 4] = [5, 32, 33, 145];
    for pause in [100, 300, 600, 1_000, 2_000, 4_000] {
        match change() {
            Err(error) if cfg!(windows) && error.raw_os_error().is_some_and(|code| HELD.contains(&code)) => {
                std::thread::sleep(std::time::Duration::from_millis(pause));
            }
            done => return done,
        }
    }
    change()
}

fn gigabytes(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1e9).replace('.', ",")
}

/// The arguments of `uv sync` for an environment whose sources lie in `sources`: the lockfile as it is, no dev tools,
/// the packages built as wheels so the environment does not depend on the sources' folder, Python 3.13.
pub fn sync_args(environment: &Environment, sources: &Path) -> Vec<String> {
    let project = environment.project.split('/').filter(|part| !part.is_empty());
    let project = project.fold(sources.to_path_buf(), |path, part| path.join(part));
    let mut args = vec!["sync".to_string(), "--project".into(), project.display().to_string()];
    if let Some(package) = environment.package {
        args.extend(["--package".to_string(), package.into()]);
    }
    args.extend(["--frozen", "--no-dev", "--no-editable", "--no-config", "--python", PYTHON].map(String::from));
    for package in (environment.without)() {
        args.extend(["--no-install-package".to_string(), package.into()]);
    }
    args
}

/// One environment into `env`, its sources first. A half-made one is removed: uv takes a package that is there in part
/// for a whole one.
async fn environment(work: &Install<'_>, what: &Environment, env: &Path, server: bool) -> Result<(), String> {
    if is_whole(env) {
        return Ok(());
    }
    clear(env).await;
    source::fetch(work.http, work.dir, what.sources, work.cancel).await?;
    (work.step)(Step::Environment { server });
    let made = make(work, what, env).await;
    if made.is_err() {
        clear(env).await;
    }
    made
}

async fn make(work: &Install<'_>, what: &Environment, env: &Path) -> Result<(), String> {
    sync(work, what, env).await?;
    if let Some(program) = &what.program {
        add(work, program, env).await?;
    }
    std::fs::write(env.join(WHOLE), "").map_err(|error| error.to_string())
}

async fn clear(env: &Path) {
    let env = env.to_path_buf();
    let _ = tokio::task::spawn_blocking(move || patiently(|| std::fs::remove_dir_all(&env))).await;
}

/// The program that the sources build without, out of its package's wheel into the environment's folder of packages.
async fn add(work: &Install<'_>, program: &Program, env: &Path) -> Result<(), String> {
    let wheel = work.dir.join("cache").join(program.wheel.rsplit('/').next().unwrap_or("program.whl"));
    let expected = Expected { size: program.size, sha256: program.sha256 };
    let fetched = download::fetch(work.http, &[program.wheel.into()], &wheel, expected, &|_, _| {}, work.cancel).await;
    fetched.map_err(|error| crate::speech::asr::local::words::download_error(&error))?;
    let packages = env.join("lib").join(format!("python{PYTHON}")).join("site-packages");
    unpack(&wheel, program.path, &packages.join(program.path)).map_err(|error| error.to_string())
}

/// One file of a wheel, which is a zip, made a program.
fn unpack(wheel: &Path, path: &str, target: &Path) -> std::io::Result<()> {
    let mut wheel = zip::ZipArchive::new(std::fs::File::open(wheel)?)?;
    std::io::copy(&mut wheel.by_name(path)?, &mut std::fs::File::create(target)?)?;
    #[cfg(unix)]
    std::fs::set_permissions(target, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    Ok(())
}

/// `uv sync` of an environment into `env`: its Python and cache inside «Управление экраном»'s folder, its output into the
/// install log.
async fn sync(work: &Install<'_>, what: &Environment, env: &Path) -> Result<(), String> {
    let dir = work.dir;
    let log_path = logs(dir).join("install.log");
    let log =
        std::fs::OpenOptions::new().create(true).append(true).open(&log_path).map_err(|error| error.to_string())?;
    let err = log.try_clone().map_err(|error| error.to_string())?;
    let mut command = crate::utils::process::quiet(work.uv);
    command
        .args(sync_args(what, &source::dir(dir, what.sources)))
        .env("UV_PROJECT_ENVIRONMENT", env)
        .env("UV_PYTHON_INSTALL_DIR", dir.join("python"))
        .env("UV_CACHE_DIR", dir.join("cache"))
        .env("UV_PYTHON_PREFERENCE", "only-managed")
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(err))
        .kill_on_drop(true);
    let mut child = command.spawn().map_err(|error| crate::tr!(services::uv_did_not, error = error))?;
    let status = tokio::select! {
        status = child.wait() => status.map_err(|error| error.to_string())?,
        _ = work.cancel.cancelled() => {
            super::server::kill(&mut child).await;
            return Err(crate::tr!(services::stopped_2));
        }
    };
    if status.success() && python_of(env).exists() {
        return Ok(());
    }
    let text = std::fs::read_to_string(&log_path).unwrap_or_default();
    let last = text.lines().map(str::trim).rfind(|line| !line.is_empty()).unwrap_or("");
    Err(crate::tr!(touch::dexter_environment_was, why = last.chars().take(200).collect::<String>()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch::model::{main_ref, place_of, snapshot_dir, snapshots_dir};

    const MAC: Parts = Parts { client: &CLIENT, model: Some((&DEXTER_1, Device::Mlx)) };

    fn python_in(env: &Path) {
        let python = python_of(env);
        std::fs::create_dir_all(python.parent().unwrap()).unwrap();
        std::fs::write(python, "").unwrap();
        std::fs::write(env.join(WHOLE), "").unwrap();
    }

    /// The model's files with their sizes and nothing in them.
    fn hollow(home: &Path, revision: &Path) {
        for file in DEXTER_1.weights.files {
            let place = home.join(revision).join(file.path);
            std::fs::create_dir_all(place.parent().unwrap()).unwrap();
            std::fs::File::create(&place).unwrap().set_len(file.size).unwrap();
        }
    }

    #[test]
    fn an_environment_is_synced_from_the_lockfile_as_wheels_with_python_3_13() {
        let args = |environment: &Environment| sync_args(environment, Path::new("/t/source"));
        let server = args(&DEXTER_1.server);
        let project = Path::new("/t/source").join("src").join("server");
        assert_eq!(server[..3], ["sync", "--project", &project.display().to_string()]);
        let common = ["--frozen", "--no-dev", "--no-editable", "--no-config", "--python", "3.13"];
        assert_eq!(server[3..9], common);
        let client = args(&CLIENT);
        assert_eq!(client[..5], ["sync", "--project", "/t/source", "--package", "dexter-mcp"]);
        assert_eq!(client[5..], common);
        let picky = Environment { without: || vec!["evdev"], ..CLIENT };
        assert_eq!(args(&picky)[11..], ["--no-install-package", "evdev"]);
    }

    #[test]
    fn a_model_has_a_folder_of_its_own() {
        let dir = Path::new("/t");
        assert_eq!(client_env(dir, &CLIENT), Path::new("/t/env-mcp-12c36012eb2e"));
        assert_eq!(server_env(dir, &DEXTER_1), Path::new("/t/models/dexter-1/env-12c36012eb2e"));
    }

    #[test]
    fn a_computer_that_asks_another_ones_server_needs_the_client_alone() {
        let parts = Parts::of(&Aim::At("ws://10.0.2.2:8106/ws".into()));
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(parts.to_come(dir.path()), CLIENT.weight.down);
        assert_eq!(parts.on_disk(dir.path()), (0, CLIENT.weight.disk));
        python_in(&client_env(dir.path(), &CLIENT));
        assert!(!parts.installed(dir.path()));
        write_ready(&client_record(dir.path()), CLIENT.sources.commit, "", None).unwrap();
        assert!(parts.installed(dir.path()));
        assert!(!MAC.installed(dir.path()), "the model's own computer has the model to bring");
    }

    #[test]
    fn nothing_is_installed_until_the_records_name_todays_pins() {
        let dir = tempfile::tempdir().unwrap();
        let (weights, home) = (&DEXTER_1.weights, home_of(dir.path(), &DEXTER_1));
        assert!(!MAC.installed(dir.path()) && !left(dir.path()));
        assert_eq!(MAC.to_come(dir.path()), weights.bytes() + CLIENT.weight.down + DEXTER_1.server.weight.down);
        for env in [server_env(dir.path(), &DEXTER_1), client_env(dir.path(), &CLIENT)] {
            python_in(&env);
        }
        hollow(&home, snapshot_dir(Path::new(""), weights).as_path());
        std::fs::create_dir_all(main_ref(&home, weights).parent().unwrap()).unwrap();
        std::fs::write(main_ref(&home, weights), weights.revision).unwrap();
        assert_eq!(MAC.to_come(dir.path()), 0);
        assert!(!MAC.installed(dir.path()), "no record yet");
        assert!(!MAC.outdated(dir.path()), "a half-made first install is no update");
        write_ready(&client_record(dir.path()), CLIENT.sources.commit, "", None).unwrap();
        let model = |commit: &str| write_ready(&model_record(dir.path(), &DEXTER_1), commit, weights.revision, None);
        model(&"0".repeat(40)).unwrap();
        assert!(!MAC.installed(dir.path()), "another commit's install");
        assert!(MAC.outdated(dir.path()), "an older Dexter's install asks for «Обновить»");
        model(DEXTER_1.server.sources.commit).unwrap();
        assert!(MAC.installed(dir.path()) && !MAC.outdated(dir.path()));
        assert!(left(dir.path()));
        remove(dir.path()).unwrap();
        assert!(!dir.path().exists());
    }

    #[test]
    fn an_update_leaves_only_todays_environments_sources_and_model() {
        let dir = tempfile::tempdir().unwrap();
        let home = home_of(Path::new(""), &DEXTER_1);
        let of_the_model = |path: &str| home.join(path).display().to_string();
        let older = [
            "env-mcp-92e4d53e40e5".to_string(),
            "source/92e4d53e40e5".into(),
            "source/.unpacking-4242".into(),
            of_the_model("env-92e4d53e40e5"),
            snapshots_dir(&home, &DEXTER_1.weights).join("0".repeat(40)).display().to_string(),
        ];
        let today = [
            server_env(dir.path(), &DEXTER_1),
            client_env(dir.path(), &CLIENT),
            source::dir(dir.path(), CLIENT.sources),
            snapshot_dir(&home_of(dir.path(), &DEXTER_1), &DEXTER_1.weights),
            logs(dir.path()),
        ];
        for path in older.iter().map(|path| dir.path().join(path)).chain(today.clone()) {
            std::fs::create_dir_all(path.join("bin")).unwrap();
        }
        let mut expected: Vec<PathBuf> = older.iter().map(|path| dir.path().join(path)).collect();
        expected.sort();
        assert_eq!(MAC.stale(dir.path()), expected);
        MAC.drop_stale(dir.path());
        assert!(MAC.stale(dir.path()).is_empty());
        for kept in today {
            assert!(kept.exists(), "{}", kept.display());
        }
    }

    /// The Mac's install of 0.40: v0.1.2 of Dexter, everything in the folder itself.
    #[test]
    fn an_install_made_before_the_models_folders_moves_there_and_asks_for_its_update_alone() {
        let dir = tempfile::tempdir().unwrap();
        let weights = &DEXTER_1.weights;
        let (revision, changed) = weights.older[0];
        let snapshot = snapshots_dir(Path::new(""), weights).join(revision);
        hollow(dir.path(), &snapshot);
        for env in ["env-server-ea80ceb70b5b", "env-mcp-ea80ceb70b5b"] {
            python_in(&dir.path().join(env));
        }
        let record = serde_json::json!({"commit": "ea80ceb7", "revision": revision, "installedAt": 1});
        std::fs::write(dir.path().join("ready.json"), record.to_string()).unwrap();
        settle(dir.path());
        let home = home_of(dir.path(), &DEXTER_1);
        assert!(home.join(&snapshot).is_dir() && python_of(&home.join("env-ea80ceb70b5b")).exists());
        assert!(!dir.path().join("hub").exists() && !dir.path().join("ready.json").exists());
        assert!(MAC.outdated(dir.path()) && !MAC.installed(dir.path()));
        let anew = weights.files.iter().filter(|file| changed.contains(&file.path)).map(|file| file.size);
        let environments = CLIENT.weight.down + DEXTER_1.server.weight.down;
        assert_eq!(MAC.to_come(dir.path()), anew.sum::<u64>() + environments, "the weights stay");
        let client = read_ready(&client_record(dir.path())).unwrap();
        settle(dir.path());
        assert_eq!(read_ready(&client_record(dir.path())), Some(client), "moved once");
    }

    /// Wayland's adapter of Dexter, asked whether its program is where it looks for it.
    const ITS_PROGRAM: &str = "from dexter_adapter_linux.wayland.adapter import WaylandAdapter\n\
                               WaylandAdapter().require_child()";

    /// The client for real, by its pins: `scripts/dev/touch-linux/run.sh dexter` begins with it.
    #[tokio::test]
    #[ignore = "downloads Dexter's client into TOUCH_DIR: scripts/dev/touch-linux/run.sh dexter"]
    async fn the_client_comes_by_its_pins() {
        let dir = PathBuf::from(std::env::var("TOUCH_DIR").expect("TOUCH_DIR is a folder"));
        let parts = Parts::of(&Aim::At("ws://127.0.0.1:8799".into()));
        let work = Install {
            dir: &dir,
            uv: "uv",
            http: &crate::utils::http::client(),
            step: &|step| println!("{step:?}"),
            tried: &|_| {},
            cancel: &CancellationToken::new(),
        };
        parts.install(&work).await.expect("the client");
        assert!(parts.installed(&dir) && parts.to_come(&dir) == 0);
        if CLIENT.program.is_some() {
            let mut python = std::process::Command::new(python_of(&client_env(&dir, &CLIENT)));
            assert!(python.args(["-c", ITS_PROGRAM]).status().unwrap().success());
        }
    }

    /// Everything an install fetches, from a server of the test's own, and stand-ins for uv and Python.
    #[cfg(unix)]
    mod shelf {
        use super::*;
        use crate::touch::catalog::{ModelFile, Sources, Weight, Weights};
        use sha2::Digest as _;
        use std::sync::{Arc, Mutex};

        /// The stand-in for uv: writes down how it was called and makes an environment whose Python says what the
        /// folder's `answer` holds.
        const UV: &str = "#!/bin/sh\n\
            echo \"$@\"\n\
            mkdir -p \"$UV_PROJECT_ENVIRONMENT/bin\" \
                \"$UV_PROJECT_ENVIRONMENT/lib/python3.13/site-packages/pointer\"\n\
            printf '#!/bin/sh\\necho \"$2\" on \"$3\", card \"$CUDA_VISIBLE_DEVICES\" >&2\\ncat answer\\n' \
                > \"$UV_PROJECT_ENVIRONMENT/bin/python\"\n\
            chmod +x \"$UV_PROJECT_ENVIRONMENT/bin/python\"\n";
        const GOOD: &str = "{\"ms\": 640, \"memoryMb\": 6100, \"card\": \"NVIDIA GeForce RTX 3060\"}";
        const FULL: &str = "{\"failed\": \"cardMemory\", \"why\": \"CUDA out of memory\"}";

        fn keep<T>(value: T) -> &'static T {
            Box::leak(Box::new(value))
        }

        fn hash(bytes: &[u8]) -> &'static str {
            keep(hex::encode(sha2::Sha256::digest(bytes)))
        }

        /// A wheel with a program in it.
        fn wheel() -> Vec<u8> {
            use std::io::Write as _;
            let mut wheel = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            let plain = zip::write::SimpleFileOptions::default();
            for (path, bytes) in [("pointer/__init__.py", ""), ("pointer/eye", "#!/bin/sh\necho sees\n")] {
                wheel.start_file(path, plain).unwrap();
                wheel.write_all(bytes.as_bytes()).unwrap();
            }
            wheel.finish().unwrap().into_inner()
        }

        struct Shelf {
            address: String,
            wheel: Vec<u8>,
            asked: Arc<Mutex<Vec<String>>>,
            tools: tempfile::TempDir,
            touch: tempfile::TempDir,
        }

        impl Shelf {
            async fn open() -> Shelf {
                use std::os::unix::fs::PermissionsExt as _;
                let asked = Arc::new(Mutex::new(Vec::new()));
                let packed = crate::touch::source::tests::archive(&[
                    ("pointer-abc/src/pointer/pyproject.toml", tar::EntryType::Regular, b"[project]\n"),
                    ("pointer-abc/LICENSE", tar::EntryType::Regular, b"MIT\n"),
                ]);
                let (seen, wheel) = (asked.clone(), wheel());
                let wheel_there = wheel.clone();
                let answer = move |axum::extract::Path(path): axum::extract::Path<String>| {
                    let (seen, packed, wheel) = (seen.clone(), packed.clone(), wheel_there.clone());
                    async move {
                        seen.lock().unwrap().push(path.clone());
                        match path.rsplit('/').next().unwrap_or_default() {
                            "pointer.whl" => wheel,
                            "weights.bin" => b"weights".to_vec(),
                            "settings.json" => path.into_bytes(),
                            _ => packed,
                        }
                    }
                };
                let router = axum::Router::new().route("/{*path}", axum::routing::get(answer));
                let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
                let address = format!("http://{}", listener.local_addr().unwrap());
                tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
                let (tools, touch) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
                let uv = tools.path().join("uv");
                std::fs::write(&uv, UV).unwrap();
                std::fs::set_permissions(&uv, std::fs::Permissions::from_mode(0o755)).unwrap();
                Shelf { address, wheel, asked, tools, touch }
            }

            /// A model nobody made, at a revision; its settings are another file in each.
            fn pointer(
                &self,
                revision: &'static str,
                older: &'static [(&'static str, &'static [&'static str])],
            ) -> Parts {
                let unpacked = tempfile::tempdir().unwrap();
                std::fs::create_dir_all(unpacked.path().join("src/pointer")).unwrap();
                std::fs::write(unpacked.path().join("src/pointer/pyproject.toml"), "[project]\n").unwrap();
                std::fs::write(unpacked.path().join("LICENSE"), "MIT\n").unwrap();
                let weight = Weight { down: 5, disk: 9 };
                let sources = keep(Sources {
                    commit: "beefbeefbeefbeef",
                    archive: keep(format!("{}/archive/{{commit}}.tar.gz", self.address)),
                    tree_sha256: keep(crate::touch::source::tree_hash(unpacked.path()).unwrap()),
                });
                let settings = format!("files/{revision}/settings.json");
                let file = |path, bytes: &[u8]| ModelFile { path, size: bytes.len() as u64, sha256: hash(bytes) };
                let environment =
                    |project| Environment { sources, project, package: None, without: Vec::new, program: None, weight };
                let program = Some(Program {
                    wheel: keep(format!("{}/wheels/pointer.whl", self.address)),
                    size: self.wheel.len() as u64,
                    sha256: hash(&self.wheel),
                    path: "pointer/eye",
                });
                let model = keep(Model {
                    id: "pointer-2",
                    name: "Pointer-2",
                    server: environment("src/pointer"),
                    weights: Weights {
                        repo: "nobody/pointer-2",
                        revision,
                        address: keep(format!("{}/files/{{revision}}/{{path}}", self.address)),
                        files: keep([file("deep/weights.bin", b"weights"), file("settings.json", settings.as_bytes())]),
                        older,
                    },
                    ..DEXTER_1
                });
                let client = keep(Environment { program, ..environment("") });
                Parts { client, model: Some((model, Device::Cuda(1))) }
            }

            async fn install(&self, parts: Parts, answer: &str) -> (Result<(), String>, Vec<Step>) {
                let steps = Mutex::new(Vec::new());
                std::fs::write(self.touch.path().join("answer"), answer).unwrap();
                let uv = self.tools.path().join("uv").display().to_string();
                let done = parts
                    .install(&Install {
                        dir: self.touch.path(),
                        uv: &uv,
                        http: &crate::utils::http::client(),
                        step: &|step| steps.lock().unwrap().push(step),
                        tried: &|_| {},
                        cancel: &CancellationToken::new(),
                    })
                    .await;
                (done, steps.into_inner().unwrap())
            }

            fn asked(&self) -> Vec<String> {
                std::mem::take(&mut *self.asked.lock().unwrap())
            }
        }

        #[tokio::test]
        async fn another_model_is_one_more_description() {
            let shelf = Shelf::open().await;
            let dir = shelf.touch.path();
            let first = shelf.pointer("1111", &[]);
            // What a DuoWave that ended on the way left: Python is there, its packages are not.
            let client = client_env(dir, first.client);
            python_in(&client);
            std::fs::remove_file(client.join(WHOLE)).unwrap();
            std::fs::write(client.join("half"), "").unwrap();
            assert_eq!(first.to_come(dir), 2 * 5 + first.model.unwrap().0.weights.bytes(), "both environments");
            let (done, steps) = shelf.install(first, GOOD).await;
            assert_eq!(done, Ok(()));
            assert!(first.installed(dir) && first.to_come(dir) == 0);
            assert!(!client.join("half").exists(), "it was made anew");
            let eye = client.join("lib/python3.13/site-packages/pointer/eye");
            let sees = std::process::Command::new(eye).output().expect("a program");
            assert_eq!(String::from_utf8_lossy(&sees.stdout), "sees\n");
            assert_eq!(steps[0], Step::Checking);
            assert_eq!(steps[1..3], [Step::Environment { server: false }, Step::Environment { server: true }]);
            assert_eq!(steps.last(), Some(&Step::Trying));
            let trial = first.trial(dir).unwrap();
            assert_eq!((trial.ms, trial.memory_mb, trial.slow()), (640, 6100, false));
            let log = std::fs::read_to_string(logs(dir).join("install.log")).unwrap();
            let project = source::dir(dir, first.client.sources).join("src/pointer");
            assert!(log.contains(&format!("sync --project {} --frozen", project.display())), "{log}");
            assert!(log.contains("on cuda:0, card 1"), "the second card, the only one it sees: {log}");
            let came = shelf.asked();
            assert_eq!(
                came,
                [
                    "archive/beefbeefbeefbeef.tar.gz",
                    "wheels/pointer.whl",
                    "files/1111/deep/weights.bin",
                    "files/1111/settings.json"
                ]
            );

            // Its next revision changed the settings alone: only they come down, and the older one goes.
            let next = shelf.pointer("2222", &[("1111", &["settings.json"])]);
            let (model, _) = next.model.unwrap();
            assert!(next.outdated(dir) && !next.installed(dir));
            assert_eq!(next.to_come(dir), model.weights.files[1].size);
            assert_eq!(shelf.install(next, GOOD).await.0, Ok(()));
            assert!(next.installed(dir) && next.stale(dir).is_empty());
            assert_eq!(shelf.asked(), ["files/2222/settings.json"]);
            let home = home_of(dir, model);
            assert_eq!(std::fs::read(place_of(&home, &model.weights, &model.weights.files[0])).unwrap(), b"weights");
            // Asked again, nothing is done and the card is not asked a second time.
            let (again, steps) = shelf.install(next, FULL).await;
            assert_eq!((again, steps), (Ok(()), vec![Step::Checking]));
        }

        #[tokio::test]
        async fn a_card_that_does_not_answer_leaves_the_model_not_installed() {
            let shelf = Shelf::open().await;
            let dir = shelf.touch.path();
            let parts = shelf.pointer("1111", &[]);
            let (done, _) = shelf.install(parts, FULL).await;
            assert_eq!(done, Err(crate::tr!(touch::trial_card_memory)));
            assert!(!parts.installed(dir) && parts.trial(dir).is_none());
            assert_eq!(parts.to_come(dir), 0, "«Повторить» only asks the card again");
            shelf.asked();
            assert_eq!(shelf.install(parts, GOOD).await.0, Ok(()));
            assert!(parts.installed(dir));
            assert!(shelf.asked().is_empty());
        }
    }
}
