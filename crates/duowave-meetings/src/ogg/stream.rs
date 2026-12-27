//! One track's sound as an Ogg Opus stream (RFC 7845) that grows while the meeting goes: 16 kHz mono speech in
//! 20 ms packets, a page about every second. The writer only makes bytes; the meeting's folder
//! ([`crate::checkpoints`]) decides when they go to the file, so a checkpoint writes whole pages and a file cut by a
//! crash ends on a whole page or on a tail [`inspect`] finds.
//!
//! Granule positions count 48 kHz samples, as Ogg Opus does at every rate: a 16 kHz sample is three. The first
//! [`OpusWriter::pre_skip`] of them are the encoder's lookahead, which a decoder drops; at the end the encoder is fed
//! silence until the last real sample is out, and the last page's granule position cuts the padding off again.

use std::io;
use std::path::Path;
use std::time::Duration;

use super::opus::{Decoder, Encoder, OpusError};
use super::page;

/// The rate the tracks are recorded at.
const RATE: u32 = 16_000;
/// A packet: 20 ms at 16 kHz.
pub const FRAME: usize = 320;
/// 48 kHz samples (the granule's unit) in a 16 kHz one.
const UPSAMPLE: u64 = 3;
/// Packets on a page: a page about every second.
const PAGE_PACKETS: usize = 50;
/// The encoder's name in the comment header.
const VENDOR: &str = "libopus 1.3.1 (unsafe-libopus)";

/// The identification header: version 1, one channel, the pre-skip, the input's rate, no gain, channel mapping 0.
fn head(pre_skip: u16) -> Vec<u8> {
    let mut head = b"OpusHead".to_vec();
    head.push(1);
    head.push(1);
    head.extend_from_slice(&pre_skip.to_le_bytes());
    head.extend_from_slice(&RATE.to_le_bytes());
    head.extend_from_slice(&0i16.to_le_bytes());
    head.push(0);
    head
}

/// The comment header: the encoder's name and no comments.
fn tags() -> Vec<u8> {
    let mut tags = b"OpusTags".to_vec();
    tags.extend_from_slice(&(VENDOR.len() as u32).to_le_bytes());
    tags.extend_from_slice(VENDOR.as_bytes());
    tags.extend_from_slice(&0u32.to_le_bytes());
    tags
}

/// The pre-skip of an identification header, or None when the packet is not one.
fn pre_skip_of(head: &[u8]) -> Option<u16> {
    if head.len() < 19 || &head[..8] != b"OpusHead" || head[9] != 1 {
        return None;
    }
    Some(u16::from_le_bytes([head[10], head[11]]))
}

/// A track's Ogg Opus stream, made as the sound comes.
pub struct OpusWriter {
    encoder: Encoder,
    serial: u32,
    /// The next page's number.
    sequence: u32,
    pre_skip: u16,
    /// The encoder's lookahead, in 16 kHz samples.
    lookahead: u64,
    /// Samples waiting for the rest of their 20 ms.
    frame: Vec<i16>,
    /// The open page's packets and their lacing values.
    packets: Vec<Vec<u8>>,
    lacing: usize,
    /// Closed pages not taken yet.
    pages: Vec<u8>,
    /// Packets made so far.
    frames: u64,
    /// Samples taken so far.
    taken: u64,
}

impl OpusWriter {
    /// A stream of 16 kHz mono speech at `bitrate` bits a second; its two header pages are the first bytes
    /// [`OpusWriter::take`] gives. `serial`: the stream's number, any one within a file.
    pub fn new(serial: u32, bitrate: u32) -> Result<OpusWriter, OpusError> {
        let mut encoder = Encoder::voice(RATE, bitrate)?;
        let lookahead = encoder.lookahead()? as u64;
        let pre_skip = u16::try_from(lookahead * UPSAMPLE).unwrap_or(u16::MAX);
        let mut pages = page::page(page::FIRST, 0, serial, 0, &[&head(pre_skip)]);
        pages.extend(page::page(0, 0, serial, 1, &[&tags()]));
        Ok(OpusWriter {
            encoder,
            serial,
            sequence: 2,
            pre_skip,
            lookahead,
            frame: Vec::with_capacity(FRAME),
            packets: Vec::new(),
            lacing: 0,
            pages,
            frames: 0,
            taken: 0,
        })
    }

    /// The decoder's skip at the start, in 48 kHz samples.
    pub fn pre_skip(&self) -> u16 {
        self.pre_skip
    }

    /// Samples taken so far.
    pub fn taken(&self) -> u64 {
        self.taken
    }

    /// Takes sound: 16 kHz mono.
    pub fn push(&mut self, mut pcm: &[i16]) -> Result<(), OpusError> {
        self.taken += pcm.len() as u64;
        if !self.frame.is_empty() {
            let part = (FRAME - self.frame.len()).min(pcm.len());
            self.frame.extend_from_slice(&pcm[..part]);
            pcm = &pcm[part..];
            if self.frame.len() < FRAME {
                return Ok(());
            }
            let frame = std::mem::take(&mut self.frame);
            self.encode(&frame)?;
        }
        while pcm.len() >= FRAME {
            self.encode(&pcm[..FRAME])?;
            pcm = &pcm[FRAME..];
        }
        self.frame.extend_from_slice(pcm);
        Ok(())
    }

    /// One packet onto the open page. A full page is closed before, not after, so the page that is open always holds
    /// the last packet: the stream's last page is never left empty.
    fn encode(&mut self, frame: &[i16]) -> Result<(), OpusError> {
        let packet = self.encoder.encode(frame, FRAME)?;
        let lacing = page::lacing_values(packet.len());
        if self.packets.len() >= PAGE_PACKETS || self.lacing + lacing > page::MAX_LACING {
            self.close(0, self.frames * FRAME as u64 * UPSAMPLE);
        }
        self.packets.push(packet);
        self.lacing += lacing;
        self.frames += 1;
        Ok(())
    }

    fn close(&mut self, flags: u8, granule: u64) {
        let packets: Vec<&[u8]> = self.packets.iter().map(Vec::as_slice).collect();
        let granule = i64::try_from(granule).unwrap_or(i64::MAX);
        self.pages.extend(page::page(flags, granule, self.serial, self.sequence, &packets));
        self.sequence += 1;
        self.packets.clear();
        self.lacing = 0;
    }

    /// The pages made since the last call, the open one closed first: what a checkpoint writes. The samples short of
    /// a whole packet wait for the next.
    pub fn take(&mut self) -> Vec<u8> {
        if !self.packets.is_empty() {
            self.close(0, self.frames * FRAME as u64 * UPSAMPLE);
        }
        std::mem::take(&mut self.pages)
    }

    /// The stream's end: the encoder is fed silence until the last real sample is out, and the last page's granule
    /// position cuts the padding off. The rest of the pages.
    pub fn finish(mut self) -> Result<Vec<u8>, OpusError> {
        let needed = self.taken + self.lookahead;
        while self.frames * (FRAME as u64) < needed {
            let mut frame = std::mem::take(&mut self.frame);
            frame.resize(FRAME, 0);
            self.encode(&frame)?;
        }
        let end = u64::from(self.pre_skip) + self.taken * UPSAMPLE;
        self.close(page::LAST, end);
        Ok(std::mem::take(&mut self.pages))
    }
}

/// What a track's file holds, read up to its last whole page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Inspected {
    /// The sound the whole pages hold: their last granule position less the pre-skip.
    pub length: Duration,
    /// Whether the stream's last page is there: the track was finished, not cut.
    pub ended: bool,
    /// The bytes the whole pages take: a broken tail begins here.
    pub good: u64,
    /// The file's size.
    pub size: u64,
}

/// Reads a track's file as far as its pages are whole. An error when it does not begin as an Ogg Opus stream.
pub fn inspect(path: &Path) -> io::Result<Inspected> {
    let bytes = std::fs::read(path)?;
    let pages = page::read(&bytes);
    let pre_skip = pages
        .pages
        .first()
        .and_then(|first| first.packets.first())
        .and_then(|head| pre_skip_of(head))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "not an Ogg Opus stream"))?;
    let granule = pages.pages.iter().rev().map(|page| page.granule).find(|&granule| granule >= 0).unwrap_or(0);
    let samples = (granule as u64).saturating_sub(u64::from(pre_skip));
    Ok(Inspected {
        length: Duration::from_nanos((u128::from(samples) * 1_000_000_000 / 48_000) as u64),
        ended: pages.pages.last().is_some_and(|page| page.flags & page::LAST != 0),
        good: pages.good as u64,
        size: bytes.len() as u64,
    })
}

/// A track's sound decoded back to 16 kHz mono, as far as its pages are whole: for hearing a meeting again, and for
/// the tests.
pub fn decode(path: &Path) -> io::Result<Vec<i16>> {
    decode_bytes(&std::fs::read(path)?)
}

/// [`decode`] of a stream in memory.
pub fn decode_bytes(bytes: &[u8]) -> io::Result<Vec<i16>> {
    let pages = page::read(bytes);
    let invalid = |why: String| io::Error::new(io::ErrorKind::InvalidData, why);
    let mut packets = pages.pages.iter().flat_map(|page| page.packets.iter());
    let pre_skip =
        packets.next().and_then(|head| pre_skip_of(head)).ok_or_else(|| invalid("not an Ogg Opus stream".into()))?;
    let _tags = packets.next();
    let mut decoder = Decoder::new(RATE).map_err(|error| invalid(error.to_string()))?;
    let mut pcm = Vec::new();
    for packet in packets {
        pcm.extend(decoder.decode(packet).map_err(|error| invalid(error.to_string()))?);
    }
    let granule = pages.pages.iter().rev().map(|page| page.granule).find(|&granule| granule >= 0).unwrap_or(0);
    let end = ((granule as u64).saturating_sub(u64::from(pre_skip)) / UPSAMPLE) as usize;
    let skip = (u64::from(pre_skip) / UPSAMPLE) as usize;
    pcm.drain(..skip.min(pcm.len()));
    pcm.truncate(end);
    Ok(pcm)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn tone(hz: f64, millis: u64, amplitude: f64) -> Vec<i16> {
        let n = (millis * 16) as usize;
        (0..n).map(|i| ((i as f64 * hz * std::f64::consts::TAU / 16000.0).sin() * amplitude) as i16).collect()
    }

    fn rms(pcm: &[i16]) -> f64 {
        (pcm.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / pcm.len().max(1) as f64).sqrt()
    }

    /// Writes `pages` to a file of its own and reads it back.
    fn file(pages: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("track.opus");
        std::fs::write(&path, pages).unwrap();
        (dir, path)
    }

    #[test]
    fn a_track_reads_back_page_by_page_and_decodes_to_the_same_length() {
        let sound = [tone(300.0, 1000, 8000.0), vec![0; 8000], tone(500.0, 870, 6000.0)].concat();
        let mut writer = OpusWriter::new(0x5eed, 24_000).unwrap();
        let mut bytes = Vec::new();
        for (index, chunk) in sound.chunks(700).enumerate() {
            writer.push(chunk).unwrap();
            if index == 20 {
                bytes.extend(writer.take()); // a checkpoint in the middle
            }
        }
        assert_eq!(writer.taken(), sound.len() as u64);
        let pre_skip = writer.pre_skip();
        assert_eq!(pre_skip, 312, "the encoder's 104 samples at 16 kHz, counted at 48");
        bytes.extend(writer.finish().unwrap());

        let read = page::read(&bytes);
        assert_eq!(read.good, bytes.len(), "every page whole and its CRC right");
        let pages = read.pages;
        assert!(pages.len() > 4);
        assert_eq!(pages[0].flags, page::FIRST);
        assert_eq!(pages[0].packets.len(), 1, "the identification header alone on the first page");
        let head = &pages[0].packets[0];
        assert_eq!((&head[..8], head[8], head[9]), (&b"OpusHead"[..], 1, 1));
        assert_eq!(pre_skip_of(head), Some(312));
        assert_eq!(u32::from_le_bytes(head[12..16].try_into().unwrap()), 16_000);
        assert_eq!(&pages[1].packets[0][..8], b"OpusTags");
        assert_eq!((pages[0].granule, pages[1].granule), (0, 0));
        for (number, page) in pages.iter().enumerate() {
            assert_eq!(page.sequence, number as u32);
            assert_eq!(page.serial, 0x5eed);
            let last = number == pages.len() - 1;
            assert_eq!(page.flags & page::LAST != 0, last, "only the last page ends the stream");
            assert_eq!(page.flags & page::CONTINUED, 0, "packets are never split");
        }
        assert!(pages.windows(2).all(|pair| pair[0].granule <= pair[1].granule), "granules never go back");
        assert_eq!(pages.last().unwrap().granule as u64, 312 + sound.len() as u64 * 3, "the end cut to the sound");

        let (_dir, path) = file(&bytes);
        let decoded = decode(&path).unwrap();
        assert_eq!(decoded.len(), sound.len(), "the padding cut off, the pre-skip dropped");
        let first = rms(&decoded[1600..14400]);
        assert!((first / rms(&sound[1600..14400]) - 1.0).abs() < 0.25, "the tone comes back: {first}");
        assert!(rms(&decoded[17600..23200]) < 200.0, "and the silence too");
        assert!(rms(&decoded[25600..]) > 2500.0, "the second tone, up to its end");

        let inspected = inspect(&path).unwrap();
        assert!(inspected.ended);
        assert_eq!(inspected.good, inspected.size);
        assert_eq!(inspected.length, Duration::from_millis(2370));
    }

    #[test]
    fn a_track_cut_after_a_checkpoint_holds_the_sound_up_to_it() {
        let mut writer = OpusWriter::new(1, 24_000).unwrap();
        writer.push(&tone(300.0, 3010, 8000.0)).unwrap();
        let mut bytes = writer.take();
        writer.push(&tone(300.0, 2000, 8000.0)).unwrap();
        // The crash: what was not taken is lost, and the next page was half written. The next take is two pages of
        // about the same size: a quarter of it is inside the first, wherever the encoder's packets fall.
        let next = writer.take();
        let cut = next.len() / 4;
        assert!(page::read(&next[..cut]).pages.is_empty(), "the cut is inside the next take's first page");
        bytes.extend_from_slice(&next[..cut]);

        let (_dir, path) = file(&bytes);
        let inspected = inspect(&path).unwrap();
        assert!(!inspected.ended);
        assert!(inspected.good < inspected.size);
        // 3.01 s taken: 150 whole packets out, less the encoder's lookahead.
        assert_eq!(inspected.length, Duration::from_micros(3_000_000 - 6_500));
        let decoded = decode(&path).unwrap();
        assert_eq!(decoded.len(), 150 * 320 - 104);
    }

    #[test]
    fn a_track_with_no_sound_is_still_a_stream() {
        let writer = OpusWriter::new(2, 24_000).unwrap();
        let (_dir, path) = file(&writer.finish().unwrap());
        assert_eq!(decode(&path).unwrap(), Vec::<i16>::new());
        let inspected = inspect(&path).unwrap();
        assert!(inspected.ended);
        assert_eq!(inspected.length, Duration::ZERO);
        let (_dir, garbage) = file(b"not a stream at all");
        assert_eq!(inspect(&garbage).unwrap_err().kind(), io::ErrorKind::InvalidData);
    }
}
