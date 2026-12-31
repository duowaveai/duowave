//! A file's sound by a Mac's own means (Audio Toolbox, `ExtAudioFile`): what the system plays it also reads, with
//! nothing to install.

use std::ffi::c_void;
use std::path::Path;

use objc2::rc::Retained;
use objc2_foundation::{NSString, NSURL};

use super::sound::{as_heard, NoSound};

/// `AudioStreamBasicDescription`.
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Format {
    rate: f64,
    id: u32,
    flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    channels: u32,
    bits: u32,
    reserved: u32,
}

/// `AudioBuffer`.
#[repr(C)]
struct Buffer {
    channels: u32,
    bytes: u32,
    data: *mut c_void,
}

/// `AudioBufferList` with its one buffer: a type of its own, for C leaves a gap before it.
#[repr(C)]
struct Buffers {
    count: u32,
    first: Buffer,
}

#[link(name = "AudioToolbox", kind = "framework")]
extern "C" {
    fn ExtAudioFileOpenURL(url: *const c_void, file: *mut *mut c_void) -> i32;
    fn ExtAudioFileGetProperty(file: *mut c_void, id: u32, size: *mut u32, value: *mut c_void) -> i32;
    fn ExtAudioFileSetProperty(file: *mut c_void, id: u32, size: u32, value: *const c_void) -> i32;
    fn ExtAudioFileSeek(file: *mut c_void, frame: i64) -> i32;
    fn ExtAudioFileRead(file: *mut c_void, frames: *mut u32, into: *mut Buffers) -> i32;
    fn ExtAudioFileDispose(file: *mut c_void) -> i32;
}

const FILE_FORMAT: u32 = u32::from_be_bytes(*b"ffmt");
const CLIENT_FORMAT: u32 = u32::from_be_bytes(*b"cfmt");
const LINEAR: u32 = u32::from_be_bytes(*b"lpcm");
/// `kAudioFormatFlagIsSignedInteger | kAudioFormatFlagIsPacked`.
const SIGNED_PACKED: u32 = 4 | 8;
/// `kAudioFileUnsupportedFileTypeError`: no kind the system knows.
const NOT_KNOWN: i32 = i32::from_be_bytes(*b"typ?");
/// `kAudioFileInvalidFileError`: a film whose tracks hold no sound says this too.
const NO_TRACK: i32 = i32::from_be_bytes(*b"dta?");

pub struct Reader {
    file: *mut c_void,
    channels: usize,
    rate: u32,
}

impl Drop for Reader {
    fn drop(&mut self) {
        // SAFETY: opened by `open`, and let go once.
        unsafe { ExtAudioFileDispose(self.file) };
    }
}

pub fn open(path: &Path, from: f64) -> Result<Reader, NoSound> {
    let url: Retained<NSURL> = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let mut file = std::ptr::null_mut();
    // SAFETY: an NSURL is a CFURL to Core Foundation; `file` is written only when it is opened.
    let status = unsafe { ExtAudioFileOpenURL(Retained::as_ptr(&url).cast(), &mut file) };
    match status {
        0 => {}
        NOT_KNOWN => return Err(NoSound::NoMeans),
        NO_TRACK if is_film(path) => return Err(NoSound::Silent),
        status => return Err(NoSound::Broken(said(status))),
    }
    let mut reader = Reader { file, channels: 1, rate: 0 };
    let mut format = Format::default();
    let mut size = size_of::<Format>() as u32;
    // SAFETY: the property is a `Format`, and `size` says how long it is.
    let status = unsafe { ExtAudioFileGetProperty(file, FILE_FORMAT, &mut size, (&raw mut format).cast()) };
    if status != 0 || !(4_000.0..=384_000.0).contains(&format.rate) || !(1..=16).contains(&format.channels) {
        return Err(NoSound::Broken(said(status)));
    }
    // Its own rate and channels: the system drops channels where it is asked for one, and does not mix them.
    let frame = format.channels * 2;
    let asked = Format {
        rate: format.rate,
        id: LINEAR,
        flags: SIGNED_PACKED,
        bytes_per_packet: frame,
        frames_per_packet: 1,
        bytes_per_frame: frame,
        channels: format.channels,
        bits: 16,
        reserved: 0,
    };
    // SAFETY: as above, the property is set from a whole `Format`.
    let status =
        unsafe { ExtAudioFileSetProperty(file, CLIENT_FORMAT, size_of::<Format>() as u32, (&raw const asked).cast()) };
    if status != 0 {
        return Err(NoSound::Broken(said(status)));
    }
    if from > 0.0 {
        // SAFETY: the file is open; a frame past its end reads as its end.
        let status = unsafe { ExtAudioFileSeek(file, (from * format.rate).round() as i64) };
        if status != 0 {
            return Err(NoSound::Broken(said(status)));
        }
    }
    (reader.channels, reader.rate) = (format.channels as usize, format.rate.round() as u32);
    Ok(reader)
}

impl Reader {
    pub fn next_second(&mut self) -> Result<Option<Vec<i16>>, NoSound> {
        let mut samples = vec![0i16; self.rate as usize * self.channels];
        let mut read = 0usize;
        while read < self.rate as usize {
            let left = &mut samples[read * self.channels..];
            let mut frames = self.rate - read as u32;
            let mut into = Buffers {
                count: 1,
                first: Buffer {
                    channels: self.channels as u32,
                    bytes: (left.len() * 2) as u32,
                    data: left.as_mut_ptr().cast(),
                },
            };
            // SAFETY: the buffer holds `frames` frames of the format set, and `bytes` says its length.
            let status = unsafe { ExtAudioFileRead(self.file, &mut frames, &mut into) };
            if status != 0 && read == 0 {
                return Err(NoSound::Broken(said(status)));
            }
            if status != 0 || frames == 0 {
                break;
            }
            read += frames as usize;
        }
        let heard = as_heard(&samples[..read * self.channels], self.channels, self.rate);
        Ok((!heard.is_empty()).then_some(heard))
    }
}

fn is_film(path: &Path) -> bool {
    use std::io::Read;
    let mut head = Vec::new();
    let read = std::fs::File::open(path).and_then(|file| file.take(4096).read_to_end(&mut head));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    read.is_ok() && super::kind::sniff(&head, &name).is_some_and(|sniffed| sniffed.mime.starts_with("video/"))
}

/// A status as the system writes it: four letters, else its number.
fn said(status: i32) -> String {
    let letters = status.to_be_bytes();
    match letters.iter().all(|letter| letter.is_ascii_graphic() || *letter == b' ') {
        true => format!("the system does not read it ({})", String::from_utf8_lossy(&letters)),
        false => format!("the system does not read it ({status})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A film the system made of a sound: read by it as a WAV of it is.
    #[test]
    fn a_sound_of_the_systems_own_kind_is_read_from_the_second_asked() {
        let dir = tempfile::tempdir().unwrap();
        let (wav, m4a) = (dir.path().join("a.wav"), dir.path().join("a.m4a"));
        // Three seconds, the last of them loud.
        let pcm: Vec<i16> = (0..48_000)
            .map(|n| {
                let loud = if n < 32_000 { 200.0 } else { 12_000.0 };
                ((f64::from(n) * 440.0 * std::f64::consts::TAU / 16_000.0).sin() * loud) as i16
            })
            .collect();
        std::fs::write(&wav, crate::speech::audio::pcm::encode_wav(&pcm, 16_000)).unwrap();
        let mut make = std::process::Command::new("/usr/bin/afconvert");
        assert!(make.args(["-f", "m4af", "-d", "aac"]).args([&wav, &m4a]).status().unwrap().success());
        let loudest = |from: f64| {
            let (mut reader, mut seconds) = (open(&m4a, from).unwrap(), Vec::new());
            while let Some(second) = reader.next_second().unwrap() {
                seconds.push(second.iter().map(|sample| sample.unsigned_abs()).max().unwrap_or(0));
            }
            seconds
        };
        let whole = loudest(0.0);
        assert!(whole[0] < 2_000 && whole[2] > 9_000, "{whole:?}");
        assert!(loudest(2.1)[0] > 9_000);
        std::fs::write(&m4a, "no sound").unwrap();
        assert!(open(&m4a, 0.0).is_err());
    }
}
