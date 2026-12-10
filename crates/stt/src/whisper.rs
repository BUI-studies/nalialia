//! whisper.cpp engine.
//!
//! In [`LangMode::Auto`] the language is detected on this segment only and
//! restricted to uk/ru/en, then the segment is decoded with that language
//! forced. Whisper's own auto mode tends to translate or transliterate when a
//! meeting switches languages; detecting per segment avoids that.

use std::path::Path;

use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState,
    get_lang_id,
};

use crate::{Lang, LangMode, SttError, Transcriber, Transcript, threads};

pub struct WhisperLocal {
    name: String,
    // `state` borrows nothing from `ctx` in whisper-rs 0.16 but must not
    // outlive it, so keep both and drop state first (field order).
    state: WhisperState,
    _ctx: WhisperContext,
}

impl WhisperLocal {
    pub fn load(model: &Path) -> Result<Self, SttError> {
        whisper_rs::install_logging_hooks();
        let ctx = WhisperContext::new_with_params(model, WhisperContextParameters::default())
            .map_err(|e| SttError::Load(format!("{}: {e}", model.display())))?;
        let state = ctx
            .create_state()
            .map_err(|e| SttError::Load(e.to_string()))?;
        let stem = model
            .file_stem()
            .map(|s| s.to_string_lossy().trim_start_matches("ggml-").to_string())
            .unwrap_or_default();
        Ok(Self {
            name: format!("whisper {stem}"),
            state,
            _ctx: ctx,
        })
    }

    /// Most likely language among uk/ru/en for this audio.
    fn detect(&mut self, pcm: &[f32]) -> Result<Lang, SttError> {
        self.state
            .pcm_to_mel(pcm, threads())
            .map_err(|e| SttError::Transcribe(format!("mel: {e}")))?;
        let (_, probs) = self
            .state
            .lang_detect(0, threads())
            .map_err(|e| SttError::Transcribe(format!("language detection: {e}")))?;
        let prob = |l: Lang| {
            get_lang_id(l.code())
                .and_then(|id| probs.get(id as usize).copied())
                .unwrap_or(0.0)
        };
        Ok(Lang::ALL
            .into_iter()
            .max_by(|a, b| prob(*a).total_cmp(&prob(*b)))
            .unwrap_or(Lang::Uk))
    }
}

impl Transcriber for WhisperLocal {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn transcribe(&mut self, pcm: &[f32], mode: LangMode) -> Result<Transcript, SttError> {
        let lang = match mode {
            LangMode::Fixed(l) => l,
            LangMode::Auto => self.detect(pcm)?,
        };

        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_language(Some(lang.code()));
        params.set_n_threads(threads() as i32);
        params.set_no_context(true);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_special(false);
        params.set_print_timestamps(false);

        self.state
            .full(params, pcm)
            .map_err(|e| SttError::Transcribe(e.to_string()))?;

        let mut text = String::new();
        for i in 0..self.state.full_n_segments() {
            if let Some(segment) = self.state.get_segment(i) {
                let piece = segment
                    .to_str_lossy()
                    .map_err(|e| SttError::Transcribe(e.to_string()))?;
                text.push_str(&piece);
            }
        }
        Ok(Transcript {
            text: text.trim().to_string(),
            lang: Some(lang),
        })
    }
}
