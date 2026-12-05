//! What the computer plays, recorded as a track: the other side of a call, and the echo canceller's reference.
//!
//! - Windows: WASAPI loopback, an input stream that cpal opens on the default output. It follows the default output
//!   when that changes. While nothing plays, Windows hands no sound at all: the track stands still, and the alignment
//!   ([`crate::alignment`]) fills it with silence.
//! - macOS 14.6 and later: a Core Audio process tap of our own on what every program but this one plays, read
//!   through a private aggregate device (`system_sound/tap.rs`). It is meant to hear the other side whatever the sound
//!   goes to, the speakers, AirPods or a USB headset, and it never opens a microphone. The aggregate device is built
//!   around the default output of the moment it opens: a later change of output is not followed, a new
//!   [`SystemSound`] follows it. The tap starts with the first sound played: until then the track stands still, as on
//!   Windows. The app's Info.plist needs `NSAudioCaptureUsageDescription`, and the person allows «System Audio
//!   Recording» once.
//! - Linux: not yet ([`CaptureError::Unsupported`]).

use std::time::Instant;

use crate::failure::CaptureError;
use crate::intake::{self, Failure};
use crate::tracks::Frame;

#[cfg(target_os = "macos")]
mod tap;

/// The start of the UID of the aggregate device that reads a Mac's tap (`system_sound/tap.rs`): this process sees it
/// among its inputs while the recording runs, and the microphones leave it out ([`crate::devices`]).
pub(crate) const AGGREGATE_UID: &str = "app.duowave.capture.system-sound";

/// What keeps the recording going: dropping it stops it.
#[cfg(target_os = "macos")]
type Running = tap::Tap;
#[cfg(not(target_os = "macos"))]
type Running = cpal::Stream;

/// What the computer plays, as it is recorded. Dropping it closes the stream.
pub struct SystemSound {
    started: Instant,
    failure: Failure,
    _running: Running,
}

impl SystemSound {
    /// Whether this system can record what it plays at all: Windows, and macOS from 14.6. Whether it records is known
    /// when it is opened.
    pub fn supported() -> bool {
        this_system_can().is_ok()
    }

    /// [`SystemSound::supported`] with the reason: Err says why this system cannot record what it plays.
    pub fn check() -> Result<(), String> {
        this_system_can()
    }

    /// Starts recording what the computer plays (on Windows, the default output), and hands it to `sink` as 16 kHz
    /// mono [`Frame`]s, timed from this moment. `sink` runs on the system's audio thread, as
    /// [`crate::microphone::Microphone::open`]'s does: it must return at once.
    pub fn open<S>(sink: S) -> Result<SystemSound, CaptureError>
    where
        S: FnMut(Frame) + Send + 'static,
    {
        SystemSound::open_at(Instant::now(), sink)
    }

    /// [`SystemSound::open`] with frames timed from `origin`, a recording's zero.
    pub(crate) fn open_at<S>(origin: Instant, sink: S) -> Result<SystemSound, CaptureError>
    where
        S: FnMut(Frame) + Send + 'static,
    {
        this_system_can().map_err(CaptureError::Unsupported)?;
        let (running, failure) = start(origin, sink)?;
        Ok(SystemSound { started: origin, failure, _running: running })
    }

    /// Zero on the frames' clock.
    pub fn started(&self) -> Instant {
        self.started
    }

    /// Why the stream stopped, if it did: on Windows, the output went away or the system's sound failed; on a Mac,
    /// the tap handed what it is not made for, or the sink panicked. A Mac's output that goes away is not told yet:
    /// the track stands still.
    pub fn failed(&self) -> Option<CaptureError> {
        intake::failed(&self.failure)
    }
}

/// A Mac's own tap.
#[cfg(target_os = "macos")]
fn start<S>(origin: Instant, sink: S) -> Result<(Running, Failure), CaptureError>
where
    S: FnMut(Frame) + Send + 'static,
{
    tap::Tap::open(origin, Box::new(sink))
}

/// cpal's loopback: an input stream on the default output.
#[cfg(not(target_os = "macos"))]
fn start<S>(origin: Instant, sink: S) -> Result<(Running, Failure), CaptureError>
where
    S: FnMut(Frame) + Send + 'static,
{
    use cpal::traits::{DeviceTrait, HostTrait};

    let device = cpal::default_host().default_output_device().ok_or(CaptureError::NoDevice)?;
    let config = device.default_output_config().map_err(crate::failure::from_cpal)?;
    tracing::info!(
        target: "capture",
        "system sound: {} Hz, {} channels, {}",
        config.sample_rate(),
        config.channels(),
        config.sample_format()
    );
    intake::open(&device, &config, origin, sink, "system sound")
}

#[cfg(windows)]
fn this_system_can() -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "macos")]
fn this_system_can() -> Result<(), String> {
    match macos_version() {
        Some(version) if taps_work(version) => Ok(()),
        Some((major, minor, patch)) => {
            Err(format!("macOS {major}.{minor}.{patch} cannot record what it plays; macOS 14.6 and later can"))
        }
        None => Err("the version of macOS is unknown".into()),
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn this_system_can() -> Result<(), String> {
    Err("what the computer plays is not recorded on this system yet".into())
}

/// The Mac's version, as `sysctl kern.osproductversion` tells it.
#[cfg(target_os = "macos")]
fn macos_version() -> Option<(u32, u32, u32)> {
    let mut text = [0u8; 32];
    let mut size = text.len();
    // SAFETY: the name is a C string; the buffer and its size are this function's own.
    let status = unsafe {
        libc::sysctlbyname(
            c"kern.osproductversion".as_ptr(),
            text.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if status != 0 {
        return None;
    }
    let text = std::ffi::CStr::from_bytes_until_nul(&text[..size.min(text.len())]).ok()?;
    parse_version(text.to_str().ok()?)
}

/// "14.6.1" as (14, 6, 1); a missing part is zero.
#[cfg(any(target_os = "macos", test))]
fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let mut parts = text.trim().split('.');
    let mut next = || parts.next().map_or(Some(0), |part| part.parse().ok());
    let version = (next()?, next()?, next()?);
    (version.0 > 0).then_some(version)
}

/// Process taps came in macOS 14.2; this crate asks for 14.6, as cpal 0.18's loopback does.
#[cfg(any(target_os = "macos", test))]
fn taps_work(version: (u32, u32, u32)) -> bool {
    version >= (14, 6, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mac_s_version_decides() {
        assert_eq!(parse_version("14.6.1"), Some((14, 6, 1)));
        assert_eq!(parse_version("15.0\n"), Some((15, 0, 0)));
        assert_eq!(parse_version("26"), Some((26, 0, 0)));
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("fourteen"), None);
        assert!(!taps_work(parse_version("13.5").unwrap()));
        assert!(!taps_work(parse_version("14.5.9").unwrap()));
        assert!(taps_work(parse_version("14.6").unwrap()));
        assert!(taps_work(parse_version("26.1").unwrap()));
    }
}
