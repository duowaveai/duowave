//! The line's windows on X11, past the window manager and of one colour: a see-through one is black where nothing composes
//! the windows. No click stops at them. Dexter sees them in its frames, so here the line has no glow and does not breathe.

use std::sync::mpsc;
use std::time::Duration;

use x11rb::connection::{Connection as _, RequestConnection as _};
use x11rb::errors::ReplyOrIdError;
use x11rb::protocol::shape::{self, ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::{
    ClipOrdering, ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, Screen as Desktop, StackMode, Window,
    WindowClass,
};
use x11rb::rust_connection::RustConnection;

use super::{bands, newest, Band, Outline, WIDTH};
use crate::linux::wayland;

/// How often the line is put over what came over it.
const RAISE: Duration = Duration::from_secs(1);

pub(super) fn run(told: &mpsc::Receiver<Outline>) {
    if wayland() {
        return;
    }
    let Ok((connection, screen)) = x11rb::connect(None) else { return };
    let Some(desktop) = connection.setup().roots.get(screen).cloned() else { return };
    // Without shapes the windows would take the clicks along the edges.
    if !matches!(connection.extension_information(shape::X11_EXTENSION_NAME), Ok(Some(_))) {
        return;
    }
    let mut drawn: Option<Outline> = None;
    let mut windows: Vec<Window> = Vec::new();
    // The windows go with the connection when nobody tells more.
    while let Ok(newer) = newest(told, RAISE) {
        let done = match newer.filter(|wanted| drawn.as_ref() != Some(wanted)) {
            Some(wanted) => around(&connection, &desktop, &wanted).and_then(|made| {
                // The old ones go after the new ones are there: the line changes its colour and does not blink.
                for old in std::mem::replace(&mut windows, made) {
                    connection.destroy_window(old)?.ignore_error();
                }
                drawn = Some(wanted);
                Ok(())
            }),
            None => raise(&connection, &windows),
        };
        while let Ok(Some(_)) = connection.poll_for_event() {}
        if let Err(error) = done.and_then(|()| Ok(connection.flush()?)) {
            tracing::warn!(target: "screen", "no line around the screens: {error}");
            return;
        }
    }
}

fn around(connection: &RustConnection, desktop: &Desktop, line: &Outline) -> Result<Vec<Window>, ReplyOrIdError> {
    // 0..=255 as 0..=65535.
    let [red, green, blue] = line.colour.map(|part| u16::from(part) * 257);
    let colour = connection.alloc_color(desktop.default_colormap, red, green, blue)?.reply()?.pixel;
    let look = CreateWindowAux::new().background_pixel(colour).override_redirect(1);
    let mut windows = Vec::new();
    for band in line.screens.iter().flat_map(|screen| bands(screen, WIDTH)) {
        let Some((left, top, width, height)) = in_x11(&band) else { continue };
        let window = connection.generate_id()?;
        let (depth, visual) = (x11rb::COPY_DEPTH_FROM_PARENT, x11rb::COPY_FROM_PARENT);
        let kind = WindowClass::INPUT_OUTPUT;
        connection.create_window(depth, window, desktop.root, left, top, width, height, 0, kind, visual, &look)?;
        connection.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, window, 0, 0, &[])?;
        connection.map_window(window)?;
        windows.push(window);
    }
    Ok(windows)
}

fn raise(connection: &RustConnection, windows: &[Window]) -> Result<(), ReplyOrIdError> {
    let over = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
    for window in windows {
        connection.configure_window(*window, &over)?.ignore_error();
    }
    Ok(())
}

/// A band in X11's own numbers, which are short.
fn in_x11(band: &Band) -> Option<(i16, i16, u16, u16)> {
    let place = (i16::try_from(band.left).ok()?, i16::try_from(band.top).ok()?);
    Some((place.0, place.1, u16::try_from(band.width).ok()?, u16::try_from(band.height).ok()?))
}
