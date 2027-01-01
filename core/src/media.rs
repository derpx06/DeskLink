//! What the screen and audio calls of a WebRTC peer are asked in, with no
//! mention of GStreamer, PipeWire or a portal: [`ScreenSource`] (where a
//! share's pictures come from), [`ScreenRequest`] (what the peer asked for),
//! [`AudioOutput`] and [`AudioSource`]. The `PeerBackend` of an OS takes these
//! and turns them into its own media graph (the webrtcbin backend turns a
//! [`ScreenSource`] into a PipeWire or X11 source at its boundary).
//!
//! Inputs: a peer's request body, the OS capture service's approved stream.
//! Outputs: plain values and an opaque stream handle.
//!
//! May depend on: `core::packet`, std.

use std::any::Any;

use super::packet::NetworkPacket;

/// Where a desktop share's frames come from.
pub enum ScreenSource {
    /// A stream the OS's capture service approved (the portal on Linux). The
    /// engine only carries it: `handle` is whatever the backend needs to open
    /// the stream (a file descriptor, a window id) and only the backend that
    /// made it can read it back.
    Approved {
        handle: Box<dyn Any + Send>,
        /// The OS's id of the stream (a PipeWire node).
        stream_id: u32,
        /// A stable serial of the stream where the OS has one.
        serial: Option<u64>,
        /// An extended display (F2): the pixel size pinned on the stream,
        /// which is what creates the virtual monitor at that size.
        virtual_size: Option<(i32, i32)>,
    },
    /// The whole screen, read by the backend itself with no approval flow
    /// (X11 root window on a desktop without a portal).
    WholeScreen,
}

impl ScreenSource {
    /// An approved stream with an opaque `handle`.
    pub fn approved(
        handle: impl Any + Send,
        stream_id: u32,
        serial: Option<u64>,
        virtual_size: Option<(i32, i32)>,
    ) -> Self {
        Self::Approved {
            handle: Box::new(handle),
            stream_id,
            serial,
            virtual_size,
        }
    }
}

/// The lowest, highest and default long side of a served picture (contract V1).
pub const MIN_DIMENSION: i64 = 640;
pub const MAX_DIMENSION: i64 = 2560;
/// The highest frame rate served.
pub const MAX_FPS: i64 = 60;

/// Parameters a peer asked for when requesting a screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRequest {
    pub max_dimension: i32,
    pub fps: i32,
    /// A second display (F2): the phone's view in pixels. `None` mirrors.
    pub extend: Option<(i32, i32)>,
}

impl ScreenRequest {
    /// What the desk serves when the phone asked nothing (older phones):
    /// 1280 px, 30 fps.
    pub const FALLBACK: Self = Self {
        max_dimension: 1280,
        fps: 30,
        extend: None,
    };

    /// The phone's `maxDimension` (its real landscape long side) and `fps`,
    /// each when given, clamped to what this desk serves (contract V1).
    pub fn from_parts(max_dimension: Option<i64>, fps: Option<i64>) -> Self {
        Self {
            max_dimension: max_dimension
                .unwrap_or(i64::from(Self::FALLBACK.max_dimension))
                .clamp(MIN_DIMENSION, MAX_DIMENSION) as i32,
            fps: fps
                .unwrap_or(i64::from(Self::FALLBACK.fps))
                .clamp(1, MAX_FPS) as i32,
            extend: None,
        }
    }

    /// What is served for a screen `width`×`height`: software VP8 cannot
    /// keep up with 60 fps much above 1920×1200, so a larger picture runs at
    /// 30. Judged by its pixels: a phone's long, narrow second screen
    /// (2293×1080) is no more work than that.
    pub fn served(self, width: i32, height: i32) -> Self {
        let (long, short) = (width.max(height).max(1), width.min(height).max(1));
        let served = i64::from(self.max_dimension.min(long));
        let pixels = served * served * i64::from(short) / i64::from(long);
        Self {
            max_dimension: self.max_dimension,
            fps: if pixels > 2_600_000 {
                self.fps.min(30)
            } else {
                self.fps
            },
            extend: self.extend,
        }
    }

    /// Reads a request body, clamping to what this desktop will actually serve.
    ///
    /// The values arrive from the paired device, so they are bounds-checked
    /// rather than trusted: an unclamped `fps` or dimension would size a real
    /// encoder pipeline from a remote number.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn from_body(packet: &NetworkPacket) -> Self {
        Self::from_parts(packet.get_i64("maxDimension"), packet.get_i64("fps"))
    }
}

impl Default for ScreenRequest {
    fn default() -> Self {
        Self::FALLBACK
    }
}

/// Where incoming audio goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioOutput {
    /// The default output (the phone's own sound).
    Speakers,
    /// A virtual input every app can pick ("DeskLink Microphone").
    Microphone,
}

/// What outgoing audio is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioSource {
    /// Everything this computer plays.
    System,
    /// This computer's default microphone.
    Mic,
}
