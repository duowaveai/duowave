//! «Управление экраном»'s install (docs/plans/touch.md, «Установка»), after the person's tap and never before: the free
//! disk first, then Dexter's sources (source.rs), the two environments uv builds from Dexter's own lockfiles, and the
//! model's files (model.rs) through the hearing core's downloader: a dropped download resumes, each file is checked by
//! its size and SHA-256. `ready.json` is written last, so a half-made install is never taken for a whole one.
//!
//! A newer pin (another Dexter commit or model revision) makes the install on disk an older one (`outdated`): the page
//! offers «Обновить», which brings only what changed, and once that install is whole the older pin's environments and
//! sources go (`drop_stale`).
//!
//! The folder (`DATA_DIR/touch`):
//! - `source/<commit>` — Dexter's sources at the pinned commit;
//! - `env-server-<commit>`, `env-mcp-<commit>` — the server's environment (PyTorch, MLX, transformers, lerobot) and the
//!   MCP's (the screen client), Python 3.13 that uv keeps in `python/`;
//! - `hub/` — the model, laid out as Hugging Face's cache;
//! - `logs/` — the install's and the server's logs;
//! - `ready.json`.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use super::{model, source};
use crate::speech::asr::local::download::{self, Expected};

/// The Python of both environments: the server's `requires-python` is `>=3.13,<3.14`.
pub const PYTHON: &str = "3.13";
/// About what the two environments and their Python take on disk (measured in the test: 1.7 GB).
pub const ENVIRONMENTS_BYTES: u64 = 1_800_000_000;
/// The hearing models' spare on top of what a download needs.
const SPARE_BYTES: u64 = 200 * 1024 * 1024;

/// A step of the install, for the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "step")]
pub enum Step {
    /// The disk and the sources.
    Checking,
    /// uv builds an environment: the server's (`server`) or the MCP's.
    Environment { server: bool },
    /// The model's files: bytes so far of all of them.
    Model { bytes: u64, total: u64 },
    /// Every file is checked again by its size before `ready.json`.
    Verifying,
}

/// What `ready.json` records: the install is whole for these pins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ready {
    pub commit: String,
    pub revision: String,
    pub installed_at: u64,
}

pub fn server_env(dir: &Path) -> PathBuf {
    dir.join(format!("env-server-{}", &source::COMMIT[..12]))
}

pub fn mcp_env(dir: &Path) -> PathBuf {
    dir.join(format!("env-mcp-{}", &source::COMMIT[..12]))
}

/// An environment's Python.
pub fn python_of(env: &Path) -> PathBuf {
    if cfg!(windows) {
        env.join("Scripts").join("python.exe")
    } else {
        env.join("bin").join("python")
    }
}

pub fn logs(dir: &Path) -> PathBuf {
    dir.join("logs")
}

fn ready_path(dir: &Path) -> PathBuf {
    dir.join("ready.json")
}

fn read_ready(dir: &Path) -> Option<Ready> {
    std::fs::read(ready_path(dir)).ok().and_then(|bytes| serde_json::from_slice::<Ready>(&bytes).ok())
}

/// Whether the install is whole for today's pins: its record, both environments, every model file.
pub fn installed(dir: &Path) -> bool {
    read_ready(dir).is_some_and(|ready| ready.commit == source::COMMIT && ready.revision == model::REVISION)
        && python_of(&server_env(dir)).exists()
        && python_of(&mcp_env(dir)).exists()
        && model::complete(dir)
}

/// Whether an install of older pins was whole here: this DuoWave takes a newer Dexter, and «Обновить» brings it.
pub fn outdated(dir: &Path) -> bool {
    read_ready(dir).is_some_and(|ready| ready.commit != source::COMMIT || ready.revision != model::REVISION)
}

/// What is still to come down: the model's missing bytes, and the environments when they are not there.
pub fn bytes_to_come(dir: &Path) -> u64 {
    let model = model::total_bytes().saturating_sub(model::bytes_on_disk(dir));
    let environments =
        if python_of(&server_env(dir)).exists() && python_of(&mcp_env(dir)).exists() { 0 } else { ENVIRONMENTS_BYTES };
    model + environments
}

/// The whole install. `uv` is the app's own (speech/tts/managed.rs, `find_uv`). Every step is reported; a stop
/// leaves what came down for the next try.
pub async fn install(
    dir: &Path,
    uv: &str,
    http: &reqwest::Client,
    step: &(dyn Fn(Step) + Send + Sync),
    cancel: &CancellationToken,
) -> Result<(), String> {
    step(Step::Checking);
    std::fs::create_dir_all(logs(dir)).map_err(|error| error.to_string())?;
    let need = bytes_to_come(dir) + SPARE_BYTES;
    let free = crate::voice_lab::platform::free_disk_bytes(dir);
    if free < need {
        return Err(crate::tr!(
            "Не поместится: нужно {need} ГБ, свободно {free} ГБ.",
            need = gigabytes(need),
            free = gigabytes(free)
        ));
    }
    source::fetch(http, dir, cancel).await?;
    let sources = source::dir(dir);
    if !python_of(&server_env(dir)).exists() {
        step(Step::Environment { server: true });
        let project = sources.join("src").join("server");
        sync(dir, uv, &server_env(dir), &[arg("--project"), project.display().to_string()], cancel).await?;
    }
    if !python_of(&mcp_env(dir)).exists() {
        step(Step::Environment { server: false });
        let project = [arg("--project"), sources.display().to_string(), arg("--package"), arg("dexter-mcp")];
        sync(dir, uv, &mcp_env(dir), &project, cancel).await?;
    }
    let total = model::total_bytes();
    let mut before = 0u64;
    for file in model::FILES {
        let target = model::place_of(dir, file);
        let progress = |bytes: u64, _: u64| step(Step::Model { bytes: before + bytes, total });
        let fetched = download::fetch(
            http,
            &[model::url_of(file)],
            &target,
            Expected { size: file.size, sha256: file.sha256 },
            &progress,
            cancel,
        )
        .await;
        fetched.map_err(|error| crate::speech::asr::local::words::download_error(&error))?;
        before += file.size;
    }
    step(Step::Verifying);
    let named = model::main_ref(dir);
    if let Some(parent) = named.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(&named, model::REVISION).map_err(|error| error.to_string())?;
    if !model::complete(dir) {
        return Err(crate::tr!("Файлы модели не сошлись по размеру: скачайте заново."));
    }
    let ready = Ready {
        commit: source::COMMIT.into(),
        revision: model::REVISION.into(),
        installed_at: crate::utils::time::now_ms(),
    };
    let bytes = serde_json::to_vec_pretty(&ready).map_err(|error| error.to_string())?;
    std::fs::write(ready_path(dir), bytes).map_err(|error| error.to_string())?;
    // uv's downloads are in the environments now; its cache would only keep a second copy.
    let _ = std::fs::remove_dir_all(dir.join("cache"));
    drop_stale(dir);
    Ok(())
}

/// What older pins left beside today's install: the environments and sources of another commit (an update from
/// v0.1.0 leaves about 1.7 GB of them), and a fetch's unpacked folder that a stop left.
fn stale(dir: &Path) -> Vec<PathBuf> {
    let today = [server_env(dir), mcp_env(dir), source::dir(dir)];
    let mut found = Vec::new();
    let mut look = |folder: &Path, taken: &dyn Fn(&str) -> bool| {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = entry.file_name();
            if taken(&name.to_string_lossy()) && !today.contains(&path) {
                found.push(path);
            }
        }
    };
    look(dir, &|name| name.starts_with("env-server-") || name.starts_with("env-mcp-"));
    look(&dir.join("source"), &|_| true);
    found.sort();
    found
}

/// Removes what older pins left (`stale`), once today's install is whole. What cannot go now stays for the next
/// install.
fn drop_stale(dir: &Path) {
    for path in stale(dir) {
        let gone = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
        if let Err(error) = gone {
            tracing::warn!(target: "touch", "an older Dexter's {} stays: {error}", path.display());
        }
    }
}

/// Everything «Управление экраном» put on disk goes: the model, the environments, the sources, the logs.
pub fn remove(dir: &Path) -> Result<(), String> {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

fn arg(text: &str) -> String {
    text.to_string()
}

fn gigabytes(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1e9).replace('.', ",")
}

/// The arguments of one `uv sync` (besides the project's): the lockfile as it is, no dev tools, the packages built
/// as wheels so the environment does not depend on the sources' folder, Python 3.13.
pub fn sync_args(project: &[String]) -> Vec<String> {
    let mut args = vec![arg("sync")];
    args.extend(project.iter().cloned());
    args.extend(["--frozen", "--no-dev", "--no-editable", "--no-config", "--python", PYTHON].map(arg));
    args
}

/// One environment by `uv sync`, into `env`; its Python and cache inside «Управление экраном»'s folder, its output into
/// the install log. A half-made environment is removed, so the next try starts it over.
async fn sync(dir: &Path, uv: &str, env: &Path, project: &[String], cancel: &CancellationToken) -> Result<(), String> {
    let log_path = logs(dir).join("install.log");
    let log =
        std::fs::OpenOptions::new().create(true).append(true).open(&log_path).map_err(|error| error.to_string())?;
    let err = log.try_clone().map_err(|error| error.to_string())?;
    let mut command = tokio::process::Command::new(uv);
    command
        .args(sync_args(project))
        .env("UV_PROJECT_ENVIRONMENT", env)
        .env("UV_PYTHON_INSTALL_DIR", dir.join("python"))
        .env("UV_CACHE_DIR", dir.join("cache"))
        .env("UV_PYTHON_PREFERENCE", "only-managed")
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(err))
        .kill_on_drop(true);
    let mut child = command.spawn().map_err(|error| crate::tr!("uv не запустился: {error}", error = error))?;
    let status = tokio::select! {
        status = child.wait() => status.map_err(|error| error.to_string())?,
        _ = cancel.cancelled() => {
            let _ = child.kill().await;
            let _ = std::fs::remove_dir_all(env);
            return Err(crate::tr!("остановлено"));
        }
    };
    if status.success() && python_of(env).exists() {
        return Ok(());
    }
    let _ = std::fs::remove_dir_all(env);
    let text = std::fs::read_to_string(&log_path).unwrap_or_default();
    let last = text.lines().map(str::trim).rfind(|line| !line.is_empty()).unwrap_or("");
    Err(crate::tr!("Среда Dexter не собралась: {why}", why = last.chars().take(200).collect::<String>()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_environment_is_synced_from_the_lockfile_as_wheels_with_python_3_13() {
        let args = sync_args(&[arg("--project"), arg("/t/source/server")]);
        assert_eq!(
            args,
            [
                "sync",
                "--project",
                "/t/source/server",
                "--frozen",
                "--no-dev",
                "--no-editable",
                "--no-config",
                "--python",
                "3.13"
            ]
        );
    }

    #[test]
    fn the_environments_are_named_by_the_commit() {
        let dir = Path::new("/t");
        assert_eq!(server_env(dir), Path::new("/t/env-server-ea80ceb79aeb"));
        assert_eq!(mcp_env(dir), Path::new("/t/env-mcp-ea80ceb79aeb"));
    }

    #[test]
    fn nothing_is_installed_until_ready_json_names_todays_pins() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!installed(dir.path()));
        assert_eq!(bytes_to_come(dir.path()), model::total_bytes() + ENVIRONMENTS_BYTES);
        for env in [server_env(dir.path()), mcp_env(dir.path())] {
            let python = python_of(&env);
            std::fs::create_dir_all(python.parent().unwrap()).unwrap();
            std::fs::write(python, "").unwrap();
        }
        for file in model::FILES {
            let place = model::place_of(dir.path(), file);
            std::fs::create_dir_all(place.parent().unwrap()).unwrap();
            std::fs::File::create(&place).unwrap().set_len(file.size).unwrap();
        }
        std::fs::create_dir_all(model::main_ref(dir.path()).parent().unwrap()).unwrap();
        std::fs::write(model::main_ref(dir.path()), model::REVISION).unwrap();
        assert_eq!(bytes_to_come(dir.path()), 0);
        assert!(!installed(dir.path()), "no ready.json yet");
        assert!(!outdated(dir.path()), "a half-made first install is no update");
        let old = Ready { commit: "0".repeat(40), revision: model::REVISION.into(), installed_at: 1 };
        std::fs::write(ready_path(dir.path()), serde_json::to_vec(&old).unwrap()).unwrap();
        assert!(!installed(dir.path()), "another commit's install");
        assert!(outdated(dir.path()), "an older Dexter's install asks for «Обновить»");
        let ready = Ready { commit: source::COMMIT.into(), revision: model::REVISION.into(), installed_at: 1 };
        std::fs::write(ready_path(dir.path()), serde_json::to_vec(&ready).unwrap()).unwrap();
        assert!(installed(dir.path()));
        assert!(!outdated(dir.path()));
        remove(dir.path()).unwrap();
        assert!(!dir.path().exists());
    }

    #[test]
    fn an_update_leaves_only_todays_environments_and_sources() {
        let dir = tempfile::tempdir().unwrap();
        let older =
            ["env-server-92e4d53e40e5", "env-mcp-92e4d53e40e5", "source/92e4d53e40e5", "source/.unpacking-4242"];
        for path in older.iter().map(|path| dir.path().join(path)).chain([
            server_env(dir.path()),
            mcp_env(dir.path()),
            source::dir(dir.path()),
            model::hub_dir(dir.path()),
            logs(dir.path()),
        ]) {
            std::fs::create_dir_all(path.join("bin")).unwrap();
        }
        let mut expected: Vec<PathBuf> = older.iter().map(|path| dir.path().join(path)).collect();
        expected.sort();
        assert_eq!(stale(dir.path()), expected);
        drop_stale(dir.path());
        assert!(stale(dir.path()).is_empty());
        for kept in [server_env(dir.path()), mcp_env(dir.path()), source::dir(dir.path()), model::hub_dir(dir.path())] {
            assert!(kept.exists(), "{}", kept.display());
        }
    }
}
