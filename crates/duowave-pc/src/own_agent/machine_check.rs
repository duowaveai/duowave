//! What every kind of machine must pass (docs/plans/own-agent/agent-on-windows-linux.md, the seam's point 8), run
//! against a real box. By hand and in CI (.github/workflows/agent-machine.yml), never with the ordinary tests, as it
//! takes a box and a computer that can run it:
//!
//! ```text
//! agent-box/build.sh light
//! cargo build -p duowave-pc --features agent-machine --example agent_machine_worker
//! AGENT_BOX_FILE=agent-box/dist/duowave-agent-box-light-2-x86_64.tar AGENT_MACHINE=krun \\
//!     AGENT_MACHINE_WORKER=target/debug/examples/agent_machine_worker \\
//!     cargo test -p duowave-pc --features agent-machine machine_check -- --ignored --nocapture this_computers_machine
//! ```
//!
//! `the_image_over_one_pipe` runs the box's image in Docker as a WSL container session runs it on Windows: no network,
//! the folders as volumes, the line over the pipes of `/duowave/line`. So the box's half of the Windows machine is
//! tried without Windows.
//!
//! `killed_and_started_again` kills a DuoWave whose machine is on and starts the machine again.
//!
//! What looks around inside is a script the settings' `.env` starts, as agent-box/init reads that file as root before
//! the agent: no box needs anything for the check.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

use super::machine::{Backend, Incoming, Machine, MachineState, Made, Stream};
use super::{boxes, config, install, proxy, Paths, API_PORT, CONTROL_PORT, DOOR_PORT, PROXY_PORT};

/// The agent's own key in the check.
/// Long, as DuoWave's own: Hermes does not open its API with a key under 16 characters.
const KEY: &str = "machine-check-machine-check-0123";
/// Looks around inside and writes what it saw, a line each, into the agent's home.
const LOOKS: &str = r#"#!/bin/bash
out=/opt/data/look.out
say() { echo "$1=$2" >> "$out"; }
rm -f "$out"
say net "$(ip -o link show up | awk -F': ' '{print $2}' | tr '\n' ' ' | sed 's/ $//')"
for _ in $(seq 1 60); do
    door=$(curl -s -m 5 --noproxy '*' http://127.0.0.1:7781/look) && break
    sleep 0.5
done
say door "$door"
say home_network "$(curl -s -o /dev/null -m 10 -w '%{http_code}' -x http://127.0.0.1:3128 http://192.168.1.1/)"
say straight "$(curl -s -o /dev/null -m 3 -w '%{http_code}' --noproxy '*' http://1.1.1.1/)"
echo inside > /opt/data/DuoWave/Agent/made-inside.txt
ln -s made-inside.txt /opt/data/look.link
touch /duowave/policy/changed 2> /dev/null
# A machine of its own mounts the shares by itself, so root in it may mount the settings again, for writing.
mkdir -p /mnt/again
mount -t virtiofs -o rw duowave-policy /mnt/again 2> /dev/null && say again mounted
touch /mnt/again/changed 2> /dev/null
echo API_SERVER_KEY=changed >> /mnt/again/.env 2> /dev/null
umount /mnt/again 2> /dev/null
# A container's root mounts nothing: neither a folder of the computer's nor anything else.
mount -t tmpfs none /mnt/again 2> /dev/null && say mounts yes || say mounts no
# Its own disk, not a shared folder: it outlives this start.
say kept "$(cat /var/lib/duowave-kept 2> /dev/null)"
echo yes > /var/lib/duowave-kept
sync
say project "$(cat /opt/data/DuoWave/Projects/given.txt)"
say done yes
"#;

type Opens = dyn Fn(u32) -> BoxFuture<'static, Result<Stream, String>> + Send + Sync;

/// A started machine and what it was started with.
struct Tried<'a> {
    box_id: String,
    /// The box runs as a container in somebody's machine, not as a machine of its own.
    container: bool,
    paths: &'a Paths,
    home: PathBuf,
    opens: Box<Opens>,
}

fn paths_in(root: &Path) -> Paths {
    Paths { agent: root.join("agent"), home_files: root.join("DuoWave") }
}

/// The folders of a check, with the settings and the script that looks around.
fn folders(root: &Path, kind: &boxes::BoxKind) -> Paths {
    let paths = paths_in(root);
    let home = paths.home(kind);
    for folder in [home.clone(), paths.logs(), paths.agent_folder(), paths.projects_folder()] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::fs::write(paths.projects_folder().join("given.txt"), "given").unwrap();
    config::write(&paths.policy(), KEY).unwrap();
    std::fs::write(home.join("look.sh"), LOOKS).unwrap();
    let env = paths.policy().join(".env");
    let own = std::fs::read_to_string(&env).unwrap();
    std::fs::write(&env, format!("{own}( bash /opt/data/look.sh > /dev/null 2>&1 & )\n")).unwrap();
    paths
}

/// DuoWave's side of the line: a door that says «door», and the real proxy with the default rights. What came on
/// which port is kept.
fn serve(mut incoming: mpsc::UnboundedReceiver<Incoming>) -> Arc<Mutex<Vec<u32>>> {
    let came = Arc::new(Mutex::new(Vec::new()));
    let kept = came.clone();
    tokio::spawn(async move {
        let log = Arc::new(proxy::NetLog::new(None));
        while let Some(Incoming { port, mut stream }) = incoming.recv().await {
            kept.lock().unwrap().push(port);
            let log = log.clone();
            tokio::spawn(async move {
                match port {
                    DOOR_PORT => {
                        let mut asked = [0u8; 4096];
                        let _ = stream.read(&mut asked).await;
                        let answer = "HTTP/1.1 200 OK\r\ncontent-length: 4\r\nconnection: close\r\n\r\ndoor";
                        let _ = stream.write_all(answer.as_bytes()).await;
                        let _ = stream.shutdown().await;
                    }
                    PROXY_PORT => {
                        proxy::serve(stream, &log, proxy::Rules::now(&super::rights::Rights::default())).await
                    }
                    other => panic!("the machine called port {other}"),
                }
            });
        }
    });
    came
}

impl Tried<'_> {
    /// A control word and its whole answer, as bytes.
    async fn ask(&self, word: &str, with: &[u8]) -> Result<Vec<u8>, String> {
        let mut stream = (self.opens)(CONTROL_PORT).await?;
        let mut asked = format!("{word}\n").into_bytes();
        asked.extend_from_slice(with);
        stream.write_all(&asked).await.map_err(|error| error.to_string())?;
        stream.flush().await.map_err(|error| error.to_string())?;
        let mut answer = Vec::new();
        let read = tokio::time::timeout(Duration::from_secs(60), stream.read_to_end(&mut answer)).await;
        match read {
            Err(_) => Err(format!("{word}: no end")),
            // The machine may go before the answer's end is said (`stop`).
            Ok(Err(error)) if answer.is_empty() => Err(error.to_string()),
            Ok(_) => Ok(answer),
        }
    }

    async fn word(&self, word: &str) -> String {
        let answer = self.ask(word, &[]).await.unwrap_or_else(|error| format!("no answer: {error}").into_bytes());
        String::from_utf8_lossy(&answer).trim().to_string()
    }

    async fn until(&self, what: &str, wait: Duration, mut done: impl AsyncFnMut() -> bool) {
        let from = Instant::now();
        while !done().await {
            assert!(from.elapsed() < wait, "{what}: not in {wait:?}");
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        eprintln!("{what}: {:.1} s", from.elapsed().as_secs_f32());
    }

    /// The agent's API answers with its key.
    async fn agent_answers(&self) -> bool {
        let Ok(mut stream) = (self.opens)(API_PORT).await else { return false };
        let asked = format!("GET /v1/models HTTP/1.0\r\nHost: agent\r\nAuthorization: Bearer {KEY}\r\n\r\n");
        if stream.write_all(asked.as_bytes()).await.is_err() {
            return false;
        }
        let mut answer = [0u8; 64];
        let read = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut answer)).await;
        matches!(read, Ok(Ok(read)) if String::from_utf8_lossy(&answer[..read]).contains(" 200 "))
    }

    /// The whole list, up to `stop`.
    async fn passes(&self, came: &Mutex<Vec<u32>>) {
        self.until("the machine answers", Duration::from_secs(90), async || self.word("ping").await == "pong").await;
        assert_eq!(self.word("box").await, self.box_id);
        assert_eq!(self.word("state").await, "running");
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        assert_eq!(self.word(&format!("time {now}")).await, "ok");
        let (memory, disk) = super::stats_of(&self.word("stats").await);
        assert!(memory.is_some_and(|memory| memory.total_mb > 100), "{memory:?}");
        assert!(disk.is_some_and(|disk| disk.total_gb > 1.0), "{disk:?}");
        self.until("the agent answers", super::AGENT_READY, async || self.agent_answers().await).await;

        let out = self.home.join("look.out");
        let text = || std::fs::read_to_string(&out).unwrap_or_default();
        self.until("it has looked around", Duration::from_secs(60), async || text().contains("done=yes")).await;
        let saw = text();
        eprintln!("{saw}");
        let said = |name: &str| {
            saw.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix('=')).unwrap_or("nothing").to_string()
        };
        // Those that are up: a kernel may have stubs of tunnels, down and with no address.
        assert_eq!(said("net"), "lo", "no network but the line");
        assert_eq!(said("door"), "door", "the door reaches DuoWave");
        assert_eq!(said("home_network"), "403", "the proxy refuses the home network");
        assert_eq!(said("straight"), "000", "no way out past DuoWave");
        assert!(!self.paths.policy().join("changed").exists(), "DuoWave's settings are read-only");
        let settings = std::fs::read_to_string(self.paths.policy().join(".env")).unwrap();
        assert!(!settings.contains("changed"), "and stay as written, whatever root inside does");
        // On Windows the folders are Windows's own to give, and a mount would be a way to the rest of its disk.
        if self.container {
            assert_eq!(said("mounts"), "no", "a container's root mounts nothing");
        }
        assert_eq!(said("project"), "given", "the person's folder is there");
        let made = self.paths.agent_folder().join("made-inside.txt");
        assert_eq!(std::fs::read_to_string(&made).unwrap(), "inside\n", "its file is the person's");
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            // SAFETY: a plain getter.
            assert_eq!(std::fs::metadata(&made).unwrap().uid(), unsafe { libc::getuid() }, "and the person owns it");
        }
        {
            let came = came.lock().unwrap();
            assert!(came.contains(&DOOR_PORT) && came.contains(&PROXY_PORT), "{came:?}");
        }

        // The home carried out and in again.
        assert_eq!(self.word("home-out").await, "not held");
        let held = self.word("hold").await;
        assert!(["holding", "held"].contains(&held.as_str()), "{held}");
        self.until("it is held", Duration::from_secs(40), async || self.word("hold").await == "held").await;
        assert!(!self.agent_answers().await, "a held machine's agent does not run");
        std::fs::write(self.home.join("carried.txt"), "carried").unwrap();
        let home = self.ask("home-out", &[]).await.unwrap();
        eprintln!("the home is {} bytes", home.len());
        let mut names = Vec::new();
        for entry in tar::Archive::new(flate2::read::GzDecoder::new(home.as_slice())).entries().unwrap() {
            names.push(entry.unwrap().path().unwrap().to_string_lossy().to_string());
        }
        assert!(names.iter().any(|name| name.ends_with("carried.txt")), "{names:?}");
        assert!(!names.iter().any(|name| name.contains("made-inside.txt")), "the person's folders stay out");
        std::fs::remove_file(self.home.join("carried.txt")).unwrap();
        let answer = self.ask(&format!("home-in {}", home.len()), &home).await.unwrap();
        assert_eq!(String::from_utf8_lossy(&answer).trim(), "ok");
        assert_eq!(std::fs::read_to_string(self.home.join("carried.txt")).unwrap(), "carried");
        assert_eq!(self.word("go").await, "starting");
        self.until("the agent answers again", super::AGENT_READY, async || self.agent_answers().await).await;
        assert_eq!(self.word("stop").await, "stopping");
    }
}

/// A check that failed says what the machine's console had: the folder goes with the check.
struct Console(PathBuf);

impl Drop for Console {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let console = std::fs::read(&self.0).unwrap_or_default();
            let console = String::from_utf8_lossy(&console).to_string();
            let from = console.lines().count().saturating_sub(60);
            eprintln!("its console:\n{}", console.lines().skip(from).collect::<Vec<_>>().join("\n"));
        }
    }
}

fn box_file() -> PathBuf {
    PathBuf::from(std::env::var_os("AGENT_BOX_FILE").expect("AGENT_BOX_FILE: the box to try"))
}

/// A machine started in a folder as DuoWave starts it.
struct Up {
    box_id: String,
    kind: &'static boxes::BoxKind,
    machine_is_a_container: bool,
    paths: Paths,
    machine: Arc<Machine>,
    came: Arc<Mutex<Vec<u32>>>,
}

impl Up {
    /// The machine AGENT_MACHINE names, or this system's own.
    async fn start(root: &Path) -> Up {
        // What DuoWave says of the machine: on a computer far away the log is all there is.
        let _ = tracing_subscriber::fmt().with_env_filter("own_agent=trace").with_writer(std::io::stderr).try_init();
        let kind = std::env::var("AGENT_MACHINE").unwrap_or_default();
        let kind = match kind.as_str() {
            "krun" => crate::config::AgentMachineKind::Krun,
            "wslc" => crate::config::AgentMachineKind::Wslc,
            _ => crate::config::AgentMachineKind::System,
        };
        let backend = Backend::of(&crate::config::AgentMachineConfig { kind, ..Default::default() });
        let standing = tokio::task::spawn_blocking({
            let backend = backend.clone();
            move || backend.standing(&super::machine::Around { local_boxes: true, managed: true, ..Default::default() })
        });
        let standing = standing.await.unwrap();
        assert!(standing.is_ready(), "{backend:?}: {standing:?}");
        let file = box_file();
        let (box_id, form) = install::box_of(&file).expect("a box file");
        assert_eq!(Some(form), backend.form(), "the other form of the box");
        let kind = boxes::by_id(&box_id).unwrap();
        let paths = folders(root, kind);
        let place = install::Place { boxes: paths.boxes(kind), machine: paths.machine(kind), form };
        let from = Instant::now();
        let files =
            install::prepare(&place, kind, install::Source::Local(file), &|_| {}, &Default::default()).await.unwrap();
        eprintln!("the box is ready: {:.1} s", from.elapsed().as_secs_f32());
        let made = Made { machine: paths.machine(kind), home: paths.home(kind), ram_mb: kind.ram_mb };
        let launch = backend.launch(files, &made, &paths).unwrap();
        let (tx, rx) = mpsc::unbounded_channel();
        let from = Instant::now();
        let machine = Arc::new(Machine::start(launch, tx).await.unwrap());
        eprintln!("the machine is started: {:.1} s, held by {:?}", from.elapsed().as_secs_f32(), machine.fences());
        let machine_is_a_container = form == super::release::Form::Image;
        Up { box_id, kind, machine_is_a_container, paths, machine, came: serve(rx) }
    }

    fn tried(&self) -> Tried<'_> {
        let machine = self.machine.clone();
        let opens = move |port| -> BoxFuture<'static, Result<Stream, String>> {
            let machine = machine.clone();
            Box::pin(async move { machine.connect(port).await })
        };
        let home = self.paths.home(self.kind);
        let container = self.machine_is_a_container;
        Tried { box_id: self.box_id.clone(), container, paths: &self.paths, home, opens: Box::new(opens) }
    }

    /// After its `stop`: off by itself, and let go.
    async fn ends(self) {
        let off = async || self.machine.state().await == MachineState::Stopped;
        self.tried().until("the machine is off", Duration::from_secs(30), off).await;
        self.machine.close();
    }
}

/// The machine of this computer, started as DuoWave starts it and put through the list.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a box (AGENT_BOX_FILE) and a computer that runs machines"]
async fn this_computers_machine() {
    let root = tempfile::tempdir().unwrap();
    let _console = Console(paths_in(root.path()).logs().join("console.log"));
    let up = Up::start(root.path()).await;
    up.tried().passes(&up.came).await;
    up.ends().await;
}

/// The virtual machines this computer runs, by the programs that carry them; none where they are not known.
fn machines_run() -> usize {
    if !cfg!(windows) {
        return 0;
    }
    let list = std::process::Command::new("tasklist").args(["/fo", "csv", "/nh"]).output().unwrap();
    let list = String::from_utf8_lossy(&list.stdout).to_lowercase();
    list.lines().filter(|line| line.starts_with("\"vmmem") || line.starts_with("\"vmwp")).count()
}

/// DuoWave killed with its machine on, and started again at once: the same home, the machine's own disk as it was, and
/// after the end nothing of either is left. The killed DuoWave is this same check, run once more with a folder given.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a box (AGENT_BOX_FILE) and a computer that runs machines"]
async fn killed_and_started_again() {
    const FOLDER: &str = "AGENT_CHECK_KILLED_IN";
    const UP: &str = "up";
    async fn looked(up: &Up) -> String {
        let tried = up.tried();
        tried.until("the agent answers", super::AGENT_READY, async || tried.agent_answers().await).await;
        let out = tried.home.join("look.out");
        let text = || std::fs::read_to_string(&out).unwrap_or_default();
        tried.until("it has looked around", Duration::from_secs(60), async || text().contains("done=yes")).await;
        text()
    }
    if let Some(root) = std::env::var_os(FOLDER).map(PathBuf::from) {
        let up = Up::start(&root).await;
        assert!(looked(&up).await.contains("kept=\n"), "a new machine");
        std::fs::write(root.join(UP), "").unwrap();
        return std::future::pending().await;
    }

    let root = tempfile::tempdir().unwrap();
    let _console = Console(paths_in(root.path()).logs().join("console.log"));
    let before = machines_run();
    let mut killed = tokio::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--nocapture", "--exact", "own_agent::machine_check::killed_and_started_again"])
        .env(FOLDER, root.path())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let from = Instant::now();
    while !root.path().join(UP).exists() {
        assert!(killed.try_wait().unwrap().is_none(), "the first DuoWave ended by itself");
        assert!(from.elapsed() < Duration::from_secs(600), "the first DuoWave did not come up");
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    eprintln!("virtual machines: {before} before, {} with it", machines_run());
    killed.kill().await.unwrap();
    eprintln!("DuoWave is killed");

    let kind = boxes::by_id(&install::box_of(&box_file()).unwrap().0).unwrap();
    let home = paths_in(root.path()).home(kind);
    std::fs::remove_file(home.join("look.out")).unwrap();
    let up = Up::start(root.path()).await;
    let saw = looked(&up).await;
    assert!(saw.contains("kept=yes"), "the machine's own disk is as it was: {saw}");
    assert_eq!(up.tried().word("stop").await, "stopping");
    up.ends().await;
    let from = Instant::now();
    while machines_run() > before {
        assert!(from.elapsed() < Duration::from_secs(90), "{} virtual machines, {before} before", machines_run());
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    eprintln!("nothing is left: {:.1} s", from.elapsed().as_secs_f32());
}

/// The box's image as WSL runs it, by Docker.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a box's image (AGENT_BOX_FILE) and Docker"]
async fn the_image_over_one_pipe() {
    use std::process::Stdio;
    use tokio::process::Command;

    async fn docker(arguments: &[&str]) -> String {
        let output = Command::new("docker").args(arguments).output().await.unwrap();
        assert!(output.status.success(), "docker {arguments:?}: {}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }
    /// The container goes with the check, however it ends.
    struct Gone(String);
    impl Drop for Gone {
        fn drop(&mut self) {
            let _ = std::process::Command::new("docker").args(["rm", "-f", &self.0]).output();
        }
    }

    let file = box_file();
    let (id, form) = install::box_of(&file).expect("a box file");
    assert_eq!(form, super::release::Form::Image);
    let kind = boxes::by_id(&id).unwrap();
    // Docker on a Mac shares the person's folders, not every temporary one.
    let root = tempfile::tempdir_in(file.parent().unwrap()).unwrap();
    let paths = folders(root.path(), kind);
    let place = install::Place { boxes: paths.boxes(kind), machine: paths.machine(kind), form };
    let files =
        install::prepare(&place, kind, install::Source::Local(file), &|_| {}, &Default::default()).await.unwrap();
    docker(&["load", "-q", "-i", &files.main().to_string_lossy()]).await;
    let image = files.info.image.as_ref().unwrap().version.clone();
    let name = format!("duowave-machine-check-{}", crate::utils::ids::random_hex(4));
    let volumes = [
        (paths.policy(), "/duowave/policy:ro"),
        (paths.home(kind), "/opt/data"),
        (paths.agent_folder(), "/opt/data/DuoWave/Agent"),
        (paths.projects_folder(), "/opt/data/DuoWave/Projects"),
    ]
    .map(|(here, inside)| format!("{}:{inside}", here.canonicalize().unwrap().display()));
    let mut run = vec!["run", "-d", "--name", &name, "--network", "none"];
    for volume in &volumes {
        run.extend(["-v", volume.as_str()]);
    }
    run.push(&image);
    let _gone = Gone(name.clone());
    docker(&run).await;

    let mut line = Command::new("docker")
        .args(["exec", "-i", &name, "/duowave/line"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let pipe = tokio::io::join(line.stdout.take().unwrap(), line.stdin.take().unwrap());
    let (opener, mut calls) = duowave_line::Line::over(pipe, duowave_line::End::DuoWave);
    let (tx, rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some((port, stream)) = calls.recv().await {
            let _ = tx.send(Incoming { port: port.into(), stream: Stream::Line(stream) });
        }
    });
    let came = serve(rx);
    let opens = move |port: u32| -> BoxFuture<'static, Result<Stream, String>> {
        let opener = opener.clone();
        Box::pin(async move { opener.open(port as u16).await.map(Stream::Line).map_err(|error| error.to_string()) })
    };
    let tried = Tried { box_id: id, container: true, paths: &paths, home: paths.home(kind), opens: Box::new(opens) };
    tried.passes(&came).await;
    let ended = async || docker(&["inspect", "-f", "{{.State.Running}}", &name]).await == "false";
    tried.until("the container has ended", Duration::from_secs(30), ended).await;
    eprintln!("its console:\n{}", docker(&["logs", "--tail", "15", &name]).await);
}
