//! Bounded streaming pure-Rust container demuxers (`#![forbid(unsafe_code)]`).
//!
//! Currently implements:
//! - [`isobmff::IsobmffDemuxer`]: ISO-BMFF / fMP4 / DASH (including dual-track split DASH with
//!   `source_id` isolation, `sidx` byte-range seek hints, negative `trun` v1 composition offsets,
//!   edit-list priming) AND progressive MP4 (`stbl` + tail-`moov` range requests).
//! - [`flv::FlvDemuxer`]: Classic FLV (H.264/AAC/MP3) and Enhanced FLV / E-RTMP (HEVC `hvc1`,
//!   AV1 `av01`, Opus, FLAC).

pub mod flv;
pub mod isobmff;

use crate::media::{EncodedPacket, TrackDescriptor};
use crate::{CodecError, MediaTime, SeekMode};

/// Container format identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContainerFormat {
    /// ISO Base Media File Format (MP4, fMP4, DASH segments).
    Isobmff,
    /// Flash Video / Enhanced FLV (E-RTMP).
    Flv,
}

/// Outcome of pushing raw container bytes into a bounded [`Demuxer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DemuxInputOutcome {
    /// All supplied bytes were accepted into the demuxer buffer.
    Consumed {
        /// Number of bytes accepted.
        bytes: usize,
    },
    /// Only a prefix of the supplied slice fit before hitting the buffer ceiling; caller must
    /// retain `&input[bytes..]` and retry after polling events.
    Partial {
        /// Number of bytes accepted from the front of the slice.
        bytes: usize,
    },
    /// Demuxer buffer is currently full; zero bytes were consumed.
    Backpressure,
}

/// Event emitted by [`Demuxer::poll_event`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DemuxEvent {
    /// New or updated elementary track configuration discovered in container headers.
    TrackDiscovered(TrackDescriptor),
    /// Compressed elementary stream packet in decode order (`dts`) with accurate `pts`.
    Packet(EncodedPacket),
    /// Demuxer needs more input bytes before emitting the next event.
    NeedMoreData,
    /// Container requires an explicit byte-range fetch (e.g. tail-`moov` MP4 or DASH `sidx` seek).
    SeekRangeRequired {
        /// Source stream ID.
        source_id: u32,
        /// Absolute file byte offset.
        offset: u64,
        /// Optional byte length (`None` = until EOF).
        len: Option<u64>,
    },
    /// Stream epoch discontinuity marker.
    Discontinuity {
        /// New active stream epoch.
        stream_epoch: u64,
    },
    /// Clean end-of-stream reached.
    EndOfStream,
}

/// Bounded streaming container demuxer trait.
pub trait Demuxer {
    /// Appends raw container bytes into the demuxer's bounded input buffer.
    fn push_bytes(&mut self, bytes: &[u8]) -> Result<DemuxInputOutcome, CodecError>;

    /// Signals that no more bytes will arrive for the current stream/range.
    fn signal_eof(&mut self);

    /// Advances parsing and returns the next [`DemuxEvent`], or `Ok(None)` when idle/waiting.
    fn poll_event(&mut self) -> Result<Option<DemuxEvent>, CodecError>;

    /// Computes a byte-range seek hint `(offset, Option<len>)` for `target` if the container index
    /// (`sidx` or `stbl`) is available.
    fn seek_hint(
        &mut self,
        target: MediaTime,
        mode: SeekMode,
    ) -> Result<Option<(u64, Option<u64>)>, CodecError>;

    /// Resets transient streaming state for a seek or stream discontinuity, bumping `stream_epoch`.
    fn reset(&mut self, new_stream_epoch: u64);

    /// Returns all currently discovered elementary tracks.
    fn tracks(&self) -> &[TrackDescriptor];

    /// Returns the number of bytes currently held in the demuxer's internal input buffer.
    fn buffered_bytes(&self) -> usize;
}
