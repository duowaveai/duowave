//! The trial answer (docs/plans/touch-windows-linux.md, «Which computer fits»): the install on a card ends with the model
//! loaded and asked once as in a work, by the script of its description (trial.py). What machine.rs reads of a computer
//! is an estimate, the card has the last word: a model that does not answer here is not installed, and the page says why.
//! How long the answer took and how much of the card's memory the model took go to the event log and into the record of
//! the install.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;
use tokio_util::sync::CancellationToken;

use super::catalog::Model;
use super::machine::Device;
use super::{install, server};

/// The model is read from the disk and goes through the computer's memory to the card, the first time with nothing of it
/// in the system's cache.
const WITHIN: Duration = Duration::from_secs(10 * 60);
/// Dexter's authors name this delay of an answer as too long for the model: presses begin to miss.
pub const SLOW_MS: u64 = 700;

/// How the card answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trial {
    /// An answer, once the card is warm.
    pub ms: u64,
    /// The card's memory the model took.
    pub memory_mb: u64,
    pub card: String,
}

impl Trial {
    pub fn slow(&self) -> bool {
        self.ms > SLOW_MS
    }
}

/// Why there was no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failed {
    CardMemory,
    OldCard,
    /// PyTorch does not see the card.
    Driver,
    Memory,
    /// Minutes it was given.
    Late(u64),
    /// The script's own words, or the program's end.
    Other(String),
    Stopped,
}

impl Failed {
    /// For the page.
    pub fn words(&self) -> String {
        match self {
            Failed::CardMemory => crate::tr!(touch::trial_card_memory),
            Failed::OldCard => crate::tr!(touch::trial_old_card),
            Failed::Driver => crate::tr!(touch::trial_driver),
            Failed::Memory => crate::tr!(touch::trial_memory),
            Failed::Late(minutes) => crate::tr!(touch::trial_late, minutes = minutes),
            Failed::Other(why) => crate::tr!(touch::trial_failed, why = why),
            Failed::Stopped => crate::tr!(services::stopped_2),
        }
    }

    /// For the event log.
    pub fn why(&self) -> String {
        match self {
            Failed::CardMemory => "card_memory".into(),
            Failed::OldCard => "old_card".into(),
            Failed::Driver => "driver".into(),
            Failed::Memory => "memory".into(),
            Failed::Late(minutes) => format!("no answer in {minutes} min"),
            Failed::Other(why) => why.clone(),
            Failed::Stopped => "stopped".into(),
        }
    }
}

/// The script's line.
#[derive(Deserialize)]
#[serde(untagged)]
enum Said {
    Answered(Trial),
    Failed { failed: String, why: String },
}

/// Asks the model on the device: its environment and its files are in place already (install.rs).
pub async fn run(
    dir: &Path,
    model: &'static Model,
    device: Device,
    cancel: &CancellationToken,
) -> Result<Trial, Failed> {
    let other = |error: std::io::Error| Failed::Other(error.to_string());
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(install::logs(dir).join("install.log"))
        .map_err(other)?;
    let mut command = crate::utils::process::quiet(install::python_of(&install::server_env(dir, model)));
    command
        .args(["-c", model.trial, device.torch()])
        .env_clear()
        .envs(server::env_of(dir, model, device))
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(log))
        .kill_on_drop(true);
    let mut child = command.spawn().map_err(other)?;
    let mut output = child.stdout.take();
    let answer = async {
        let mut said = String::new();
        if let Some(output) = output.as_mut() {
            let _ = output.read_to_string(&mut said).await;
        }
        (said, child.wait().await)
    };
    let ended = tokio::select! {
        ended = tokio::time::timeout(WITHIN, answer) => ended,
        _ = cancel.cancelled() => {
            server::kill(&mut child).await;
            return Err(Failed::Stopped);
        }
    };
    let Ok((said, status)) = ended else {
        server::kill(&mut child).await;
        return Err(Failed::Late(WITHIN.as_secs() / 60));
    };
    read(&said, &status.map_err(other)?)
}

/// What came back: the script's last line, or how it ended without one.
fn read(said: &str, status: &std::process::ExitStatus) -> Result<Trial, Failed> {
    let line = said.lines().rev().find_map(|line| serde_json::from_str::<Said>(line.trim()).ok());
    match line {
        Some(Said::Answered(trial)) => Ok(trial),
        Some(Said::Failed { failed, why }) => Err(match failed.as_str() {
            "cardMemory" => Failed::CardMemory,
            "oldCard" => Failed::OldCard,
            "driver" => Failed::Driver,
            "memory" => Failed::Memory,
            _ => Failed::Other(why),
        }),
        // Linux ends the program that ran the computer out of memory with SIGKILL, before it could say a word.
        None if killed(status) => Err(Failed::Memory),
        None => Err(Failed::Other(status.to_string())),
    }
}

#[cfg(unix)]
fn killed(status: &std::process::ExitStatus) -> bool {
    std::os::unix::process::ExitStatusExt::signal(status) == Some(libc::SIGKILL)
}

#[cfg(not(unix))]
fn killed(_: &std::process::ExitStatus) -> bool {
    false
}

#[cfg(unix)]
#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt;

    fn ended(raw: i32) -> std::process::ExitStatus {
        std::process::ExitStatus::from_raw(raw)
    }

    #[test]
    fn the_last_line_of_the_script_is_its_answer() {
        let said = "Loading…\n{\"ms\": 412, \"memoryMb\": 6021, \"card\": \"NVIDIA GeForce RTX 3060\"}\n";
        let trial = read(said, &ended(0)).unwrap();
        assert_eq!(trial, Trial { ms: 412, memory_mb: 6021, card: "NVIDIA GeForce RTX 3060".into() });
        assert!(!trial.slow() && Trial { ms: 701, ..trial }.slow());
    }

    #[test]
    fn a_failure_is_told_by_its_kind() {
        let said =
            |kind: &str| read(&format!("{{\"failed\": \"{kind}\", \"why\": \"CUDA…\"}}"), &ended(0)).unwrap_err();
        assert_eq!(said("cardMemory"), Failed::CardMemory);
        assert_eq!(said("oldCard"), Failed::OldCard);
        assert_eq!(said("driver"), Failed::Driver);
        assert_eq!(said("memory"), Failed::Memory);
        assert_eq!(said("other"), Failed::Other("CUDA…".into()));
        assert_eq!(read("", &ended(libc::SIGKILL)).unwrap_err(), Failed::Memory);
        assert!(matches!(read("Traceback\n", &ended(256)).unwrap_err(), Failed::Other(_)));
    }

    /// The script against stand-ins for PyTorch and Dexter: it answers by a line of JSON whatever happens.
    #[test]
    fn the_script_answers_with_one_line_whatever_happens() {
        let stands = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let place = stands.path().join(path);
            std::fs::create_dir_all(place.parent().unwrap()).unwrap();
            std::fs::write(place, text).unwrap();
        };
        write(
            "torch.py",
            "import os\n\
             class device:\n    def __init__(self, name): self.type = name.split(':')[0]\n\
             class cuda:\n\
             \x20   is_available = staticmethod(lambda: os.environ['CARD'] != 'none')\n\
             \x20   max_memory_reserved = staticmethod(lambda device: 5 * 2**30)\n\
             \x20   get_device_name = staticmethod(lambda device: 'NVIDIA GeForce RTX 3060')\n",
        );
        write("PIL/__init__.py", "");
        write(
            "PIL/Image.py",
            "class new:\n    def __init__(self, *_): pass\n    def save(self, to, _): to.write(b'jpeg')\n",
        );
        write("dexter_model/__init__.py", "");
        write("dexter_model/episode.py", "format_task_prompt = lambda *words: words\n");
        write("dexter_server/__init__.py", "");
        write(
            "dexter_server/config.py",
            "class Size: width, height = 1280, 720\nCAPTURE_SIZES = (Size,)\nPROBE_INSTRUCTION = 'Move'\nPROMPT_DEVICE = 'pc'\n",
        );
        write("dexter_server/runner.py", "download_model_dir = lambda: 'model'\n");
        write(
            "dexter_server/session.py",
            "class JpegFrame:\n    read = staticmethod(lambda raw: raw)\nbuild_probe = lambda checkpoint, prompt, frame: (prompt, frame)\n",
        );
        write(
            "dexter_server/server.py",
            "import os\n\
             class Runner:\n    checkpoint = None\n    def run(self, fire):\n        if os.environ['CARD'] == 'full': raise RuntimeError('CUDA out of memory. Tried to allocate 2.00 GiB')\n        if os.environ['CARD'] == 'old': raise RuntimeError('CUDA error: no kernel image is available for execution on the device')\n\
             load_runner = lambda model, device: Runner()\n",
        );
        let ask = |card: &str| {
            let output = std::process::Command::new("python3")
                .args(["-c", super::super::catalog::DEXTER_1.trial, "cuda:0"])
                .env("PYTHONPATH", stands.path())
                .env("CARD", card)
                .output();
            output.ok().map(|output| read(&String::from_utf8_lossy(&output.stdout), &output.status))
        };
        let Some(good) = ask("good") else {
            eprintln!("no python3 here, the trial's script is not run");
            return;
        };
        let good = good.unwrap();
        assert_eq!((good.memory_mb, good.card.as_str()), (5 * 1024, "NVIDIA GeForce RTX 3060"));
        assert_eq!(ask("none").unwrap().unwrap_err(), Failed::Driver);
        assert_eq!(ask("full").unwrap().unwrap_err(), Failed::CardMemory);
        assert_eq!(ask("old").unwrap().unwrap_err(), Failed::OldCard);
    }
}
