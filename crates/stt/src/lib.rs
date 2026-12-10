//! Speech-to-text engines for nalialia behind one [`Transcriber`] trait.
//!
//! Local engines (free, offline):
//! - [`whisper::WhisperLocal`]: whisper.cpp through `whisper-rs` (Metal on macOS).
//! - [`sherpa::SherpaParakeet`]: NVIDIA Parakeet-TDT v3 through sherpa-onnx.
//!
//! Which local engine ships is decided from the benchmark in
//! `docs/engine-comparison.md` (plan step 3).

pub mod sherpa;
pub mod wer;
pub mod whisper;

/// Speech languages nalialia supports. Interface languages are separate
/// (Ukrainian and English only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Uk,
    Ru,
    En,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::Uk, Lang::Ru, Lang::En];

    /// ISO 639-1 code, as Whisper and the test manifests use it.
    pub fn code(self) -> &'static str {
        match self {
            Lang::Uk => "uk",
            Lang::Ru => "ru",
            Lang::En => "en",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.code() == code)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LangMode {
    /// Detect among [`Lang::ALL`] only, then decode with that language.
    Auto,
    Fixed(Lang),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Transcript {
    pub text: String,
    /// The language the engine used or detected, when it reports one.
    pub lang: Option<Lang>,
}

#[derive(Debug, thiserror::Error)]
pub enum SttError {
    #[error("failed to load model: {0}")]
    Load(String),
    #[error("transcription failed: {0}")]
    Transcribe(String),
}

/// Input is mono `f32` PCM at [`SAMPLE_RATE`].
pub const SAMPLE_RATE: u32 = 16_000;

pub trait Transcriber {
    /// Short label for reports, e.g. "whisper large-v3-turbo-q5_0".
    fn name(&self) -> String;
    fn transcribe(&mut self, pcm: &[f32], mode: LangMode) -> Result<Transcript, SttError>;
}

/// Threads for CPU work: all cores, at least one.
pub(crate) fn threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lang_codes_round_trip() {
        for l in Lang::ALL {
            assert_eq!(Lang::from_code(l.code()), Some(l));
        }
        assert_eq!(Lang::from_code("de"), None);
    }
}
