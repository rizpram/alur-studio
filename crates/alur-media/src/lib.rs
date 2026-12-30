//! Alur Studio media engine spike: ingest, proxy, decode/seek, audio sync,
//! export and objective verification. FFmpeg libraries are used through
//! dynamic linking; see docs/decisions/ADR-0001.

pub mod auto;
pub mod bench;
pub mod decode;
pub mod export;
pub mod fixture;
pub mod fx;
pub mod listen;
pub mod loudness;
pub mod lut;
pub mod probe;
pub mod proxy;
pub mod relink;
pub mod speech;
pub mod sync;
pub mod tools;
pub mod titles;
pub mod verify;
pub mod visuals;
pub mod whisper;
pub mod preview;
pub mod audio;
