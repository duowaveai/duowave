//! A meeting's sound as Ogg Opus files, one per track: about 11 MB an hour at 24 kbit/s, and a file every player and
//! browser opens. The container is written here rather than taken from a crate: it is small, and its pages are what
//! a checkpoint writes whole.
//!
//! - [`page`]: Ogg's pages and their CRC;
//! - [`opus`]: the codec, libopus in pure Rust;
//! - [`stream`]: one track's stream, made as the sound comes, and read back.

pub mod opus;
pub mod page;
pub mod stream;
