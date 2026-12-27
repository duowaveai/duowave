//! The sound of a film or a recording as a recogniser takes it: 16 kHz, one channel, 16 bits (docs/plans/chat-attach.md,
//! section 10).
//!
//! - **By the second.** It is read as it is asked for, so two hours of a film take no more memory than a minute.
//! - **Who reads it.** A WAV of 16 bits is read here, whatever computer this is. Anything else by the computer's
//!   `ffmpeg`, or on a Mac without one by the system itself (`sound_mac.rs`: MP4, MOV, M4A, MP3, AAC, FLAC, Ogg).
//!   Where there is neither, `NoSound::NoMeans`.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::process::{Child, ChildStdout, Stdio};
use std::sync::mpsc;

use super::probe;
use crate::speech::audio::pcm::resample;

/// The rate it is given at.
pub const RATE: u32 = 16_000;
/// What a program said of its failure, at most.
const SAID_MOST: u64 = 4096;

/// Why there is no sound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoSound {
    /// This computer has nothing that reads a file of this kind.
    NoMeans,
    /// The file has no sound in it: a film without a track.
    Silent,
    Broken(String),
}

/// A file's sound, read second by second. For a thread that may wait.
pub struct Sound(Reader);

enum Reader {
    Wav(Wav),
    Ffmpeg(Ffmpeg),
    #[cfg(target_os = "macos")]
    System(super::sound_mac::Reader),
}

/// The sound of a file from this second on.
pub fn open(file: &Path, from: f64) -> Result<Sound, NoSound> {
    if let Some(wav) = Wav::open(file, from).map_err(|error| NoSound::Broken(error.to_string()))? {
        return Ok(Sound(Reader::Wav(wav)));
    }
    if let Some(ffmpeg) = probe::ffmpeg() {
        return Ffmpeg::open(&ffmpeg, file, from).map(|ffmpeg| Sound(Reader::Ffmpeg(ffmpeg)));
    }
    by_the_system(file, from)
}

#[cfg(target_os = "macos")]
fn by_the_system(file: &Path, from: f64) -> Result<Sound, NoSound> {
    super::sound_mac::open(file, from).map(|reader| Sound(Reader::System(reader)))
}

#[cfg(not(target_os = "macos"))]
fn by_the_system(_file: &Path, _from: f64) -> Result<Sound, NoSound> {
    Err(NoSound::NoMeans)
}

impl Sound {
    /// The next second of it, or what is left; none at the end.
    pub fn next_second(&mut self) -> Result<Option<Vec<i16>>, NoSound> {
        match &mut self.0 {
            Reader::Wav(wav) => Ok(wav.next_second()),
            Reader::Ffmpeg(ffmpeg) => ffmpeg.next_second(),
            #[cfg(target_os = "macos")]
            Reader::System(reader) => reader.next_second(),
        }
    }
}

/// Channels mixed into one, at `RATE`.
pub(super) fn as_heard(samples: &[i16], channels: usize, rate: u32) -> Vec<i16> {
    let channels = channels.max(1);
    let mixed = |frame: &[i16]| {
        let sum: i32 = frame.iter().map(|sample| i32::from(*sample)).sum();
        (sum / channels as i32) as i16
    };
    let one: Vec<i16> = match channels {
        1 => samples.to_vec(),
        _ => samples.chunks_exact(channels).map(mixed).collect(),
    };
    resample(&one, rate, RATE)
}

fn samples_of(bytes: &[u8]) -> Vec<i16> {
    bytes.as_chunks::<2>().0.iter().map(|pair| i16::from_le_bytes(*pair)).collect()
}

/// As much as there is, up to the whole of `buf`.
fn filled(from: &mut impl Read, buf: &mut [u8]) -> usize {
    let mut at = 0;
    while at < buf.len() {
        match from.read(&mut buf[at..]) {
            Ok(0) => break,
            Ok(n) => at += n,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    at
}

/// A WAV of 16-bit samples.
struct Wav {
    file: File,
    channels: usize,
    rate: u32,
    /// The bytes of sound not read yet.
    left: u64,
}

impl Wav {
    /// None: not a WAV this reads.
    fn open(path: &Path, from: f64) -> std::io::Result<Option<Wav>> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        let mut head = [0u8; 12];
        if filled(&mut file, &mut head) < 12 || &head[..4] != b"RIFF" || &head[8..] != b"WAVE" {
            return Ok(None);
        }
        let (mut at, mut format) = (12u64, None);
        loop {
            let mut chunk = [0u8; 8];
            file.seek(SeekFrom::Start(at))?;
            if filled(&mut file, &mut chunk) < 8 {
                return Ok(None);
            }
            let size = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
            let begins = at + 8;
            match &chunk[..4] {
                b"fmt " => {
                    let mut words = [0u8; 16];
                    if filled(&mut file, &mut words) < 16 {
                        return Ok(None);
                    }
                    let two = |at: usize| u16::from_le_bytes([words[at], words[at + 1]]);
                    let rate = u32::from_le_bytes([words[4], words[5], words[6], words[7]]);
                    let (kind, channels, bits) = (two(0), usize::from(two(2)), two(14));
                    // 1 is plain samples, 0xFFFE the longer header of the same.
                    let plain = matches!(kind, 1 | 0xFFFE) && bits == 16;
                    if !plain || !(1..=16).contains(&channels) || !(4_000..=384_000).contains(&rate) {
                        return Ok(None);
                    }
                    format = Some((channels, rate));
                }
                b"data" => {
                    let Some((channels, rate)) = format else { return Ok(None) };
                    let there = len.saturating_sub(begins);
                    // A WAV written as it came may say 0 or the most here: what is left of the file is its sound.
                    let whole = if size == 0 || size == u32::MAX { there } else { there.min(u64::from(size)) };
                    let frame = channels as u64 * 2;
                    let skipped = ((from.max(0.0) * f64::from(rate)).round() as u64 * frame).min(whole);
                    file.seek(SeekFrom::Start(begins + skipped))?;
                    return Ok(Some(Wav { file, channels, rate, left: whole - skipped }));
                }
                _ => {}
            }
            at = begins + u64::from(size) + u64::from(size % 2);
        }
    }

    fn next_second(&mut self) -> Option<Vec<i16>> {
        let second = self.rate as usize * self.channels * 2;
        let mut bytes = vec![0u8; self.left.min(second as u64) as usize];
        let read = filled(&mut self.file, &mut bytes);
        self.left = if read < bytes.len() { 0 } else { self.left - read as u64 };
        let heard = as_heard(&samples_of(&bytes[..read]), self.channels, self.rate);
        (!heard.is_empty()).then_some(heard)
    }
}

/// The computer's `ffmpeg`, giving the sound as it reads it. Stopped when dropped.
struct Ffmpeg {
    child: Child,
    out: ChildStdout,
    said: mpsc::Receiver<String>,
    any: bool,
}

impl Drop for Ffmpeg {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Ffmpeg {
    fn open(ffmpeg: &Path, file: &Path, from: f64) -> Result<Ffmpeg, NoSound> {
        let broken = |error: std::io::Error| NoSound::Broken(error.to_string());
        let mut command = crate::utils::process::quiet_std(ffmpeg);
        // The file alone: a list of other places given under a film's name opens none of them over the net.
        command.args(["-v", "error", "-nostdin", "-protocol_whitelist", "file,pipe"]);
        if from > 0.0 {
            command.args(["-ss", &format!("{from:.3}")]);
        }
        command.arg("-i").arg(file).args(["-vn", "-sn", "-dn", "-ac", "1", "-ar", "16000", "-f", "s16le", "-"]);
        let mut child =
            command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(broken)?;
        let (out, err) = (child.stdout.take(), child.stderr.take());
        let (tell, said) = mpsc::channel();
        if let Some(mut err) = err {
            std::thread::spawn(move || {
                let mut first = Vec::new();
                let _ = err.by_ref().take(SAID_MOST).read_to_end(&mut first);
                let _ = tell.send(String::from_utf8_lossy(&first).trim().to_string());
                // Read to its end, or it waits for a reader.
                let _ = std::io::copy(&mut err, &mut std::io::sink());
            });
        }
        let Some(out) = out else { return Err(NoSound::Broken("ffmpeg gave no output".into())) };
        Ok(Ffmpeg { child, out, said, any: false })
    }

    fn next_second(&mut self) -> Result<Option<Vec<i16>>, NoSound> {
        let mut bytes = vec![0u8; RATE as usize * 2];
        let read = filled(&mut self.out, &mut bytes);
        if read >= 2 {
            self.any = true;
            return Ok(Some(samples_of(&bytes[..read])));
        }
        let failed = self.child.wait().is_ok_and(|status| !status.success());
        // A file cut short gives what it has.
        if self.any || !failed {
            return Ok(None);
        }
        let said = self.said.recv().unwrap_or_default();
        Err(match said.contains("does not contain any stream") {
            true => NoSound::Silent,
            false => NoSound::Broken(said.chars().take(200).collect()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech::audio::pcm::encode_wav;

    fn all(mut sound: Sound) -> Vec<i16> {
        let mut heard = Vec::new();
        while let Some(second) = sound.next_second().unwrap() {
            assert!(second.len() <= RATE as usize);
            heard.extend(second);
        }
        heard
    }

    /// `seconds` of a sound whose every second is louder than the one before.
    fn steps(seconds: usize, rate: u32) -> Vec<i16> {
        (0..seconds * rate as usize).map(|n| (n / rate as usize) as i16 * 100 + 100).collect()
    }

    #[test]
    fn a_wav_is_read_by_the_second_from_the_one_asked() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("звук.wav");
        std::fs::write(&file, encode_wav(&steps(3, 16_000), 16_000)).unwrap();
        assert_eq!(all(open(&file, 0.0).unwrap()), steps(3, 16_000));
        assert_eq!(all(open(&file, 1.5).unwrap()), steps(3, 16_000)[24_000..]);
        assert!(all(open(&file, 60.0).unwrap()).is_empty(), "past its end there is nothing");
        // Another rate comes out at ours.
        std::fs::write(&file, encode_wav(&steps(2, 48_000), 48_000)).unwrap();
        let heard = all(open(&file, 0.0).unwrap());
        assert_eq!((heard.len(), heard[8_000], heard[24_000]), (32_000, 100, 200));
    }

    #[test]
    fn channels_are_mixed_into_one() {
        assert_eq!(as_heard(&[100, 300, -200, 0], 2, RATE), vec![200, -100]);
        assert_eq!(as_heard(&[7, 8], 1, RATE), vec![7, 8]);
    }

    #[test]
    fn what_is_no_sound_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.mp3");
        std::fs::write(&file, "not a sound at all").unwrap();
        let read = open(&file, 0.0).and_then(|mut sound| sound.next_second());
        assert!(matches!(read, Err(NoSound::Broken(_) | NoSound::NoMeans)), "{read:?}");
        assert!(matches!(open(&dir.path().join("no.mp3"), 0.0).err(), Some(NoSound::Broken(_))));
    }
}
