//! The Ogg container (RFC 3533): a stream of pages, each a header, a table of the packets' lengths (the lacing values)
//! and the packets' bytes, checked by a CRC-32. A page is what a checkpoint writes whole, and the last whole page is
//! where a file cut by a crash is read up to.

/// Every page begins with it.
const CAPTURE: &[u8; 4] = b"OggS";
/// The page goes on with a packet begun on the page before.
pub const CONTINUED: u8 = 0x01;
/// The stream's first page.
pub const FIRST: u8 = 0x02;
/// The stream's last page.
pub const LAST: u8 = 0x04;
/// A page's header up to its lacing table.
const HEADER: usize = 27;
/// Where the CRC sits in the header.
const CRC_AT: usize = 22;
/// The most lacing values a page holds.
pub const MAX_LACING: usize = 255;

/// Ogg's CRC-32 table: polynomial 0x04C11DB7, most significant bit first.
const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut index = 0;
    while index < 256 {
        let mut remainder = (index as u32) << 24;
        let mut bit = 0;
        while bit < 8 {
            remainder = if remainder & 0x8000_0000 != 0 { (remainder << 1) ^ 0x04C1_1DB7 } else { remainder << 1 };
            bit += 1;
        }
        table[index] = remainder;
        index += 1;
    }
    table
};

/// The CRC-32 of Ogg: polynomial 0x04C11DB7, not reflected, starting from zero, no final inversion.
pub fn crc32(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0, |crc, &byte| (crc << 8) ^ CRC_TABLE[usize::from((crc >> 24) as u8 ^ byte)])
}

/// How many lacing values a packet of this length takes: one per whole 255 bytes, and one for the rest (0 when the
/// length is a multiple of 255, so a reader knows the packet ends).
pub fn lacing_values(length: usize) -> usize {
    length / 255 + 1
}

/// One page's bytes, holding whole packets: [`MAX_LACING`] lacing values in all at most, which the caller keeps to.
pub fn page(flags: u8, granule: i64, serial: u32, sequence: u32, packets: &[&[u8]]) -> Vec<u8> {
    let mut table = Vec::new();
    for packet in packets {
        table.extend(std::iter::repeat_n(255u8, packet.len() / 255));
        table.push((packet.len() % 255) as u8);
    }
    debug_assert!(table.len() <= MAX_LACING, "a page of {} lacing values", table.len());
    let length = packets.iter().map(|packet| packet.len()).sum::<usize>();
    let mut bytes = Vec::with_capacity(HEADER + table.len() + length);
    bytes.extend_from_slice(CAPTURE);
    bytes.push(0);
    bytes.push(flags);
    bytes.extend_from_slice(&granule.to_le_bytes());
    bytes.extend_from_slice(&serial.to_le_bytes());
    bytes.extend_from_slice(&sequence.to_le_bytes());
    bytes.extend_from_slice(&[0; 4]);
    bytes.push(table.len() as u8);
    bytes.extend_from_slice(&table);
    for packet in packets {
        bytes.extend_from_slice(packet);
    }
    let crc = crc32(&bytes);
    bytes[CRC_AT..CRC_AT + 4].copy_from_slice(&crc.to_le_bytes());
    bytes
}

/// A page read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub flags: u8,
    /// The samples decodable up to the last packet that ends on the page (-1: no packet ends on it).
    pub granule: i64,
    pub serial: u32,
    pub sequence: u32,
    /// The packets that end on this page; the first may have begun on pages before.
    pub packets: Vec<Vec<u8>>,
}

/// A stream's pages, read from its start up to the first page that is cut short or does not check.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pages {
    pub pages: Vec<Page>,
    /// The bytes the whole, checked pages take: where a broken tail begins.
    pub good: usize,
}

/// Reads the pages of `bytes`. A packet that a page leaves open goes on into the next one; one whose next page does
/// not say it continues is dropped, as RFC 3533 says.
pub fn read(bytes: &[u8]) -> Pages {
    let mut pages = Pages::default();
    let mut open = Vec::new();
    let mut at = 0;
    while let Some((page, length)) = one(&bytes[at..], &mut open) {
        pages.pages.push(page);
        at += length;
        pages.good = at;
    }
    pages
}

/// The page at the start of `bytes` and its length, or None when it is cut short or broken.
fn one(bytes: &[u8], open: &mut Vec<u8>) -> Option<(Page, usize)> {
    let header = bytes.get(..HEADER)?;
    if &header[..4] != CAPTURE || header[4] != 0 {
        return None;
    }
    let segments = usize::from(header[26]);
    let table = bytes.get(HEADER..HEADER + segments)?;
    let length = HEADER + segments + table.iter().map(|&value| usize::from(value)).sum::<usize>();
    let whole = bytes.get(..length)?;
    let mut zeroed = whole.to_vec();
    zeroed[CRC_AT..CRC_AT + 4].fill(0);
    let stored = u32::from_le_bytes(whole[CRC_AT..CRC_AT + 4].try_into().ok()?);
    if crc32(&zeroed) != stored {
        return None;
    }
    let flags = header[5];
    if flags & CONTINUED == 0 {
        open.clear();
    }
    let mut packets = Vec::new();
    let mut data = &whole[HEADER + segments..];
    for &value in table {
        let (part, rest) = data.split_at(usize::from(value));
        open.extend_from_slice(part);
        data = rest;
        if value < 255 {
            packets.push(std::mem::take(open));
        }
    }
    let page = Page {
        flags,
        granule: i64::from_le_bytes(header[6..14].try_into().ok()?),
        serial: u32::from_le_bytes(header[14..18].try_into().ok()?),
        sequence: u32::from_le_bytes(header[18..22].try_into().ok()?),
        packets,
    };
    Some((page, length))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_crc_is_ogg_s_the_posix_cksum_crc_without_its_final_inversion() {
        // CRC-32/CKSUM checks "123456789" as 0x765E7680 after inverting; Ogg does not invert.
        assert_eq!(crc32(b"123456789"), !0x765E_7680);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn packets_of_every_awkward_length_come_back_whole() {
        let lengths = [0usize, 1, 254, 255, 256, 510, 1000];
        let packets: Vec<Vec<u8>> = lengths.iter().map(|&n| (0..n).map(|i| (i * 7 + n) as u8).collect()).collect();
        let refs: Vec<&[u8]> = packets.iter().map(Vec::as_slice).collect();
        let bytes = page(FIRST, 4242, 7, 0, &refs);
        assert_eq!(bytes[26] as usize, lengths.iter().map(|&n| lacing_values(n)).sum::<usize>());
        let read = read(&bytes);
        assert_eq!(read.good, bytes.len());
        assert_eq!(read.pages.len(), 1);
        let page = &read.pages[0];
        assert_eq!((page.flags, page.granule, page.serial, page.sequence), (FIRST, 4242, 7, 0));
        assert_eq!(page.packets, packets);
    }

    #[test]
    fn reading_stops_at_a_page_cut_short_or_spoiled() {
        let first = page(FIRST, 0, 1, 0, &[b"head"]);
        let second = page(0, 960, 1, 1, &[b"one", b"two"]);
        let mut bytes = [first.clone(), second.clone()].concat();
        assert_eq!(read(&bytes).pages.len(), 2);

        bytes.truncate(first.len() + second.len() - 1);
        let cut = read(&bytes);
        assert_eq!((cut.pages.len(), cut.good), (1, first.len()));

        let mut spoiled = [first.clone(), second].concat();
        let last = spoiled.len() - 1;
        spoiled[last] ^= 0x20;
        let spoiled = read(&spoiled);
        assert_eq!((spoiled.pages.len(), spoiled.good), (1, first.len()), "a flipped bit fails the CRC");
    }

    #[test]
    fn a_packet_may_go_on_over_a_page() {
        // This crate never splits a packet, but a file from elsewhere may.
        let long: Vec<u8> = (0..300).map(|i| i as u8).collect();
        let mut first = page(FIRST, -1, 1, 0, &[&long[..255]]);
        // A page that ends on a 255 leaves the packet open: rebuild it without the closing 0.
        let segments = first[26] as usize;
        assert_eq!(first[27..27 + segments], [255, 0]);
        first.remove(28);
        first[26] = 1;
        first[CRC_AT..CRC_AT + 4].fill(0);
        let crc = crc32(&first);
        first[CRC_AT..CRC_AT + 4].copy_from_slice(&crc.to_le_bytes());
        let second = page(CONTINUED | LAST, 960, 1, 1, &[&long[255..]]);
        let read = read(&[first, second].concat());
        assert_eq!(read.pages.len(), 2);
        assert!(read.pages[0].packets.is_empty());
        assert_eq!(read.pages[1].packets, vec![long]);
    }
}
