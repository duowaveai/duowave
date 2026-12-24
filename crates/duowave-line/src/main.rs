//! The box's end of the line over one pipe: /duowave/line in the image for a machine another system keeps
//! (agent-box/init, DUOWAVE_MACHINE=line). DuoWave starts it in the container and holds its input and output, which are
//! the pipe. Nothing else goes to its output.
//!
//! - what the agent calls on 127.0.0.1:7781 and :3128 goes to DuoWave;
//! - what DuoWave opens goes to the agent's API on 127.0.0.1:8642, or to a /duowave/control of its own: the control word
//!   has no port in the container, so the agent cannot say it here.
//!
//! It ends with the pipe. DuoWave starts it again when it ends.

#[cfg(unix)]
mod end {
    use std::path::{Path, PathBuf};
    use std::process::Stdio;

    use duowave_line::{End, Line, Stream};
    use tokio::io::{copy_bidirectional, join, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    /// The line's ports (agent-box/README.md, «The machine's line»).
    const DOOR: u16 = 7781;
    const PROXY: u16 = 3128;
    const API: u16 = 8642;
    const CONTROL: u16 = 1024;

    fn said(name: &str, otherwise: &str) -> PathBuf {
        std::env::var_os(name).map(PathBuf::from).unwrap_or_else(|| otherwise.into())
    }

    /// The agent's calls to one of DuoWave's ports.
    async fn relay(listener: TcpListener, port: u16, line: Line) {
        loop {
            let Ok((mut call, _)) = listener.accept().await else {
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                continue;
            };
            let line = line.clone();
            tokio::spawn(async move {
                let _ = call.set_nodelay(true);
                if let Ok(mut stream) = line.open(port).await {
                    let _ = copy_bidirectional(&mut call, &mut stream).await;
                }
            });
        }
    }

    async fn api(mut stream: Stream) {
        if let Ok(mut agent) = TcpStream::connect(("127.0.0.1", API)).await {
            let _ = agent.set_nodelay(true);
            let _ = copy_bidirectional(&mut stream, &mut agent).await;
        }
    }

    /// One control word: a program of its own for each, its output is the answer.
    async fn control(stream: Stream, program: &Path) {
        let started = tokio::process::Command::new(program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn();
        let Ok(mut child) = started else { return };
        let (Some(mut asks), Some(mut answers)) = (child.stdin.take(), child.stdout.take()) else { return };
        let (mut from, mut to) = tokio::io::split(stream);
        // The word, and for `home-in` the archive after it. It may never end: the answer's end is the end.
        let words = tokio::spawn(async move {
            let _ = tokio::io::copy(&mut from, &mut asks).await;
        });
        let _ = tokio::io::copy(&mut answers, &mut to).await;
        let _ = to.shutdown().await;
        words.abort();
        let _ = child.wait().await;
    }

    pub async fn run() -> std::io::Result<()> {
        let program = said("DUOWAVE_CONTROL", "/duowave/control");
        let mark = said("DUOWAVE_LINE_MARK", "/run/duowave/line");
        let door = TcpListener::bind(("127.0.0.1", DOOR)).await?;
        let proxy = TcpListener::bind(("127.0.0.1", PROXY)).await?;
        let (line, mut incoming) = Line::over(join(tokio::io::stdin(), tokio::io::stdout()), End::Box);
        tokio::spawn(relay(door, DOOR, line.clone()));
        tokio::spawn(relay(proxy, PROXY, line));
        // The agent waits for this mark at its start (agent-box/init).
        let _ = std::fs::write(&mark, b"");
        while let Some((port, stream)) = incoming.recv().await {
            match port {
                API => {
                    tokio::spawn(api(stream));
                }
                CONTROL => {
                    let program = program.clone();
                    tokio::spawn(async move { control(stream, &program).await });
                }
                _ => drop(stream),
            }
        }
        let _ = std::fs::remove_file(&mark);
        Ok(())
    }
}

#[cfg(unix)]
fn main() {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
    let ended = runtime.block_on(end::run());
    if let Err(error) = &ended {
        eprintln!("[duowave] the line: {error}");
    }
    // Not by return: the runtime would wait for the read of the input that never ends.
    std::process::exit(i32::from(ended.is_err()));
}

#[cfg(not(unix))]
fn main() {
    eprintln!("the box's end of the line runs in the box");
    std::process::exit(2);
}
