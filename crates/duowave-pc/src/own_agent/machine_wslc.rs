//! The agent's machine on Windows: a WSL container session (docs/plans/own-agent/agent-on-windows-linux.md, stage 3.3).
//! A session is a virtual machine that Windows runs for this program alone, apart from the person's own Linux systems.
//! In it runs the box's image as one container with no network, the folders given as volumes, DuoWave's settings
//! read-only. The kit's calls: wslc_sys.rs.
//!
//! The line is one pipe, the input and output of `/duowave/line` that DuoWave starts in the container
//! (crates/duowave-line); started again when it ends while the container runs.
//!
//! The container is kept between starts, so what the agent installed in it stays until the box's next number, as a
//! Mac's disk does. The session's own disk lies in the machine's folder, and «Удалить» takes it with the folder.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use duowave_line::{End, Line};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::install::{self, BoxFiles};
use super::machine::{Incoming, MachineState, Stream};
use super::wslc_sys::{
    Container, Kit, Pipe, Refused, Session, Volume, ALREADY_EXISTS, CONTAINER_NOT_FOUND, IMAGE_NOT_FOUND,
};

/// A session that has just ended may hold its name a little longer.
const NAME_WAIT: Duration = Duration::from_secs(20);
/// The container's name in the session, and the mark of what it was made from.
const CONTAINER: &str = "agent";
const MADE_FROM: &str = "container.version";

/// What the machine is made of.
#[derive(Debug, Clone)]
pub struct Spec {
    /// The session's name, this home's own.
    pub session: String,
    /// The machine's folder: the session's disk and the marks.
    pub machine: PathBuf,
    pub files: BoxFiles,
    pub volumes: Vec<Volume>,
    pub environment: Vec<String>,
    pub console: PathBuf,
    pub cpus: u32,
    pub memory_mb: u32,
}

impl Spec {
    /// The image's name as `docker save` wrote it (agent-box/build.sh, `box.json`).
    fn image(&self) -> String {
        self.files.info.image.as_ref().map(|image| image.version.clone()).unwrap_or_default()
    }

    /// What the container is made from: another box or other folders make another container.
    fn made_from(&self) -> String {
        let hash = self.files.info.image.as_ref().map(|image| image.sha256.as_str()).unwrap_or_default();
        format!("{hash} {:?} {:?}", self.volumes, self.environment)
    }
}

/// What runs, shared with the task that keeps the line.
struct Kept {
    container: Container,
    session: Arc<Session>,
}

pub struct Machine {
    kept: Arc<Kept>,
    line: Arc<Mutex<Option<Line>>>,
    keeper: JoinHandle<()>,
}

/// The kit's calls wait for Windows: never on the runtime's own threads.
async fn aside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tokio::task::spawn_blocking(work).await.map_err(|error| error.to_string())
}

fn open(spec: &Spec) -> Result<Kept, String> {
    let kit = Kit::load()?;
    let said = |refused: Refused| crate::tr!(own_agent::machine_did_not_start, why = &refused.to_string());
    let storage = spec.machine.join("session");
    std::fs::create_dir_all(&storage).map_err(|error| format!("{}: {error}", storage.display()))?;
    let until = Instant::now() + NAME_WAIT;
    let session = loop {
        match kit.session(&spec.session, &storage, spec.cpus, spec.memory_mb) {
            Err(refused) if refused.code == ALREADY_EXISTS && Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(500));
            }
            made => break Arc::new(made.map_err(said)?),
        }
    };
    let mark = spec.machine.join(MADE_FROM);
    if spec.files.main().is_file() {
        // The box's number is new here: its image, and none of the old container.
        delete(&session)?;
        session.load_image(&spec.files.main()).map_err(said)?;
        install::image_taken(&spec.machine, &spec.files)?;
    }
    if std::fs::read_to_string(&mark).is_ok_and(|made| made == spec.made_from()) {
        if let Ok(container) = session.open(CONTAINER) {
            match container.start() {
                Ok(()) => return Ok(Kept { container, session }),
                Err(refused) => {
                    tracing::warn!(target: "own_agent", "the container of the last time does not start, a new one is made: {refused}")
                }
            }
        }
    }
    delete(&session)?;
    let container = match session.container(&spec.image(), CONTAINER, &spec.volumes, &spec.environment) {
        Err(refused) if refused.code == IMAGE_NOT_FOUND => {
            // The session's disk is not the one the image went into: the next try brings it again.
            install::image_lost(&spec.machine);
            return Err(said(refused));
        }
        made => made.map_err(said)?,
    };
    container.start().map_err(said)?;
    std::fs::write(&mark, spec.made_from()).map_err(|error| format!("{}: {error}", mark.display()))?;
    Ok(Kept { container, session })
}

fn delete(session: &Arc<Session>) -> Result<(), String> {
    match session.open(CONTAINER) {
        Ok(container) => container.delete().map_err(|refused| refused.to_string()),
        Err(refused) if refused.code == CONTAINER_NOT_FOUND => Ok(()),
        Err(refused) => Err(refused.to_string()),
    }
}

/// The container's console into its log, until it ends.
fn write_console(container: &Container, to: &std::path::Path) {
    let pipes = match container.console() {
        Ok(pipes) => pipes,
        Err(refused) => {
            tracing::warn!(target: "own_agent", "the container's console is not written: {refused}");
            return;
        }
    };
    if let Err(error) = std::fs::File::create(to) {
        tracing::warn!(target: "own_agent", "{}: {error}", to.display());
        return;
    }
    for mut pipe in pipes {
        let Ok(mut log) = std::fs::OpenOptions::new().append(true).open(to) else { continue };
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut pipe, &mut log);
        });
    }
}

/// The two blocking pipes of a process as one stream: a thread for each way.
fn joined(input: Pipe, output: Pipe) -> tokio::io::DuplexStream {
    const ROOM: usize = 256 * 1024;
    let (ours, theirs) = tokio::io::duplex(ROOM);
    let (mut from_us, mut to_us) = tokio::io::split(theirs);
    let runtime = tokio::runtime::Handle::current();
    let writing = runtime.clone();
    std::thread::spawn(move || {
        let mut input = input;
        let mut buf = vec![0u8; 64 * 1024];
        while let Ok(read @ 1..) = writing.block_on(from_us.read(&mut buf)) {
            if std::io::Write::write_all(&mut input, &buf[..read]).is_err() {
                break;
            }
        }
    });
    std::thread::spawn(move || {
        let mut output = output;
        let mut buf = vec![0u8; 64 * 1024];
        while let Ok(read @ 1..) = std::io::Read::read(&mut output, &mut buf) {
            if runtime.block_on(to_us.write_all(&buf[..read])).is_err() {
                break;
            }
        }
        let _ = runtime.block_on(to_us.shutdown());
    });
    ours
}

/// The line kept while the container runs.
async fn keep_line(kept: Arc<Kept>, line: Arc<Mutex<Option<Line>>>, incoming: mpsc::UnboundedSender<Incoming>) {
    loop {
        let of = kept.clone();
        let started = aside(move || {
            let process = of.container.run(&["/duowave/line"])?;
            let pipes = process.pipes()?;
            Ok::<_, Refused>((process, pipes))
        })
        .await;
        match started {
            Ok(Ok((process, (input, output, errors)))) => {
                std::thread::spawn(move || {
                    for said in std::io::BufRead::lines(std::io::BufReader::new(errors)).map_while(Result::ok) {
                        tracing::warn!(target: "own_agent", "the line in the container says: {said}");
                    }
                });
                let (ours, mut calls) = Line::over(joined(input, output), End::DuoWave);
                *line.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(ours);
                while let Some((port, stream)) = calls.recv().await {
                    if incoming.send(Incoming { port: port.into(), stream: Stream::Line(stream) }).is_err() {
                        return;
                    }
                }
                *line.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
                let _ = aside(move || drop(process)).await;
            }
            Ok(Err(refused)) => tracing::warn!(target: "own_agent", "the line in the container: {refused}"),
            Err(error) => tracing::warn!(target: "own_agent", "the line in the container: {error}"),
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
        let of = kept.clone();
        if !aside(move || of.container.runs().unwrap_or(false)).await.unwrap_or(false) {
            return;
        }
        tracing::info!(target: "own_agent", "the line in the container ended: started again");
    }
}

impl Machine {
    pub async fn start(spec: Spec, incoming: mpsc::UnboundedSender<Incoming>) -> Result<Machine, String> {
        let kept = aside(move || {
            let kept = open(&spec)?;
            write_console(&kept.container, &spec.console);
            Ok::<_, String>(kept)
        })
        .await??;
        let kept = Arc::new(kept);
        let line = Arc::new(Mutex::new(None));
        let keeper = tokio::spawn(keep_line(kept.clone(), line.clone(), incoming));
        Ok(Machine { kept, line, keeper })
    }

    pub async fn connect(&self, port: u32) -> Result<duowave_line::Stream, String> {
        let line = self.line.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        let line = line.ok_or("the line to the container is not there yet")?;
        line.open(port as u16).await.map_err(|error| error.to_string())
    }

    pub async fn state(&self) -> MachineState {
        let kept = self.kept.clone();
        let looked = aside(move || if kept.session.ended() { Ok(false) } else { kept.container.runs() }).await;
        match looked {
            Ok(Ok(true)) => MachineState::Running,
            Ok(Ok(false)) => MachineState::Stopped,
            _ => MachineState::Error,
        }
    }

    /// The session ended, and with it all that runs in it.
    pub async fn stop(&self) -> Result<(), String> {
        let kept = self.kept.clone();
        aside(move || kept.session.terminate()).await?.map_err(|refused| refused.to_string())
    }

    /// The line goes, and the session with it: a container that has stopped keeps no virtual machine.
    pub fn close(&self) {
        self.keeper.abort();
        *self.line.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        let kept = self.kept.clone();
        std::thread::spawn(move || {
            let _ = kept.session.terminate();
        });
    }
}
