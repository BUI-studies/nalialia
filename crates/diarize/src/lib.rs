//! Speaker diarization for nalialia: who spoke when, with generic labels
//! ("Speaker 1", "Speaker 2") that the user can rename.
//!
//! - Live: [`vad::Segmenter`] cuts speech at pauses, [`embed::Embedder`] turns
//!   each segment into a voice embedding, and [`cluster::OnlineClusterer`]
//!   assigns it to a known or new speaker as soon as it arrives.
//! - End of session: [`cluster::recluster`] regroups all of the session's
//!   embeddings at once, which is more accurate than the live pass. The
//!   embeddings are then discarded; voice embeddings are biometric data and
//!   are never stored (decision DA-3).
//! - Files: [`offline::FileDiarizer`] runs sherpa-onnx's full pyannote pipeline.
//!
//! The microphone track never goes through clustering: it is always "me".
//! [`der`] measures quality (diarization error rate).

pub mod cluster;
pub mod der;
pub mod embed;
pub mod offline;
pub mod rttm;
pub mod vad;

/// A stretch of audio attributed to one speaker, in seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    pub start: f64,
    pub end: f64,
    pub speaker: String,
}

#[derive(Debug, thiserror::Error)]
pub enum DiarizeError {
    #[error("failed to load model: {0}")]
    Load(String),
    #[error("{0}")]
    Process(String),
}

pub const SAMPLE_RATE: u32 = 16_000;

pub(crate) fn threads() -> i32 {
    std::thread::available_parallelism()
        .map(|n| n.get() as i32)
        .unwrap_or(4)
}

pub(crate) fn path_arg(path: &std::path::Path) -> Result<Option<String>, DiarizeError> {
    if path.exists() {
        Ok(Some(path.to_string_lossy().into_owned()))
    } else {
        Err(DiarizeError::Load(format!("missing {}", path.display())))
    }
}
