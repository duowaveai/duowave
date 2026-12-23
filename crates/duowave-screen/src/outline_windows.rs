//! The line's windows on Windows: layered ones, every pixel with an opacity of its own. No click stops at them, and from
//! Windows 10 2004 no capture of the screen shows them.

use std::ptr;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW, RegisterClassW, SetWindowPos,
    ShowWindow, UpdateLayeredWindow, HWND_TOPMOST, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SW_SHOWNOACTIVATE, ULW_ALPHA, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

use super::{bands, breath, newest, picture, Band, Outline, Screen, GLOW, WIDTH};
use crate::own_windows::hide_from_capture;
use crate::windows::can_hide_from_capture;

const CLASS: PCWSTR = w!("DuoWaveOutline");
/// How often the line is drawn as it breathes.
const FRAME: Duration = Duration::from_millis(50);
/// How often it is put over what came over it: the taskbar, after a click on it.
const RAISE: Duration = Duration::from_secs(1);

pub(super) fn run(told: &mpsc::Receiver<Outline>) {
    let mut drawn: Option<Outline> = None;
    let mut edges: Vec<Edge> = Vec::new();
    let (began, mut raised) = (Instant::now(), Instant::now());
    while let Ok(newer) = newest(told, FRAME) {
        if let Some(wanted) = newer.filter(|wanted| drawn.as_ref() != Some(wanted)) {
            // The old ones go after the new ones are there: the line changes its colour and does not blink.
            edges = around(&wanted);
            drawn = Some(wanted);
        }
        answer();
        let strength = (255.0 * breath(began.elapsed())).round() as u8;
        let raise = raised.elapsed() >= RAISE;
        if raise {
            raised = Instant::now();
        }
        for edge in &edges {
            edge.draw(strength, raise);
        }
    }
}

fn around(line: &Outline) -> Vec<Edge> {
    let mut edges = Vec::new();
    for screen in &line.screens {
        for band in bands(screen, WIDTH + GLOW) {
            match Edge::new(screen, band, line.colour) {
                Ok(edge) => edges.push(edge),
                Err(error) => {
                    tracing::warn!(target: "screen", "no line around the screen: {error}");
                    return edges;
                }
            }
        }
    }
    edges
}

/// The messages of this thread's windows: Windows calls a program that leaves them lying hung.
fn answer() {
    let mut message = MSG::default();
    // SAFETY: messages of this thread's own windows; `message` is a local.
    unsafe {
        while PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&raw const message);
        }
    }
}

extern "system" fn plain(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: the system's own answer to the message given.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// One of the line's windows with its picture. It is made, drawn and taken away on the line's thread.
struct Edge {
    window: HWND,
    memory: HDC,
    bitmap: HBITMAP,
    band: Band,
}

impl Edge {
    fn new(screen: &Screen, band: Band, colour: [u8; 3]) -> Result<Edge> {
        let Band { left, top, width, height } = band;
        let over = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        // SAFETY: the class's strings and its procedure are constants of this program; a class registered already is not
        // registered again.
        let window = unsafe {
            let program = GetModuleHandleW(None)?.into();
            let class =
                WNDCLASSW { lpfnWndProc: Some(plain), hInstance: program, lpszClassName: CLASS, ..Default::default() };
            RegisterClassW(&raw const class);
            CreateWindowExW(
                over,
                CLASS,
                PCWSTR::null(),
                WS_POPUP,
                left,
                top,
                width,
                height,
                None,
                None,
                Some(program),
                None,
            )?
        };
        // SAFETY: a plain call.
        let memory = unsafe { CreateCompatibleDC(None) };
        // From here on what is made is let go when the edge is.
        let mut edge = Edge { window, memory, bitmap: HBITMAP::default(), band };
        edge.paint(&picture(screen, &band, colour))?;
        if can_hide_from_capture() {
            // Refused, the line is in the frames, which does no harm.
            hide_from_capture(window.0 as isize, true);
        }
        edge.draw(u8::MAX, false);
        // SAFETY: a window of this thread, shown without the keys going to it.
        let _ = unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
        Ok(edge)
    }

    /// Puts the picture where the window is drawn from.
    fn paint(&mut self, pixels: &[u8]) -> Result<()> {
        let header = BITMAPINFOHEADER {
            biSize: u32::try_from(size_of::<BITMAPINFOHEADER>()).unwrap_or(0),
            biWidth: self.band.width,
            // Less than zero: the rows go from the top.
            biHeight: -self.band.height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let wanted = BITMAPINFO { bmiHeader: header, ..Default::default() };
        let mut place = ptr::null_mut();
        // SAFETY: the bitmap has four bytes for each pixel of the band, as many as `picture` gives for it, and is written
        // before anything reads it.
        unsafe {
            let bitmap =
                CreateDIBSection(Some(self.memory), &raw const wanted, DIB_RGB_COLORS, &raw mut place, None, 0)?;
            self.bitmap = bitmap;
            ptr::copy_nonoverlapping(pixels.as_ptr(), place.cast(), pixels.len());
            SelectObject(self.memory, bitmap.into());
        }
        Ok(())
    }

    /// Shows the picture with this much of it there, over what came over it when `raise`.
    fn draw(&self, strength: u8, raise: bool) {
        let at = POINT { x: self.band.left, y: self.band.top };
        let size = SIZE { cx: self.band.width, cy: self.band.height };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: strength,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // SAFETY: this thread's window and its own picture; everything pointed to is a local.
        unsafe {
            let _ = UpdateLayeredWindow(
                self.window,
                None,
                Some(&raw const at),
                Some(&raw const size),
                Some(self.memory),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&raw const blend),
                ULW_ALPHA,
            );
            if raise {
                let _ =
                    SetWindowPos(self.window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }
}

impl Drop for Edge {
    fn drop(&mut self) {
        // SAFETY: made by this edge on this thread, and used by nothing else.
        unsafe {
            let _ = DestroyWindow(self.window);
            let _ = DeleteDC(self.memory);
            if !self.bitmap.is_invalid() {
                let _ = DeleteObject(self.bitmap.into());
            }
        }
    }
}
