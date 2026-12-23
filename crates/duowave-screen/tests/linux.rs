//! What a press meets on a Linux desktop. GTK draws a window and says where each thing stands (window.py); read as a
//! press of Dexter's is, the same name must come back there, and never what lies under it. The mouse moves for real, so
//! by hand on a desktop of its own: scripts/dev/touch-linux/run.sh.

#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader, Lines, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

struct Window {
    program: Child,
    asks: ChildStdin,
    says: Lines<BufReader<ChildStdout>>,
}

impl Window {
    fn open(kind: &str) -> Self {
        let mut program = Command::new("python3")
            .args(["-c", include_str!("window.py"), kind])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("python3 with GTK");
        let asks = program.stdin.take().unwrap();
        let says = BufReader::new(program.stdout.take().unwrap()).lines();
        Self { program, asks, says }
    }

    /// What stands where once `thing` is shown: the place and the name.
    fn show(&mut self, thing: &str) -> Vec<(i32, i32, String)> {
        writeln!(self.asks, "{thing}").unwrap();
        let lines = self.says.by_ref().map(Result::unwrap).take_while(|line| !line.is_empty());
        lines
            .map(|line| {
                let [x, y, name] = line.splitn(3, '\t').collect::<Vec<_>>().try_into().expect("three words");
                (x.parse().unwrap(), y.parse().unwrap(), name.to_string())
            })
            .collect()
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = self.program.kill();
        let _ = self.program.wait();
    }
}

/// The roles of these windows that a person presses (touch/guard.rs of the gateway has them all).
fn pressed(role: &str) -> bool {
    ["push button", "button", "menu item", "check box"].contains(&role)
}

/// The mouse comes first and the question right after, as at the gateway's door.
fn read(x: i32, y: i32) -> (String, String) {
    let moved = Command::new("xdotool").args(["mousemove", &x.to_string(), &y.to_string()]).status();
    assert!(moved.expect("xdotool").success());
    let read = duowave_screen::element_at(x, y, pressed).unwrap_or_else(|| panic!("nothing at {x}, {y}"));
    (read.role, read.name)
}

fn a_press_meets_what_is_drawn(kind: &str, things: &[&str]) {
    duowave_screen::watch(true);
    let mut window = Window::open(kind);
    let first = window.show("window");
    let until = Instant::now() + Duration::from_secs(10);
    // The program joins the desktop's accessibility a moment after its window comes.
    while !pressed(&read(first[0].0, first[0].1).0) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(200));
    }
    for (thing, places) in
        std::iter::once(("window", first)).chain(things.iter().map(|thing| (*thing, window.show(thing))))
    {
        assert!(!places.is_empty(), "GTK {kind} shows nothing as {thing}");
        for (x, y, name) in places {
            let began = Instant::now();
            let (role, read) = read(x, y);
            println!("GTK {kind}, {thing}: «{name}» at {x}, {y} is «{read}» ({role}), {:?}", began.elapsed());
            assert_eq!(read, name, "GTK {kind}, {thing}, at {x}, {y}: {role}");
            assert_eq!(pressed(&role), !name.is_empty(), "{role}");
        }
    }
}

#[test]
#[ignore = "moves the mouse of a Linux desktop: scripts/dev/touch-linux/run.sh"]
fn a_press_meets_what_is_drawn_in_gtk() {
    a_press_meets_what_is_drawn("3", &["popover", "menu", "dialog"]);
    a_press_meets_what_is_drawn("4", &["popover", "dialog"]);
    duowave_screen::leave();
}
