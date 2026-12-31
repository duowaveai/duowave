//! Frames of a film for a model that sees (docs/plans/chat-attach.md, section 9): a few evenly over its length, or the
//! one at a second a person asks about.
//!
//! - **Who cuts them.** A Mac by its own means (`frames_mac.rs`: MP4, MOV, M4V), else the computer's `ffmpeg`. Where
//!   there is neither, the screen that sent the film makes them (panel/src/marks/kinds/shot.ts) and they are put here
//!   (`put`): the model gets the same ones either way.
//! - **Kept** beside the photos made small (`folder-previews`), under the film's size, time and first bytes and not its
//!   place: a film is cut once, and a held one that goes into its chat's folder takes its frames along.
//! - The film itself goes nowhere: a model gets pictures of 640 pixels, and never its sound.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::kind;
use super::probe;
use crate::utils::preview;

/// The longer side of a frame.
pub const SIDE: u32 = 640;
/// The films cut one beside another by `ffmpeg`: each frame is a process of its own.
const AT_ONCE: usize = 4;

/// A frame: its second, and a JPEG.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub at: f64,
    pub jpeg: Vec<u8>,
}

/// How long a film plays, by its header.
pub fn seconds(film: &Path) -> Option<f64> {
    probe::duration(film, sniffed(film)?)
}

/// The seconds `most` frames of a film stand at: the middles of its equal parts, so neither a black start nor the
/// titles take one. A film whose length is not known gives its beginning.
pub fn evenly(seconds: Option<f64>, most: usize) -> Vec<f64> {
    match seconds.filter(|seconds| *seconds > 0.0) {
        Some(seconds) => {
            let part = seconds / most.max(1) as f64;
            (0..most).map(|n| hundredths(part * (n as f64 + 0.5))).collect()
        }
        None => vec![0.0, 1.0, 3.0].into_iter().take(most).collect(),
    }
}

/// Whether this computer cuts frames of a film of this name itself.
pub fn cuts(name: &str) -> bool {
    probe::ffmpeg().is_some() || by_the_system(name)
}

fn by_the_system(name: &str) -> bool {
    let extension = name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default();
    cfg!(target_os = "macos") && matches!(extension.as_str(), "mp4" | "mov" | "m4v")
}

/// The frames at these seconds, those that could be had, in order. `kept`: where they are kept.
pub fn frames(film: &Path, at: &[f64], kept: &Path) -> Vec<Frame> {
    let Some(files) = at.iter().map(|at| file_of(film, *at, kept)).collect::<Option<Vec<PathBuf>>>() else {
        return Vec::new();
    };
    let mut found: Vec<Option<Vec<u8>>> = files.iter().map(|file| std::fs::read(file).ok()).collect();
    let missing: Vec<usize> = (0..at.len()).filter(|n| found[*n].is_none()).collect();
    if !missing.is_empty() {
        let seconds: Vec<f64> = missing.iter().map(|n| at[*n]).collect();
        let made = cut(film, &seconds);
        let any = made.iter().any(Option::is_some);
        for (n, jpeg) in missing.into_iter().zip(made) {
            if let Some(jpeg) = jpeg {
                write(&files[n], &jpeg);
                found[n] = Some(jpeg);
            }
        }
        if any {
            preview::trim(kept);
        }
    }
    at.iter().zip(found).filter_map(|(at, jpeg)| Some(Frame { at: *at, jpeg: jpeg? })).collect()
}

/// A frame a screen made of a film, kept as ours are. Whether it is there now.
pub fn put(film: &Path, at: f64, picture: &[u8], kept: &Path) -> bool {
    let made = preview::of_bytes(picture, SIDE).ok();
    made.zip(file_of(film, at, kept)).is_some_and(|(jpeg, file)| write(&file, &jpeg))
}

fn write(file: &Path, jpeg: &[u8]) -> bool {
    file.parent().is_some_and(|folder| std::fs::create_dir_all(folder).is_ok()) && std::fs::write(file, jpeg).is_ok()
}

/// Where a frame is kept. None: the film is not there.
fn file_of(film: &Path, at: f64, kept: &Path) -> Option<PathBuf> {
    let meta = std::fs::metadata(film).ok()?;
    let modified = meta.modified().ok().and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok());
    let head = hex::encode(&Sha256::digest(head(film)?)[..8]);
    let key = format!("frame|{head}|{}|{modified:?}|{}", meta.len(), (at * 100.0).round() as i64);
    Some(kept.join(format!("{}.jpg", hex::encode(&Sha256::digest(key.as_bytes())[..16]))))
}

fn hundredths(seconds: f64) -> f64 {
    (seconds * 100.0).round() / 100.0
}

fn head(film: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut head = Vec::new();
    std::fs::File::open(film).ok()?.take(4096).read_to_end(&mut head).ok()?;
    Some(head)
}

fn sniffed(film: &Path) -> Option<kind::Sniffed> {
    kind::sniff(&head(film)?, &film.file_name()?.to_string_lossy())
}

/// The frames cut now, in the order asked.
fn cut(film: &Path, at: &[f64]) -> Vec<Option<Vec<u8>>> {
    let name = film.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
    let mut made: Vec<Option<Vec<u8>>> = vec![None; at.len()];
    #[cfg(target_os = "macos")]
    if by_the_system(&name) {
        made = super::frames_mac::frames(film, at, SIDE);
    }
    let _ = name;
    let missing: Vec<usize> = (0..at.len()).filter(|n| made[*n].is_none()).collect();
    let Some(ffmpeg) = probe::ffmpeg().filter(|_| !missing.is_empty()) else { return made };
    for some in missing.chunks(AT_ONCE) {
        let cut: Vec<(usize, Option<Vec<u8>>)> = std::thread::scope(|scope| {
            let each = |n: &usize| {
                let (n, ffmpeg) = (*n, &ffmpeg);
                scope.spawn(move || (n, probe::by_ffmpeg(ffmpeg, film, at[n], SIDE).ok()))
            };
            let running: Vec<_> = some.iter().map(each).collect();
            running.into_iter().filter_map(|one| one.join().ok()).collect()
        });
        for (n, jpeg) in cut {
            made[n] = jpeg;
        }
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_stand_evenly_and_an_unknown_length_gives_the_beginning() {
        assert_eq!(evenly(Some(80.0), 8), vec![5.0, 15.0, 25.0, 35.0, 45.0, 55.0, 65.0, 75.0]);
        assert_eq!(evenly(Some(1.0), 4).len(), 4);
        assert!(evenly(Some(1.0), 8).iter().all(|at| *at > 0.0 && *at < 1.0));
        assert_eq!(evenly(None, 8), vec![0.0, 1.0, 3.0]);
        assert_eq!(evenly(None, 2), vec![0.0, 1.0]);
        assert_eq!(evenly(Some(0.0), 8), evenly(None, 8));
    }

    #[test]
    fn a_frame_a_screen_made_is_kept_and_found_by_its_second() {
        let dir = tempfile::tempdir().unwrap();
        let (film, kept) = (dir.path().join("film.webm"), dir.path().join("kept"));
        std::fs::write(&film, b"no film at all").unwrap();
        let mut picture = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(1200, 600, image::Rgb([20, 120, 200]))
            .write_to(&mut picture, image::ImageFormat::Png)
            .unwrap();
        assert!(put(&film, 2.5, &picture.into_inner(), &kept));
        assert!(!put(&film, 3.5, b"no picture", &kept));
        let found = frames(&film, &[2.5, 3.5], &kept);
        assert_eq!(found.len(), 1, "a frame nobody made is left out");
        assert_eq!(found[0].at, 2.5);
        let small = image::load_from_memory(&found[0].jpeg).unwrap();
        assert_eq!((small.width(), small.height()), (SIDE, SIDE / 2));
        // Moved into its chat's folder, it keeps them.
        let placed = dir.path().join("отпуск.webm");
        std::fs::rename(&film, &placed).unwrap();
        assert_eq!(frames(&placed, &[2.5], &kept).len(), 1);
        std::fs::rename(&placed, &film).unwrap();
        // The film changed: its old frames are not its own any more.
        std::fs::write(&film, b"another one, longer").unwrap();
        assert!(frames(&film, &[2.5], &kept).is_empty());
        assert!(frames(&dir.path().join("none.mp4"), &[1.0], &kept).is_empty());
    }

    /// A film made here by ffmpeg, where the computer has it: a red half, then a blue one.
    #[test]
    fn a_film_is_cut_at_its_seconds() {
        let Some(ffmpeg) = probe::ffmpeg() else { return };
        let dir = tempfile::tempdir().unwrap();
        let film = dir.path().join("film.mp4");
        let made = std::process::Command::new(ffmpeg)
            .args(["-v", "error", "-f", "lavfi", "-i", "color=red:s=320x240:d=2:r=10"])
            .args(["-f", "lavfi", "-i", "color=blue:s=320x240:d=2:r=10"])
            .args(["-filter_complex", "[0][1]concat=n=2:v=1[v]", "-map", "[v]", "-pix_fmt", "yuv420p"])
            .arg(&film)
            .status()
            .unwrap();
        assert!(made.success());
        assert_eq!(seconds(&film), Some(4.0));
        let found = frames(&film, &[0.5, 3.5], &dir.path().join("kept"));
        let colour = |frame: &Frame| {
            let picture = image::load_from_memory(&frame.jpeg).unwrap().to_rgb8();
            assert_eq!((picture.width(), picture.height()), (320, 240), "never made larger");
            *picture.get_pixel(160, 120)
        };
        let (red, blue) = (colour(&found[0]), colour(&found[1]));
        assert!(red[0] > 150 && red[2] < 90, "{red:?}");
        assert!(blue[2] > 150 && blue[0] < 90, "{blue:?}");
    }
}
