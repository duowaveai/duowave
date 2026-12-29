//! What a picture of a character says of itself by its first bytes and its chunks: its size, how many frames it has and
//! how long one round of them takes. Nothing is decoded: a set of ten animations is read in a moment on a speaker too.
//! What is not read here is no picture of ours and is never served (look.rs).

/// A side longer than this is not one of ours.
pub const SIDE_MOST: u32 = 1024;

/// A picture's own kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Webp,
    Png,
    /// HEIC and its sequence, which an Apple Watch reads: its size is not read.
    Heic,
}

impl Kind {
    pub fn mime(self) -> &'static str {
        match self {
            Kind::Webp => "image/webp",
            Kind::Png => "image/png",
            Kind::Heic => "image/heic",
        }
    }

    /// The ending its address has.
    pub fn ending(self) -> &'static str {
        match self {
            Kind::Webp => "webp",
            Kind::Png => "png",
            Kind::Heic => "heic",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picture {
    pub kind: Kind,
    /// Its sides in pixels; none for a kind whose size is not read.
    pub size: Option<(u32, u32)>,
    /// The frames and the milliseconds of one round; none for a still one.
    pub round: Option<(u32, u32)>,
}

fn little(bytes: &[u8]) -> u32 {
    bytes.iter().rev().fold(0, |value, byte| value << 8 | u32::from(*byte))
}

fn big(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0, |value, byte| value << 8 | u32::from(*byte))
}

/// The picture these bytes are; None: broken, of another kind, or bigger than ours are.
pub fn read(bytes: &[u8]) -> Option<Picture> {
    let picture = match bytes {
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', chunks @ ..] => webp(chunks)?,
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', chunks @ ..] => png(chunks)?,
        [_, _, _, _, b'f', b't', b'y', b'p', brand @ ..] => {
            let known: [&[u8]; 6] = [b"heic", b"heix", b"hevc", b"hevx", b"mif1", b"msf1"];
            known.contains(&brand.get(..4)?).then_some(Picture { kind: Kind::Heic, size: None, round: None })?
        }
        _ => return None,
    };
    let fits = |(wide, high): (u32, u32)| (1..=SIDE_MOST).contains(&wide) && (1..=SIDE_MOST).contains(&high);
    picture.size.is_none_or(fits).then_some(picture)
}

fn webp(mut rest: &[u8]) -> Option<Picture> {
    let (mut size, mut frames, mut ms) = (None, 0u32, 0u32);
    while let Some((head, after)) = rest.split_at_checked(8) {
        let length = little(&head[4..8]) as usize;
        let Some(chunk) = after.get(..length) else { break };
        match &head[..4] {
            b"VP8X" => size = Some((1 + little(chunk.get(4..7)?), 1 + little(chunk.get(7..10)?))),
            b"VP8 " if size.is_none() => {
                size = Some((little(chunk.get(6..8)?) & 0x3fff, little(chunk.get(8..10)?) & 0x3fff));
            }
            b"VP8L" if size.is_none() => {
                let sides = little(chunk.get(1..5)?);
                size = Some(((sides & 0x3fff) + 1, (sides >> 14 & 0x3fff) + 1));
            }
            b"ANMF" => {
                frames += 1;
                ms = ms.saturating_add(little(chunk.get(12..15)?));
            }
            _ => {}
        }
        // A chunk of an odd length has a byte of padding.
        rest = after.get(length + length % 2..).unwrap_or_default();
    }
    Some(Picture { kind: Kind::Webp, size: Some(size?), round: (frames > 1).then_some((frames, ms)) })
}

fn png(mut rest: &[u8]) -> Option<Picture> {
    let (mut size, mut frames, mut ms) = (None, 0u32, 0f64);
    while let Some((head, after)) = rest.split_at_checked(8) {
        let length = big(&head[..4]) as usize;
        let Some(chunk) = after.get(..length) else { break };
        match &head[4..8] {
            b"IHDR" => size = Some((big(chunk.get(..4)?), big(chunk.get(4..8)?))),
            b"fcTL" => {
                let (delay, part) = (big(chunk.get(20..22)?), big(chunk.get(22..24)?));
                frames += 1;
                ms += f64::from(delay) * 1000.0 / f64::from(if part == 0 { 100 } else { part });
            }
            _ => {}
        }
        // The chunk's checksum follows it.
        rest = after.get(length + 4..).unwrap_or_default();
    }
    Some(Picture { kind: Kind::Png, size: Some(size?), round: (frames > 1).then_some((frames, ms.round() as u32)) })
}

/// Pictures made up for the tests, here and of the whole gateway.
#[cfg(any(test, feature = "testing"))]
pub mod made {
    fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut chunk = name.to_vec();
        chunk.extend((data.len() as u32).to_le_bytes());
        chunk.extend(data);
        chunk.extend(vec![0; data.len() % 2]);
        chunk
    }

    /// A made-up WebP: its head and its frames' heads are right, there is nothing to draw in it. `mark` makes one of the
    /// same size another file.
    pub fn webp_of(side: u32, frames: u32, ms: u32, mark: u8) -> Vec<u8> {
        let mut extended = vec![0x10, 0, 0, 0];
        for _ in 0..2 {
            extended.extend(&(side - 1).to_le_bytes()[..3]);
        }
        let mut body = b"WEBP".to_vec();
        body.extend(chunk(b"VP8X", &extended));
        for _ in 0..frames {
            let mut frame = vec![0; 12];
            frame.extend(&ms.to_le_bytes()[..3]);
            frame.extend([0, mark]);
            body.extend(chunk(b"ANMF", &frame));
        }
        body.extend(chunk(b"XMP ", &[mark]));
        let mut file = b"RIFF".to_vec();
        file.extend((body.len() as u32).to_le_bytes());
        file.extend(body);
        file
    }

    /// The same as an animated PNG, for a watch.
    pub fn apng_of(side: u32, frames: u32, ms: u16, mark: u8) -> Vec<u8> {
        let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |name: &[u8; 4], data: &[u8]| {
            file.extend((data.len() as u32).to_be_bytes());
            file.extend(name);
            file.extend(data);
            file.extend([0; 4]);
        };
        chunk(b"IHDR", &[&side.to_be_bytes()[..], &side.to_be_bytes(), &[8, 3, 0, 0, 0]].concat());
        for _ in 0..frames {
            chunk(b"fcTL", &[&[0; 20][..], &ms.to_be_bytes(), &1000u16.to_be_bytes(), &[0; 2]].concat());
        }
        chunk(b"tEXt", &[mark]);
        file
    }
}

#[cfg(test)]
mod tests {
    use super::made::{apng_of, webp_of};
    use super::*;

    #[test]
    fn reads_the_size_and_the_round_of_an_animation() {
        let moving = read(&webp_of(256, 48, 84, 1)).unwrap();
        assert_eq!(moving, Picture { kind: Kind::Webp, size: Some((256, 256)), round: Some((48, 4032)) });
        let watch = read(&apng_of(192, 24, 168, 1)).unwrap();
        assert_eq!(watch, Picture { kind: Kind::Png, size: Some((192, 192)), round: Some((24, 4032)) });
        let still = read(&webp_of(128, 0, 0, 1)).unwrap();
        assert_eq!((still.size, still.round), (Some((128, 128)), None));
    }

    #[test]
    fn reads_what_the_image_library_writes() {
        for format in [image::ImageFormat::WebP, image::ImageFormat::Png] {
            let mut file = std::io::Cursor::new(Vec::new());
            image::RgbaImage::new(96, 64).write_to(&mut file, format).unwrap();
            assert_eq!(read(&file.into_inner()).unwrap().size, Some((96, 64)), "{format:?}");
        }
    }

    #[test]
    fn refuses_what_is_no_picture_of_ours() {
        assert_eq!(read(b"<svg onload=alert(1)>"), None);
        assert_eq!(read(b"RIFF\0\0\0\0WEBP"), None, "nothing in it");
        assert_eq!(read(&webp_of(4096, 0, 0, 1)), None, "too big a side");
        assert_eq!(read(&webp_of(256, 48, 84, 1)[..40]).and_then(|picture| picture.round), None, "cut short");
        assert_eq!(read(b""), None);
    }
}
