//! The door (docs/plans/touch-windows-linux.md, «The door»): on Windows and Linux Dexter's client asks DuoWave before
//! each press, and posts nothing without a yes. A Mac needs none: there the app's event tap sees every press. The
//! launcher (mcp_launcher.py) wraps the one object Dexter posts through and asks here; the app reads what is under the
//! press, and its gate (`guard::Gate`) decides.
//!
//! A listener on this computer's own address, for one session and one program: whoever connects says the session's key
//! first, and then the door takes nobody else. One line of JSON each way. A question names itself and has a number, and
//! the answer carries it, so another question joins without a change of this one: «where is it» for a computer without
//! a card (the plan's «Later: without a card»).

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

/// Where the launcher reads the door's address and the session's key.
pub const ADDRESS: &str = "DUOWAVE_DOOR";
pub const KEY: &str = "DUOWAVE_DOOR_KEY";
/// How long a program that connected has to say the key.
const KEY_WITHIN: Duration = Duration::from_secs(2);
/// The key's length in characters.
const KEY_CHARS: usize = 32;

/// A press Dexter's client is about to post.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "press", rename_all = "lowercase")]
pub enum Asked {
    /// A mouse button goes down here: in pixels of the desktop on Windows and X11, in points of the shared display on
    /// Wayland.
    Mouse { at: (i32, i32) },
    /// These keys, as Dexter names them: `ctrl`, `enter`, `t`.
    Keys { keys: Vec<String> },
}

/// Who answers at the door: the app's hands (`AtApp`).
pub trait Keeper: Send + Sync {
    /// Whether this press may be posted. Err: not, with the words for Dexter's report.
    fn may(&self, press: &Asked) -> Result<(), String>;
    /// The keys the door let through went down and up.
    fn pressed(&self) {}
}

/// The app answers, through its port.
pub struct AtApp;

impl Keeper for AtApp {
    fn may(&self, press: &Asked) -> Result<(), String> {
        super::port::port().ok_or_else(|| "DuoWave's app is not here".to_string())?.press(press)
    }

    fn pressed(&self) {
        if let Some(port) = super::port::port() {
            port.pressed();
        }
    }
}

/// An open door. It closes when it is dropped.
pub struct Door {
    port: u16,
    key: String,
    task: tokio::task::JoinHandle<()>,
}

impl Door {
    pub async fn open(keeper: Arc<dyn Keeper>) -> std::io::Result<Door> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let port = listener.local_addr()?.port();
        let key = crate::utils::ids::random_hex(KEY_CHARS / 2);
        let task = tokio::spawn(keep(listener, key.clone(), keeper));
        Ok(Door { port, key, task })
    }

    /// The door's place and key, for the launcher's environment.
    pub fn env(&self) -> [(&'static str, String); 2] {
        [(ADDRESS, format!("{}:{}", Ipv4Addr::LOCALHOST, self.port)), (KEY, self.key.clone())]
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn keep(listener: TcpListener, key: String, keeper: Arc<dyn Keeper>) {
    let stream = loop {
        let Ok((mut stream, _)) = listener.accept().await else { return };
        if says_key(&mut stream, &key).await {
            break stream;
        }
        tracing::warn!(target: "touch", "a program came to the door without the key");
    };
    // The key is good for one program: the door takes nobody after it.
    drop(listener);
    let _ = stream.set_nodelay(true);
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let keeper = keeper.clone();
        // The app reads the screen for its answer: not on a thread of the runtime.
        let answer = tokio::task::spawn_blocking(move || answer_to(&line, keeper.as_ref())).await.ok().flatten();
        let Some(answer) = answer else { continue };
        if write.write_all(format!("{answer}\n").as_bytes()).await.is_err() {
            return;
        }
    }
}

async fn says_key(stream: &mut TcpStream, key: &str) -> bool {
    let mut said = [0u8; KEY_CHARS + 1];
    matches!(tokio::time::timeout(KEY_WITHIN, stream.read_exact(&mut said)).await, Ok(Ok(_)))
        && said[..KEY_CHARS] == *key.as_bytes()
        && said[KEY_CHARS] == b'\n'
}

/// The answer to one line of Dexter's client; None: it tells, it does not ask. A question the door does not know is a
/// no.
fn answer_to(line: &str, keeper: &dyn Keeper) -> Option<Value> {
    let said: Value = serde_json::from_str(line).ok()?;
    if said["tell"] == "pressed" {
        keeper.pressed();
        return None;
    }
    let id = said.get("id")?.clone();
    let answer = match said["ask"].as_str() {
        Some("press") => match serde_json::from_value::<Asked>(said) {
            Ok(press) => keeper.may(&press),
            Err(error) => Err(format!("the door did not read the press: {error}")),
        },
        _ => Err("the door does not know this question".into()),
    };
    Some(match answer {
        Ok(()) => json!({ "id": id, "go": true }),
        Err(why) => json!({ "id": id, "go": false, "why": why }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// A keeper that holds one place and Enter, is slow about another, and remembers what it was asked.
    #[derive(Default)]
    struct Strict {
        asked: Mutex<Vec<Asked>>,
        pressed: Mutex<usize>,
    }

    impl Keeper for Strict {
        fn may(&self, press: &Asked) -> Result<(), String> {
            self.asked.lock().unwrap().push(press.clone());
            match press {
                Asked::Mouse { at: (13, _) } => Err("DuoWave held this press: Send".into()),
                Asked::Mouse { at: (99, _) } => {
                    std::thread::sleep(Duration::from_millis(700));
                    Ok(())
                }
                Asked::Keys { keys } if keys.iter().any(|key| key == "enter") => Err("DuoWave held this press".into()),
                _ => Ok(()),
            }
        }

        fn pressed(&self) {
            *self.pressed.lock().unwrap() += 1;
        }
    }

    async fn come(door: &Door) -> TcpStream {
        let [(_, address), _] = door.env();
        TcpStream::connect(address).await.unwrap()
    }

    #[test]
    fn a_question_is_answered_under_its_number() {
        let strict = Strict::default();
        let ask = |line: &str| answer_to(line, &strict);
        assert_eq!(
            ask(r#"{"id": 1, "ask": "press", "press": "mouse", "at": [5, 7]}"#).unwrap(),
            json!({"id": 1, "go": true})
        );
        let held = ask(r#"{"id": 2, "ask": "press", "press": "mouse", "at": [13, 7]}"#).unwrap();
        assert_eq!(held, json!({"id": 2, "go": false, "why": "DuoWave held this press: Send"}));
        assert_eq!(ask(r#"{"id": 3, "ask": "press", "press": "keys", "keys": ["ctrl", "t"]}"#).unwrap()["go"], true);
        assert_eq!(ask(r#"{"tell": "pressed"}"#), None);
        assert_eq!(*strict.pressed.lock().unwrap(), 1);
        assert_eq!(strict.asked.lock().unwrap().len(), 3);
    }

    #[test]
    fn what_the_door_does_not_know_is_a_no() {
        let strict = Strict::default();
        for line in [
            r#"{"id": 1, "ask": "where", "text": "the Send button"}"#,
            r#"{"id": 1, "ask": "press", "press": "foot"}"#,
            r#"{"id": 1, "ask": "press", "press": "mouse"}"#,
            r#"{"id": 1}"#,
        ] {
            assert_eq!(answer_to(line, &strict).unwrap()["go"], false, "{line}");
        }
        assert_eq!(answer_to("not JSON", &strict), None);
        assert!(strict.asked.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn only_the_program_with_the_key_is_let_in_and_nobody_after_it() {
        let strict = Arc::new(Strict::default());
        let door = Door::open(strict.clone()).await.unwrap();
        let [_, (_, key)] = door.env();
        let mut stranger = come(&door).await;
        stranger.write_all(format!("{}\n", "0".repeat(KEY_CHARS)).as_bytes()).await.unwrap();
        let mut nothing = Vec::new();
        assert_eq!(stranger.read_to_end(&mut nothing).await.unwrap_or(0), 0, "the door says nothing to a stranger");

        let mut ours = come(&door).await;
        ours.write_all(format!("{key}\n").as_bytes()).await.unwrap();
        ours.write_all(b"{\"id\": 1, \"ask\": \"press\", \"press\": \"mouse\", \"at\": [1, 2]}\n").await.unwrap();
        let mut ours = BufReader::new(ours);
        let mut line = String::new();
        ours.read_line(&mut line).await.unwrap();
        assert_eq!(serde_json::from_str::<Value>(&line).unwrap(), json!({"id": 1, "go": true}));
        assert_eq!(*strict.asked.lock().unwrap(), [Asked::Mouse { at: (1, 2) }]);

        let [(_, address), _] = door.env();
        assert!(TcpStream::connect(address).await.is_err(), "the door is closed after the one program");
    }

    /// The parts of Dexter the launcher touches, in short: hands that write down what reached them (on Windows they count
    /// in points, two pixels each) and see two screens, the left one first…
    const ADAPTERS: &str = r#"
from collections import namedtuple

Rect = namedtuple("Rect", "x y w h")

class Layout:
    def to_physical(self, point):
        return point.x * 2, point.y * 2

class Hands:
    def __init__(self, kind):
        self.log = []
        if kind == "windows":
            self.layout = Layout

    def position(self):
        return "here"

    def display_rects(self):
        return Rect(0, 0, 800, 600), Rect(800, 0, 1920, 1080)

    def move(self, to, stopped):
        self.log.append(["move", to.x])

    def click(self, at, button, count, stopped):
        self.log.append(["click", at.x])

    def drag(self, start, end, stopped):
        self.log.append(["drag", start.x, end.x])

    def apply(self, command):
        self.log.append(["apply", command.position.x, command.left_down, command.right_down])

    def press_keys(self, keys, stopped):
        self.log.append(["keys", *keys])

    def type_text(self, text, stopped):
        self.log.append(["type", text])

    def release_all(self):
        self.log.append(["release"])

class Adapter:
    def __init__(self, kind):
        self.kind = kind

    def desktop(self):
        return Hands(self.kind)

def make_adapter(kind, importer, tokens):
    return Adapter(kind)
"#;
    /// …an X server that says the right one is the main one…
    const X_DISPLAY: &str = r#"
from types import SimpleNamespace

MONITORS = [SimpleNamespace(x=800, y=0, primary=1), SimpleNamespace(x=0, y=0, primary=0)]

class Display:
    def screen(self):
        return SimpleNamespace(root=self)

    def xrandr_get_monitors(self):
        return SimpleNamespace(monitors=MONITORS)

    def close(self):
        pass
"#;
    /// …and its program, which presses here and there and prints what became of each press.
    const PROGRAM: &str = r#"
import json
import os
import threading
from dataclasses import dataclass

from dexter_mcp import adapters

@dataclass(frozen=True)
class At:
    x: int
    y: int = 1

@dataclass(frozen=True)
class Mouse:
    position: At
    left_down: bool = False
    right_down: bool = False
    scroll_ticks: int = 0

go = threading.Event()
hands = adapters.make_adapter("x11", None, None).desktop()
said = {"door in the environment": [name for name in os.environ if "DOOR" in name]}

def play(name, press):
    before = len(hands.own.log)
    error = None
    try:
        press()
    except Exception as caught:
        error = f"{type(caught).__name__}: {caught}"
    said[name] = [hands.own.log[before:], error]

play("click", lambda: hands.click(At(5), "left", 1, go))
play("held click", lambda: hands.click(At(13), "left", 1, go))
play("model moves", lambda: hands.apply(Mouse(At(1))))
play("model presses", lambda: hands.apply(Mouse(At(2), left_down=True)))
play("model drags on", lambda: hands.apply(Mouse(At(13), left_down=True)))
play("model lets go", lambda: hands.apply(Mouse(At(13))))
play("model's held press", lambda: hands.apply(Mouse(At(13), right_down=True)))
play("release", lambda: hands.release_all())
play("drag", lambda: hands.drag(At(4), At(13), go))
play("held drag", lambda: hands.drag(At(13), At(4), go))
play("keys", lambda: hands.press_keys(["ctrl", "t"], go))
play("held keys", lambda: hands.press_keys(["enter"], go))
play("typing", lambda: hands.type_text("abc", go))
play("something new", lambda: hands.press_pedal())
play("no answer", lambda: hands.click(At(99), "left", 1, go))
play("after it", lambda: hands.click(At(6), "left", 1, go))
said["screens"] = [rect.x for rect in hands.display_rects()]
from Xlib import display
display.MONITORS.clear()
said["screens, no main one"] = [rect.x for rect in hands.display_rects()]
hands = adapters.make_adapter("windows", None, None).desktop()
said["screens on Windows"] = [rect.x for rect in hands.display_rects()]
play("in points", lambda: hands.click(At(7), "left", 1, go))
said["position"] = hands.position()
print(json.dumps(said))
"#;

    /// The launcher's wrapper against the door itself: each press asks, and what is refused never reaches Dexter's hands.
    #[tokio::test]
    async fn dexters_hands_ask_at_the_door_before_a_press() {
        let dexter = tempfile::tempdir().unwrap();
        for (name, text) in [
            ("dexter_mcp/__init__.py", ""),
            ("dexter_mcp/adapters.py", ADAPTERS),
            ("dexter_mcp/__main__.py", PROGRAM),
            ("Xlib/__init__.py", ""),
            ("Xlib/display.py", X_DISPLAY),
        ] {
            let file = dexter.path().join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        let strict = Arc::new(Strict::default());
        let door = Door::open(strict.clone()).await.unwrap();
        let launched = tokio::process::Command::new("python3")
            // The door is for Windows and Linux: the launcher believes it is there.
            .args(["-c", "import sys; sys.platform = 'linux'; exec(compile(sys.argv[1], '<launcher>', 'exec'))"])
            .arg(include_str!("mcp_launcher.py"))
            .env("PYTHONPATH", dexter.path())
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .envs(door.env())
            .output()
            .await;
        let output = match launched {
            Ok(output) => output,
            Err(error) => return eprintln!("no python3 here, the launcher did not run: {error}"),
        };
        let errors = String::from_utf8_lossy(&output.stderr);
        let said: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{errors}"));

        assert_eq!(said["door in the environment"], json!([]), "the key is not for Dexter's own children");
        let held = "HeldPress: DuoWave held this press: Send";
        assert_eq!(said["click"], json!([[["move", 5], ["click", 5]], null]));
        assert_eq!(said["held click"], json!([[["move", 13]], held]));
        assert_eq!(said["model moves"], json!([[["apply", 1, false, false]], null]));
        assert_eq!(said["model presses"], json!([[["apply", 2, false, false], ["apply", 2, true, false]], null]));
        assert_eq!(
            said["model drags on"],
            json!([[["apply", 13, true, false]], null]),
            "asked once, where it went down"
        );
        assert_eq!(said["model lets go"], json!([[["apply", 13, false, false]], null]));
        assert_eq!(said["model's held press"], json!([[["apply", 13, false, false]], held]));
        assert_eq!(said["release"], json!([[["release"]], null]));
        assert_eq!(said["drag"], json!([[["move", 4], ["drag", 4, 13]], null]));
        assert_eq!(said["held drag"], json!([[["move", 13]], held]));
        assert_eq!(said["keys"], json!([[["keys", "ctrl", "t"]], null]));
        assert_eq!(said["held keys"], json!([[], "HeldPress: DuoWave held this press"]));
        assert_eq!(said["typing"], json!([[], "HeldPress: DuoWave types the text itself: call type_text"]));
        assert!(said["something new"][1].as_str().unwrap().contains("press_pedal"), "{said}");
        assert!(said["no answer"][1].as_str().unwrap().contains("DuoWave did not answer"), "{said}");
        assert_eq!(said["no answer"][0], json!([["move", 99]]));
        assert_eq!(said["after it"], json!([[["move", 6], ["click", 6]], null]), "the late answer is passed over");
        assert_eq!(said["position"], "here");
        assert_eq!(said["screens"], json!([800, 0]), "the main screen first");
        assert_eq!(said["screens, no main one"], json!([0, 800]));
        assert_eq!(said["screens on Windows"], json!([0, 800]), "Dexter's own order there");

        let asked = strict.asked.lock().unwrap();
        assert_eq!(asked.last(), Some(&Asked::Mouse { at: (14, 2) }), "Windows' points are pixels at the door");
        assert_eq!(asked.iter().filter(|asked| matches!(asked, Asked::Keys { .. })).count(), 2);
        assert_eq!(*strict.pressed.lock().unwrap(), 1, "told of the keys that went");
    }

    #[tokio::test]
    async fn a_dropped_door_lets_go() {
        let door = Door::open(Arc::new(Strict::default())).await.unwrap();
        let [(_, address), (_, key)] = door.env();
        let mut ours = come(&door).await;
        ours.write_all(format!("{key}\n").as_bytes()).await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        drop(door);
        let mut rest = Vec::new();
        assert_eq!(ours.read_to_end(&mut rest).await.unwrap_or(0), 0);
        assert!(TcpStream::connect(address).await.is_err());
    }
}
