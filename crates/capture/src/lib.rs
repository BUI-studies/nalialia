//! Live audio capture for nalialia.
//!
//! Two independent mono streams:
//! - [`start_mic`]: the user's microphone (cpal, every OS).
//! - [`start_system`]: everything the computer plays, i.e. the other meeting
//!   participants (macOS 14.2+ Core Audio process tap, Windows WASAPI loopback,
//!   Linux PulseAudio/PipeWire monitor source).
//!
//! Keeping the streams separate lets the app label the microphone track as
//! "me" without any speaker recognition. Dropping the returned [`Capture`]
//! stops the stream and releases OS resources.

mod cpal_stream;
mod mix;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

pub use mix::{downmix_interleaved, rms};

/// Receives mono `f32` samples in `[-1, 1]` at [`Capture::sample_rate`].
/// Called on an audio thread: keep it short and never block.
pub type Sink = Box<dyn FnMut(&[f32]) + Send + 'static>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Microphone,
    System,
}

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("no {0:?} device available")]
    NoDevice(Source),
    #[error("system audio capture needs macOS 14.2 or newer")]
    UnsupportedOs,
    #[error("{0}")]
    Backend(String),
}

/// A running capture. Drop it to stop.
pub trait Capture: Send {
    fn source(&self) -> Source;
    fn sample_rate(&self) -> u32;
}

/// Starts capturing the default microphone.
pub fn start_mic(sink: Sink) -> Result<Box<dyn Capture>, CaptureError> {
    cpal_stream::start(Source::Microphone, sink)
}

/// Starts capturing everything the computer plays through its default output.
pub fn start_system(sink: Sink) -> Result<Box<dyn Capture>, CaptureError> {
    #[cfg(target_os = "macos")]
    {
        macos::start(sink)
    }
    #[cfg(target_os = "windows")]
    {
        // cpal opens an output device as an input in WASAPI loopback mode.
        cpal_stream::start(Source::System, sink)
    }
    #[cfg(target_os = "linux")]
    {
        linux::start(sink)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = sink;
        Err(CaptureError::UnsupportedOs)
    }
}
