//! What the crate sees and does, by hand on Windows and Linux: `cargo run -p duowave-screen --example look -- watch at 400 300
//! focus front find Firefox`. The words are done in order, and each says how long it took.

use std::process::Command;
use std::time::{Duration, Instant};

use duowave_screen::{Outline, Screen};

const HOW: &str = "watch | unwatch | wait SECONDS | at X Y | focus | front | find NAME | open NAME | keys CTRL+T | \
                   scroll NOTCHES | reach X Y | see-through | line RRGGBB LEFT TOP WIDTH HEIGHT SCALE | no-line";

/// The roles a person presses, as touch/guard.rs has them.
fn pressed(role: &str) -> bool {
    const PRESSED: [&str; 11] = [
        "Button",
        "MenuItem",
        "Hyperlink",
        "SplitButton",
        "CheckBox",
        "push button",
        "menu item",
        "push button menu",
        "link",
        "check box",
        "toggle button",
    ];
    PRESSED.contains(&role)
}

fn main() {
    let mut words = std::env::args().skip(1);
    while let Some(word) = words.next() {
        let mut next = || words.next().unwrap_or_else(|| panic!("{word} wants more: {HOW}"));
        let mut number = || -> i32 { next().parse().unwrap_or_else(|_| panic!("{word} wants numbers: {HOW}")) };
        let began = Instant::now();
        let said = match word.as_str() {
            "watch" => {
                duowave_screen::watch(true);
                String::new()
            }
            "unwatch" => {
                duowave_screen::watch(false);
                String::new()
            }
            "wait" => {
                std::thread::sleep(Duration::from_secs(number().unsigned_abs().into()));
                String::new()
            }
            "at" => {
                let (x, y) = (number(), number());
                format!("{x} {y}: {:?}", duowave_screen::element_at(x, y, pressed))
            }
            "focus" => format!("{:?}", duowave_screen::focused(pressed)),
            "front" => format!("{:?}", duowave_screen::front()),
            "find" => format!("{:?}", duowave_screen::find(&next())),
            "open" => {
                let name = next();
                duowave_screen::find(&name).map_or_else(
                    || format!("no program {name}"),
                    |program| format!("{program:?}: {:?}", duowave_screen::open(&program, Command::new)),
                )
            }
            "keys" => format!("{:?}", duowave_screen::press_keys(&next())),
            "scroll" => format!("{:?}", duowave_screen::scroll(number())),
            "reach" => {
                let (x, y) = (number(), number());
                format!("{x} {y}: {}", !duowave_screen::out_of_reach(Some((x, y))))
            }
            "see-through" => format!("{}", duowave_screen::see_through()),
            "line" => {
                let colour = u32::from_str_radix(&next(), 16).unwrap_or_else(|_| panic!("a colour as 5C78FF: {HOW}"));
                let [_, red, green, blue] = colour.to_be_bytes();
                let mut number = || -> i32 { next().parse().unwrap_or_else(|_| panic!("{word} wants numbers: {HOW}")) };
                let (left, top, width, height) = (number(), number(), number(), number());
                let screen = Screen { left, top, width, height, scale: number().into() };
                duowave_screen::outline(Some(Outline { colour: [red, green, blue], screens: vec![screen] }));
                String::new()
            }
            "no-line" => {
                duowave_screen::outline(None);
                String::new()
            }
            _ => panic!("{word}? {HOW}"),
        };
        println!("{word} ({} ms) {said}", began.elapsed().as_millis());
    }
    duowave_screen::leave();
}
