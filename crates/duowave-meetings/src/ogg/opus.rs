//! The Opus codec: safe wrappers over libopus, in the pattern of DuoWave's voice channel
//! (crates/duowave-voice/src/speech/audio/opus.rs). unsafe-libopus is libopus 1.3.1 translated to Rust by c2rust and
//! checked against the C library on the IETF test vectors: the same codec with nothing to compile or link, so the core
//! builds without a C toolchain. Every `unsafe` of this crate is in this file.

use std::fmt;
use std::ptr::NonNull;

use unsafe_libopus::varargs::{VarArg, VarArgs};

/// Encoded packets are at most this long: three of the largest frames.
const MAX_PACKET_SIZE: usize = 1276 * 3;

/// A libopus error code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpusError(pub i32);

impl fmt::Display for OpusError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self.0 {
            0 => "OK",
            -1 => "Bad argument",
            -2 => "Buffer too small",
            -3 => "Internal error",
            -4 => "Invalid packet",
            -5 => "Unimplemented",
            -6 => "Invalid state",
            -7 => "Memory allocation fail",
            _ => return write!(f, "error {}", self.0),
        };
        f.write_str(name)
    }
}

impl std::error::Error for OpusError {}

/// The state libopus left in `error`, or allocation failure when it gave none.
fn created<T>(raw: *mut T, error: i32) -> Result<NonNull<T>, OpusError> {
    match NonNull::new(raw) {
        Some(raw) if error == unsafe_libopus::OPUS_OK => Ok(raw),
        _ => Err(OpusError(if error < 0 { error } else { unsafe_libopus::OPUS_ALLOC_FAIL })),
    }
}

/// A mono Opus encoder for speech.
pub struct Encoder {
    raw: NonNull<unsafe_libopus::OpusEncoder>,
}

// SAFETY: the encoder's state is plain memory owned by this value alone; libopus keeps no thread-local state.
unsafe impl Send for Encoder {}

impl Encoder {
    /// Speech at `sample_rate`, `bitrate` bits a second (VBR), complexity 5: a meeting runs for an hour on a laptop,
    /// and above 5 libopus spends much more for little a recognizer would hear.
    pub fn voice(sample_rate: u32, bitrate: u32) -> Result<Encoder, OpusError> {
        let mut error = 0;
        // SAFETY: libopus checks the rate, channels and application and reports through `error`, a valid pointer.
        let raw = unsafe {
            unsafe_libopus::opus_encoder_create(
                sample_rate as i32,
                1,
                unsafe_libopus::OPUS_APPLICATION_VOIP,
                &mut error,
            )
        };
        let raw = created(raw, error).inspect_err(|_| {
            if !raw.is_null() {
                // SAFETY: a state libopus allocated and nothing else holds.
                unsafe { unsafe_libopus::opus_encoder_destroy(raw) };
            }
        })?;
        let mut encoder = Encoder { raw };
        encoder.set(unsafe_libopus::OPUS_SET_BITRATE_REQUEST, i32::try_from(bitrate).unwrap_or(i32::MAX))?;
        encoder.set(unsafe_libopus::OPUS_SET_SIGNAL_REQUEST, unsafe_libopus::OPUS_SIGNAL_VOICE)?;
        encoder.set(unsafe_libopus::OPUS_SET_COMPLEXITY_REQUEST, 5)?;
        Ok(encoder)
    }

    fn set(&mut self, request: i32, value: i32) -> Result<(), OpusError> {
        // SAFETY: a setter request with the one integer it takes; the state is ours alone (&mut self).
        let result = unsafe {
            unsafe_libopus::opus_encoder_ctl_impl(self.raw.as_ptr(), request, VarArgs::new(vec![VarArg::I32(value)]))
        };
        if result == unsafe_libopus::OPUS_OK {
            Ok(())
        } else {
            Err(OpusError(result))
        }
    }

    /// The samples the encoder holds back before its first output (at its own rate): a decoder skips as many at the
    /// start (Ogg Opus's pre-skip), and the end is padded by as many so the last sound comes out.
    pub fn lookahead(&mut self) -> Result<usize, OpusError> {
        let mut value = 0i32;
        // SAFETY: a getter request with the one output it writes, a valid i32; the state is ours alone.
        let result = unsafe {
            unsafe_libopus::opus_encoder_ctl_impl(
                self.raw.as_ptr(),
                unsafe_libopus::OPUS_GET_LOOKAHEAD_REQUEST,
                VarArgs::new(vec![VarArg::I32Out(&mut value)]),
            )
        };
        if result != unsafe_libopus::OPUS_OK {
            return Err(OpusError(result));
        }
        usize::try_from(value).map_err(|_| OpusError(unsafe_libopus::OPUS_INTERNAL_ERROR))
    }

    /// One packet from `frame_size` samples (2.5 to 60 ms of audio).
    pub fn encode(&mut self, pcm: &[i16], frame_size: usize) -> Result<Vec<u8>, OpusError> {
        if frame_size == 0 || pcm.len() < frame_size {
            return Err(OpusError(unsafe_libopus::OPUS_BAD_ARG));
        }
        let mut packet = vec![0u8; MAX_PACKET_SIZE];
        // SAFETY: `pcm` holds frame_size samples, `packet` is writable for its whole length, and the state is ours
        // alone (&mut self).
        let length = unsafe {
            unsafe_libopus::opus_encode(
                self.raw.as_ptr(),
                pcm.as_ptr(),
                frame_size as i32,
                packet.as_mut_ptr(),
                packet.len() as i32,
            )
        };
        if length < 0 {
            return Err(OpusError(length));
        }
        packet.truncate(length as usize);
        Ok(packet)
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: the state came from opus_encoder_create and is destroyed once.
        unsafe { unsafe_libopus::opus_encoder_destroy(self.raw.as_ptr()) }
    }
}

/// A mono Opus decoder to 16-bit PCM.
pub struct Decoder {
    raw: NonNull<unsafe_libopus::OpusDecoder>,
    /// The longest packet, 120 ms, in samples.
    max_frame: usize,
}

// SAFETY: as for the encoder.
unsafe impl Send for Decoder {}

impl Decoder {
    pub fn new(sample_rate: u32) -> Result<Decoder, OpusError> {
        let mut error = 0;
        // SAFETY: libopus checks the rate and channels and reports through `error`, a valid pointer.
        let raw = unsafe { unsafe_libopus::opus_decoder_create(sample_rate as i32, 1, &mut error) };
        let raw = created(raw, error).inspect_err(|_| {
            if !raw.is_null() {
                // SAFETY: a state libopus allocated and nothing else holds.
                unsafe { unsafe_libopus::opus_decoder_destroy(raw) };
            }
        })?;
        Ok(Decoder { raw, max_frame: sample_rate as usize * 120 / 1000 })
    }

    /// The samples of one packet; an empty packet is a lost one (libopus conceals it).
    pub fn decode(&mut self, packet: &[u8]) -> Result<Vec<i16>, OpusError> {
        let Ok(length) = i32::try_from(packet.len()) else {
            return Err(OpusError(unsafe_libopus::OPUS_INVALID_PACKET));
        };
        let mut pcm = vec![0i16; self.max_frame];
        // SAFETY: libopus reads at most `length` bytes of `packet` and writes at most max_frame samples into `pcm`,
        // which holds that many; the state is ours alone (&mut self).
        let samples = unsafe {
            unsafe_libopus::opus_decode(
                self.raw.as_ptr(),
                packet.as_ptr(),
                length,
                pcm.as_mut_ptr(),
                self.max_frame as i32,
                0,
            )
        };
        if samples < 0 {
            return Err(OpusError(samples));
        }
        pcm.truncate(samples as usize);
        Ok(pcm)
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: the state came from opus_decoder_create and is destroyed once.
        unsafe { unsafe_libopus::opus_decoder_destroy(self.raw.as_ptr()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(samples: usize) -> Vec<i16> {
        (0..samples).map(|i| ((i as f64 * 300.0 * std::f64::consts::TAU / 16000.0).sin() * 8000.0) as i16).collect()
    }

    #[test]
    fn encodes_and_decodes_twenty_milliseconds() {
        let mut encoder = Encoder::voice(16000, 24_000).unwrap();
        let packet = encoder.encode(&tone(320), 320).unwrap();
        assert!(!packet.is_empty() && packet.len() < 200, "{}", packet.len());
        let mut decoder = Decoder::new(16000).unwrap();
        assert_eq!(decoder.decode(&packet).unwrap().len(), 320);
        assert_eq!(decoder.decode(&[0x4b, 0x00]), Err(OpusError(-4)));
        assert!(encoder.encode(&tone(100), 320).is_err());
        assert!(Encoder::voice(44100, 24_000).is_err());
    }

    #[test]
    fn the_bitrate_is_set_and_the_lookahead_known() {
        let sound = tone(16000);
        let size = |bitrate| {
            let mut encoder = Encoder::voice(16000, bitrate).unwrap();
            sound.chunks(320).map(|frame| encoder.encode(frame, 320).unwrap().len()).sum::<usize>()
        };
        let (low, high) = (size(8_000), size(32_000));
        assert!(high > low * 2, "a second at 8 kbit/s: {low} bytes, at 32: {high}");
        // 2.5 ms of the encoder's own and 4 ms of delay compensation at 16 kHz.
        assert_eq!(Encoder::voice(16000, 24_000).unwrap().lookahead().unwrap(), 104);
    }
}
