//! A picture of the home folder shown small (docs/plans/shared-folders.md, «Новые умения папки»): a photo of 20 MB
//! never goes to a phone or a card whole. JPEG, PNG, WebP and GIF are made small here, turned as the camera's EXIF
//! says; a Mac makes HEIC (an iPhone's photos) small by its own `sips`. What was made is kept in DATA_DIR's
//! `folder-previews` — up to 500 MB, the oldest going first — under the file's place, size and time, so the same
//! photo at the same size is made once.
use std::io::Cursor;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// The longest side of a picture made small, at most.
pub const SIDE_MOST: u32 = 2048;
/// The side when none is asked.
pub const SIDE: u32 = 1024;
/// The made pictures kept at most.
pub const KEPT_MOST: u64 = 500 * 1024 * 1024;
/// A picture made small at most, in bytes of its own.
pub const SOURCE_MOST: u64 = 64 * 1024 * 1024;

/// The pictures made small.
pub fn picture(name: &str) -> bool {
    let extension = name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default();
    matches!(extension.as_str(), "jpg" | "jpeg" | "png" | "webp" | "gif" | "heic" | "heif")
}

/// A JPEG of the picture at `source`, its longer side `side` at most; from the kept ones when it was made before.
pub fn preview(source: &Path, side: u32, kept: &Path) -> Result<Vec<u8>, String> {
    let side = side.clamp(64, SIDE_MOST);
    let meta = std::fs::metadata(source).map_err(|error| error.to_string())?;
    if meta.len() > SOURCE_MOST {
        return Err(crate::tr!(plugins::picture_is_larger_than, max = SOURCE_MOST / 1024 / 1024));
    }
    let modified = meta.modified().ok().and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok());
    let key = format!("{}|{}|{:?}|{side}", source.display(), meta.len(), modified);
    let file = kept.join(format!("{}.jpg", hex::encode(&Sha256::digest(key.as_bytes())[..16])));
    if let Ok(bytes) = std::fs::read(&file) {
        return Ok(bytes);
    }
    let name = source.file_name().map(|name| name.to_string_lossy().to_lowercase()).unwrap_or_default();
    let bytes = if name.ends_with(".heic") || name.ends_with(".heif") {
        heic(source, side)?
    } else {
        made_small(source, side)?
    };
    if std::fs::create_dir_all(kept).is_ok() && std::fs::write(&file, &bytes).is_ok() {
        trim(kept);
    }
    Ok(bytes)
}

/// A picture for a phone's card (docs/plans/phone-cards/README.md): as `preview`, but a see-through one stays so, as a
/// PNG: a site's mark or a cut-out photo lies on a card of any colour there. Its bytes and their type.
pub fn clear(source: &Path, side: u32, kept: &Path) -> Result<(Vec<u8>, &'static str), String> {
    let side = side.clamp(64, SIDE_MOST);
    let meta = std::fs::metadata(source).map_err(|error| error.to_string())?;
    if meta.len() > SOURCE_MOST {
        return Err(crate::tr!(plugins::picture_is_larger_than, max = SOURCE_MOST / 1024 / 1024));
    }
    if !see_through(source) {
        return preview(source, side, kept).map(|bytes| (bytes, "image/jpeg"));
    }
    let modified = meta.modified().ok().and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok());
    let key = format!("clear|{}|{}|{:?}|{side}", source.display(), meta.len(), modified);
    let file = kept.join(format!("{}.png", hex::encode(&Sha256::digest(key.as_bytes())[..16])));
    if let Ok(bytes) = std::fs::read(&file) {
        return Ok((bytes, "image/png"));
    }
    let picture = opened(source)?;
    // A mark smaller than asked stays as it is: the phone scales it better than a second copy would.
    let small = if picture.width().max(picture.height()) > side { picture.thumbnail(side, side) } else { picture };
    let mut out = Cursor::new(Vec::new());
    small.write_to(&mut out, image::ImageFormat::Png).map_err(|error| error.to_string())?;
    let bytes = out.into_inner();
    if std::fs::create_dir_all(kept).is_ok() && std::fs::write(&file, &bytes).is_ok() {
        trim(kept);
    }
    Ok((bytes, "image/png"))
}

/// Whether the picture's kind keeps see-through points here, by its head alone.
fn see_through(source: &Path) -> bool {
    use image::ImageDecoder;
    let decoder = image::ImageReader::open(source)
        .ok()
        .and_then(|reader| reader.with_guessed_format().ok())
        .and_then(|reader| reader.into_decoder().ok());
    decoder.is_some_and(|decoder| decoder.color_type().has_alpha())
}

/// The documents a Mac shows small by its own Quick Look (`qlmanage`): «Результаты» of the board
/// (docs/plans/projects-board.md, §8). Elsewhere the panel shows the kind's mark.
pub fn document(name: &str) -> bool {
    let extension = name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default();
    matches!(extension.as_str(), "pdf" | "docx" | "doc" | "xlsx" | "xls" | "pptx" | "key" | "pages" | "numbers" | "rtf")
}

/// A JPEG of a document's first page, its longer side `side` at most, made by Quick Look on a Mac; kept as the
/// pictures are.
pub fn document_preview(source: &Path, side: u32, kept: &Path) -> Result<Vec<u8>, String> {
    if !cfg!(target_os = "macos") {
        return Err(crate::tr!(works::this_file_cannot));
    }
    let side = side.clamp(64, SIDE_MOST);
    let meta = std::fs::metadata(source).map_err(|error| error.to_string())?;
    if meta.len() > SOURCE_MOST {
        return Err(crate::tr!(plugins::file_is_larger_than, max = SOURCE_MOST / 1024 / 1024));
    }
    let modified = meta.modified().ok().and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok());
    let key = format!("ql|{}|{}|{:?}|{side}", source.display(), meta.len(), modified);
    let file = kept.join(format!("{}.jpg", hex::encode(&Sha256::digest(key.as_bytes())[..16])));
    if let Ok(bytes) = std::fs::read(&file) {
        return Ok(bytes);
    }
    let out = std::env::temp_dir().join(format!("duowave-ql-{}", crate::utils::ids::random_hex(6)));
    std::fs::create_dir_all(&out).map_err(|error| error.to_string())?;
    let done = std::process::Command::new("qlmanage")
        .args(["-t", "-s", &side.to_string(), "-o"])
        .arg(&out)
        .arg(source)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    let made = std::fs::read_dir(&out).ok().and_then(|entries| {
        entries.flatten().map(|entry| entry.path()).find(|path| path.extension().is_some_and(|ext| ext == "png"))
    });
    let bytes = match (done, made) {
        (Ok(status), Some(png)) if status.success() => made_small(&png, side),
        _ => Err(crate::tr!(works::this_file_cannot_be)),
    };
    let _ = std::fs::remove_dir_all(&out);
    let bytes = bytes?;
    if std::fs::create_dir_all(kept).is_ok() && std::fs::write(&file, &bytes).is_ok() {
        trim(kept);
    }
    Ok(bytes)
}

/// The longest side of a picture sent to a model that sees: what Claude takes without making it smaller itself.
pub const MODEL_SIDE: u32 = 1568;

/// A JPEG of the picture at `source` for a model that sees (docs/plans/chat-attach.md, section 8): its longer side
/// `MODEL_SIDE` at most, turned as the camera says; not kept.
pub fn for_model(source: &Path) -> Result<Vec<u8>, String> {
    let meta = std::fs::metadata(source).map_err(|error| error.to_string())?;
    if meta.len() > SOURCE_MOST {
        return Err(crate::tr!(plugins::picture_is_larger_than, max = SOURCE_MOST / 1024 / 1024));
    }
    let name = source.file_name().map(|name| name.to_string_lossy().to_lowercase()).unwrap_or_default();
    if name.ends_with(".heic") || name.ends_with(".heif") {
        heic(source, MODEL_SIDE)
    } else {
        made_small(source, MODEL_SIDE)
    }
}

fn made_small(source: &Path, side: u32) -> Result<Vec<u8>, String> {
    jpeg(&on_white(&opened(source)?.thumbnail(side, side)))
}

/// The picture of a file, turned as its camera says.
fn opened(source: &Path) -> Result<image::DynamicImage, String> {
    use image::ImageDecoder;
    let reader = image::ImageReader::open(source)
        .map_err(|error| error.to_string())?
        .with_guessed_format()
        .map_err(|error| error.to_string())?;
    let mut decoder = reader.into_decoder().map_err(|_| crate::tr!(plugins::this_picture_cannot))?;
    let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut picture =
        image::DynamicImage::from_decoder(decoder).map_err(|_| crate::tr!(plugins::this_picture_cannot))?;
    picture.apply_orientation(orientation);
    Ok(picture)
}

fn jpeg(picture: &image::RgbImage) -> Result<Vec<u8>, String> {
    let mut out = Cursor::new(Vec::new());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 82)
        .encode_image(picture)
        .map_err(|error| error.to_string())?;
    Ok(out.into_inner())
}

/// What a window's web view gave of itself.
pub enum Taken {
    /// A PNG or a JPEG.
    File(Vec<u8>),
    /// Four bytes a pixel: red, green, blue, how solid it is.
    Pixels { width: u32, height: u32, rgba: Vec<u8> },
}

/// Colours of one picture closer than this are one colour.
const ONE_COLOUR: u8 = 8;

/// A JPEG of a window `wide` CSS px wide, `tall` of them from its top, two pixels to one at most. A window that shows
/// nothing, all of it one colour, is no picture.
pub fn of_window(taken: Taken, wide: u32, tall: u32) -> Result<Vec<u8>, String> {
    let picture = match taken {
        Taken::File(bytes) => image::load_from_memory(&bytes).map_err(|error| error.to_string())?,
        Taken::Pixels { width, height, rgba } => {
            let pixels = image::RgbaImage::from_raw(width, height, rgba);
            pixels.ok_or("not as many pixels as it says")?.into()
        }
    };
    if picture.width() == 0 || picture.height() == 0 {
        return Err("the window has no size".into());
    }
    let rows = (u64::from(tall) * u64::from(picture.width())).div_ceil(u64::from(wide.max(1)));
    let picture = picture.crop_imm(0, 0, picture.width(), (rows as u32).clamp(1, picture.height()));
    let picture = if picture.width() > wide * 2 { picture.thumbnail(wide * 2, u32::MAX) } else { picture };
    let picture = on_white(&picture);
    let (mut low, mut high) = ([u8::MAX; 3], [0; 3]);
    for pixel in picture.pixels() {
        for (at, of) in pixel.0.into_iter().enumerate() {
            (low[at], high[at]) = (low[at].min(of), high[at].max(of));
        }
    }
    if low.iter().zip(high).all(|(low, high)| high - low < ONE_COLOUR) {
        return Err("the window shows nothing".into());
    }
    jpeg(&picture)
}

/// A JPEG has nothing see-through: such places stand on white, as on a page.
fn on_white(picture: &image::DynamicImage) -> image::RgbImage {
    if !picture.color().has_alpha() {
        return picture.to_rgb8();
    }
    let picture = picture.to_rgba8();
    image::RgbImage::from_fn(picture.width(), picture.height(), |x, y| {
        let [red, green, blue, alpha] = picture.get_pixel(x, y).0;
        let alpha = u16::from(alpha);
        image::Rgb([red, green, blue].map(|of| ((u16::from(of) * alpha + 255 * (255 - alpha)) / 255) as u8))
    })
}

/// HEIC by the Mac's own `sips`; elsewhere it is not shown.
fn heic(source: &Path, side: u32) -> Result<Vec<u8>, String> {
    if !cfg!(target_os = "macos") {
        return Err(crate::tr!(plugins::heic_photos_cannot));
    }
    let out = std::env::temp_dir().join(format!("duowave-heic-{}.jpg", crate::utils::ids::random_hex(6)));
    let done = std::process::Command::new("sips")
        .args(["-s", "format", "jpeg", "-Z", &side.to_string()])
        .arg(source)
        .arg("--out")
        .arg(&out)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|error| error.to_string())?;
    let bytes = std::fs::read(&out).map_err(|_| crate::tr!(plugins::heic_photo_did));
    let _ = std::fs::remove_file(&out);
    if !done.success() {
        return Err(crate::tr!(plugins::heic_photo_did));
    }
    bytes
}

/// The kept pictures within their room, the oldest going first (the videos' covers among them: gateway/media).
pub fn trim(kept: &Path) {
    let Ok(entries) = std::fs::read_dir(kept) else { return };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            Some((meta.modified().ok()?, meta.len(), entry.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|(_, size, _)| size).sum();
    if total <= KEPT_MOST {
        return;
    }
    files.sort_by_key(|(at, _, _)| *at);
    for (_, size, path) in files {
        if total <= KEPT_MOST * 9 / 10 {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_big_picture_is_made_small_once() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("большое.png");
        image::RgbImage::from_pixel(1600, 900, image::Rgb([200, 120, 40])).save(&source).unwrap();
        let kept = dir.path().join("kept");
        let bytes = preview(&source, 400, &kept).unwrap();
        let small = image::load_from_memory(&bytes).unwrap();
        assert_eq!((small.width(), small.height()), (400, 225));
        assert_eq!(std::fs::read_dir(&kept).unwrap().count(), 1);
        assert_eq!(preview(&source, 400, &kept).unwrap(), bytes, "made once");
        assert!(preview(&dir.path().join("нет.png"), 400, &kept).is_err());
        std::fs::write(dir.path().join("битое.jpg"), "not a picture").unwrap();
        assert!(preview(&dir.path().join("битое.jpg"), 400, &kept).is_err());
        assert!(picture("IMG_0001.HEIC") && !picture("doc.pdf"));
    }

    #[test]
    fn a_window_is_taken_from_its_top_at_two_pixels_to_one() {
        // Three pixels to one: a line of words at the top, the rest white.
        let drawn = image::RgbaImage::from_fn(1170, 1560, |_, y| {
            image::Rgba(if y < 90 { [20, 20, 20, 255] } else { [255, 255, 255, 255] })
        });
        let taken = |picture: &image::RgbaImage| Taken::Pixels {
            width: picture.width(),
            height: picture.height(),
            rgba: picture.as_raw().clone(),
        };
        let size = |bytes: &[u8]| image::load_from_memory(bytes).map(|of| (of.width(), of.height())).unwrap();
        assert_eq!(size(&of_window(taken(&drawn), 390, 520).unwrap()), (780, 1040));
        assert_eq!(size(&of_window(taken(&drawn), 390, 240).unwrap()), (780, 480), "cut from below");
        let mut png = Cursor::new(Vec::new());
        image::imageops::thumbnail(&drawn, 390, 520).write_to(&mut png, image::ImageFormat::Png).unwrap();
        assert_eq!(size(&of_window(Taken::File(png.into_inner()), 390, 900).unwrap()), (390, 520), "never made bigger");
        let empty = image::RgbaImage::from_pixel(780, 1040, image::Rgba([250, 250, 250, 255]));
        assert!(of_window(taken(&empty), 390, 520).is_err(), "nothing in it");
        assert!(of_window(Taken::File(b"no".to_vec()), 390, 520).is_err());
    }

    #[test]
    fn what_is_see_through_stands_on_white() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("знак.png");
        image::RgbaImage::from_pixel(64, 64, image::Rgba([0, 0, 0, 0])).save(&source).unwrap();
        let bytes = preview(&source, 64, &dir.path().join("kept")).unwrap();
        let small = image::load_from_memory(&bytes).unwrap().to_rgb8();
        assert!(small.pixels().all(|pixel| pixel.0.iter().all(|of| *of > 250)));
        let half = image::DynamicImage::from(image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 128])));
        assert_eq!(on_white(&half).get_pixel(0, 0).0, [127, 127, 127]);
    }

    #[test]
    fn a_phones_card_keeps_what_is_see_through() {
        let dir = tempfile::tempdir().unwrap();
        let (mark, photo, kept) = (dir.path().join("знак.png"), dir.path().join("фото.png"), dir.path().join("kept"));
        image::RgbaImage::from_pixel(200, 100, image::Rgba([9, 9, 9, 0])).save(&mark).unwrap();
        image::RgbImage::from_pixel(200, 100, image::Rgb([9, 9, 9])).save(&photo).unwrap();
        let (bytes, mime) = clear(&mark, 100, &kept).unwrap();
        let small = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert_eq!((mime, small.dimensions(), small.get_pixel(0, 0).0[3]), ("image/png", (100, 50), 0));
        // A small one is not blown up; one with nothing see-through is a JPEG, as anywhere.
        let (bytes, _) = clear(&mark, 512, &kept).unwrap();
        assert_eq!(image::load_from_memory(&bytes).unwrap().width(), 200);
        assert_eq!(clear(&photo, 100, &kept).unwrap().1, "image/jpeg");
    }
}
