//! The line around every screen while a work holds them. A Mac draws its own (desktop/src-tauri/src/border.rs).
//!
//! Four narrow windows along the edges of each screen, not one over all of it: Windows takes a program that covers the
//! whole screen for a game or a film and keeps its notices back, and X11 has see-through windows only where something
//! composes them. Every click goes through the line to what is under it.

// Only Windows' line has a glow, X11's is seen in Dexter's frames.
#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

use std::sync::{mpsc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

#[cfg(target_os = "windows")]
#[path = "outline_windows.rs"]
mod drawn;
#[cfg(target_os = "linux")]
#[path = "outline_x11.rs"]
mod drawn;
#[cfg(not(any(target_os = "windows", target_os = "linux")))]
mod drawn {
    pub(super) fn run(_told: &std::sync::mpsc::Receiver<super::Outline>) {}
}

/// The line, in points.
pub(crate) const WIDTH: f64 = 3.0;
const STRENGTH: f64 = 0.95;
/// Its glow into the screen: how far, in points, and how strong beside the line.
pub(crate) const GLOW: f64 = 22.0;
const GLOW_STRENGTH: f64 = 0.24;
/// One breath down, and how far the line fades in it.
const BREATH: Duration = Duration::from_millis(1400);
const FADED: f64 = 0.35;

/// A screen of the desktop, in its pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    /// Pixels in a point.
    pub scale: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    /// Red, green, blue.
    pub colour: [u8; 3],
    pub screens: Vec<Screen>,
}

/// The windows' thread: it draws what it is told, and ends when nobody can tell it more.
static LINE: Mutex<Option<mpsc::Sender<Outline>>> = Mutex::new(None);

pub(crate) fn show(wanted: Option<Outline>) {
    let mut line = LINE.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(wanted) = wanted else {
        *line = None;
        return;
    };
    let wanted = match line.as_ref() {
        Some(thread) => match thread.send(wanted) {
            Ok(()) => return,
            Err(mpsc::SendError(wanted)) => wanted,
        },
        None => wanted,
    };
    let (sender, told) = mpsc::channel();
    let started = thread::Builder::new().name("screen-outline".into()).spawn(move || drawn::run(&told));
    match started {
        Ok(_) => *line = sender.send(wanted).ok().map(|()| sender),
        Err(error) => tracing::warn!(target: "screen", "no thread for the line around the screens: {error}"),
    }
}

/// The newest of what was told, waiting for the first no longer than `wait`. Err: nobody tells any more.
pub(crate) fn newest(told: &mpsc::Receiver<Outline>, wait: Duration) -> Result<Option<Outline>, ()> {
    let mut newest = match told.recv_timeout(wait) {
        Ok(first) => Some(first),
        Err(mpsc::RecvTimeoutError::Timeout) => return Ok(None),
        Err(mpsc::RecvTimeoutError::Disconnected) => return Err(()),
    };
    loop {
        match told.try_recv() {
            Ok(newer) => newest = Some(newer),
            Err(mpsc::TryRecvError::Empty) => return Ok(newest),
            Err(mpsc::TryRecvError::Disconnected) => return Err(()),
        }
    }
}

/// A window of the line, in pixels of the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Band {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// The windows along a screen's edges, `points` deep: the upper and the lower from side to side, the others between them.
pub(crate) fn bands(screen: &Screen, points: f64) -> Vec<Band> {
    let depth = ((points * screen.scale).round() as i32).max(1);
    if screen.width <= 2 * depth || screen.height <= 2 * depth {
        return Vec::new();
    }
    let Screen { left, top, width, height, .. } = *screen;
    let between = height - 2 * depth;
    vec![
        Band { left, top, width, height: depth },
        Band { left, top: top + height - depth, width, height: depth },
        Band { left, top: top + depth, width: depth, height: between },
        Band { left: left + width - depth, top: top + depth, width: depth, height: between },
    ]
}

/// A band's picture: rows from the top, a pixel as blue, green, red and opacity, the colours already multiplied by it.
pub(crate) fn picture(screen: &Screen, band: &Band, colour: [u8; 3]) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(4 * band.width.max(0) as usize * band.height.max(0) as usize);
    let [red, green, blue] = colour.map(f64::from);
    for row in 0..band.height {
        let y = band.top - screen.top + row;
        let down = y.min(screen.height - 1 - y);
        for column in 0..band.width {
            let x = band.left - screen.left + column;
            let from_edge = down.min(x).min(screen.width - 1 - x);
            let opacity = opacity((f64::from(from_edge) + 0.5) / screen.scale);
            let part = |colour: f64| (colour * opacity).round() as u8;
            pixels.extend([part(blue), part(green), part(red), part(255.0)]);
        }
    }
    pixels
}

/// The line itself, then the glow that fades into the screen; by the points from the screen's edge.
fn opacity(from_edge: f64) -> f64 {
    if from_edge < WIDTH {
        return STRENGTH;
    }
    let left = 1.0 - (from_edge - WIDTH) / GLOW;
    if left <= 0.0 {
        0.0
    } else {
        GLOW_STRENGTH * left * left
    }
}

/// How much of the line is there at this time of its breath: down and back, for ever.
pub(crate) fn breath(since: Duration) -> f64 {
    let turn = (since.as_secs_f64() / BREATH.as_secs_f64()) % 2.0;
    let down = if turn <= 1.0 { turn } else { 2.0 - turn };
    // Slower at both ends.
    let eased = down * down * (3.0 - 2.0 * down);
    1.0 - (1.0 - FADED) * eased
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Screen = Screen { left: 1920, top: -200, width: 1000, height: 600, scale: 2.0 };

    #[test]
    fn the_windows_lie_along_the_edges_and_do_not_overlap() {
        let bands = bands(&SCREEN, WIDTH);
        assert_eq!(
            bands,
            [
                Band { left: 1920, top: -200, width: 1000, height: 6 },
                Band { left: 1920, top: 394, width: 1000, height: 6 },
                Band { left: 1920, top: -194, width: 6, height: 588 },
                Band { left: 2914, top: -194, width: 6, height: 588 },
            ]
        );
        assert!(super::bands(&Screen { width: 10, ..SCREEN }, WIDTH).is_empty(), "no room for a line");
    }

    #[test]
    fn a_picture_is_the_line_at_the_edge_and_a_glow_into_the_screen() {
        let upper = bands(&SCREEN, WIDTH + GLOW)[0];
        let pixels = picture(&SCREEN, &upper, [92, 120, 255]);
        assert_eq!(pixels.len(), 4 * 1000 * 50);
        let at = |x: usize, y: usize| <[u8; 4]>::try_from(&pixels[4 * (y * 1000 + x)..][..4]).unwrap();
        assert_eq!(at(500, 0), [242, 114, 87, 242], "the line, its colours multiplied by its opacity");
        assert_eq!(at(500, 5), at(500, 0), "three points are six pixels here");
        assert_eq!(at(0, 49), at(500, 0), "the corner's side is the side's line");
        assert!((40..70).contains(&at(500, 6)[3]), "the glow begins faint: {:?}", at(500, 6));
        assert!(at(500, 20)[3] < at(500, 6)[3]);
        assert_eq!(at(500, 49)[3], 0, "and is gone where the window ends");
        for pixel in pixels.chunks(4) {
            assert!(pixel[..3].iter().all(|colour| *colour <= pixel[3]), "no colour above its opacity: {pixel:?}");
        }
    }

    #[test]
    fn a_side_window_goes_on_where_the_upper_one_ends() {
        let [upper, _, side, _] = bands(&SCREEN, WIDTH + GLOW)[..] else { panic!("four windows") };
        let (upper, side) = (picture(&SCREEN, &upper, [255; 3]), picture(&SCREEN, &side, [255; 3]));
        let last = &upper[4 * 49 * 1000..][..4 * 20];
        assert_eq!(last, &side[..4 * 20], "the same columns, a row below");
    }

    #[test]
    fn the_line_breathes_and_never_goes_out() {
        assert!((breath(Duration::ZERO) - 1.0).abs() < 1e-9);
        assert!((breath(BREATH) - FADED).abs() < 1e-9);
        assert!((breath(2 * BREATH) - 1.0).abs() < 1e-9);
        for step in 0..100 {
            assert!((FADED..=1.0).contains(&breath(Duration::from_millis(step * 37))));
        }
    }

    #[test]
    fn only_the_newest_is_drawn_and_a_closed_channel_ends_it() {
        let (tell, told) = mpsc::channel();
        assert_eq!(newest(&told, Duration::ZERO), Ok(None));
        for red in [1, 2, 3] {
            tell.send(Outline { colour: [red, 0, 0], screens: vec![SCREEN] }).unwrap();
        }
        assert_eq!(newest(&told, Duration::ZERO).unwrap().unwrap().colour, [3, 0, 0]);
        drop(tell);
        assert_eq!(newest(&told, Duration::from_secs(5)), Err(()));
    }
}
