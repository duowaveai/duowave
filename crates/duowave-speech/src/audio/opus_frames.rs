//! Opus packets as a stream of bytes (docs/plans/phone-ear.md, «Compression (Opus)»): each packet after its length in
//! 2 bytes big-endian, the bytes in pieces of any size — a phone's sound streamed to the hub's live ear. A piece may
//! end inside a length or inside a packet: the rest waits for the next piece.

use std::fmt;

/// The longest packet taken: three of Opus's largest frames (as the encoder's buffer, opus.rs). A longer length is not
/// a packet but a broken stream.
pub const MAX_PACKET: usize = 1276 * 3;

/// A length no packet has: the stream is broken from there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooLong(pub usize);

impl fmt::Display for TooLong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "an Opus packet of {} bytes, more than {MAX_PACKET}", self.0)
    }
}

impl std::error::Error for TooLong {}

/// Length-prefixed packets from pieces of bytes.
#[derive(Debug, Default)]
pub struct LengthPrefixed {
    held: Vec<u8>,
}

impl LengthPrefixed {
    pub fn new() -> LengthPrefixed {
        LengthPrefixed::default()
    }

    /// The whole packets these bytes complete, in order; an empty one is a packet the sender lost.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<Vec<u8>>, TooLong> {
        self.held.extend_from_slice(bytes);
        let mut packets = Vec::new();
        let mut at = 0;
        while self.held.len() - at >= 2 {
            let length = usize::from(u16::from_be_bytes([self.held[at], self.held[at + 1]]));
            if length > MAX_PACKET {
                return Err(TooLong(length));
            }
            if self.held.len() - at - 2 < length {
                break;
            }
            packets.push(self.held[at + 2..at + 2 + length].to_vec());
            at += 2 + length;
        }
        self.held.drain(..at);
        Ok(packets)
    }

    /// Bytes of an unfinished packet: the stream ended inside one.
    pub fn pending(&self) -> usize {
        self.held.len()
    }
}

/// The bytes of packets as a sender frames them.
pub fn frame(packets: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    for packet in packets {
        out.extend_from_slice(&(packet.len() as u16).to_be_bytes());
        out.extend_from_slice(packet);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_come_whole_whatever_the_pieces_cut() {
        let packets: Vec<Vec<u8>> = (0..20u8).map(|n| vec![n; usize::from(n) * 7]).collect();
        let bytes = frame(&packets);
        for size in [1, 2, 3, 5, 17, 64, 1000] {
            let mut reader = LengthPrefixed::new();
            let read: Vec<Vec<u8>> = bytes.chunks(size).flat_map(|piece| reader.push(piece).unwrap()).collect();
            assert_eq!(read, packets, "pieces of {size}");
            assert_eq!(reader.pending(), 0);
        }
    }

    #[test]
    fn a_length_no_packet_has_breaks_the_stream_and_a_cut_packet_waits() {
        let mut reader = LengthPrefixed::new();
        assert_eq!(reader.push(&[0xff, 0xff, 1, 2]), Err(TooLong(0xffff)));
        let mut reader = LengthPrefixed::new();
        assert!(reader.push(&[0, 3, 9]).unwrap().is_empty());
        assert_eq!(reader.pending(), 3);
    }
}
