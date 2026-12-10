//! Voice embeddings through a sherpa-onnx speaker-embedding model.

use std::path::Path;

use sherpa_onnx::{SpeakerEmbeddingExtractor, SpeakerEmbeddingExtractorConfig};

use crate::{DiarizeError, SAMPLE_RATE, path_arg, threads};

pub struct Embedder {
    extractor: SpeakerEmbeddingExtractor,
}

impl Embedder {
    pub fn load(model: &Path) -> Result<Self, DiarizeError> {
        let config = SpeakerEmbeddingExtractorConfig {
            model: path_arg(model)?,
            num_threads: threads(),
            ..Default::default()
        };
        let extractor = SpeakerEmbeddingExtractor::create(&config).ok_or_else(|| {
            DiarizeError::Load(format!("sherpa-onnx rejected {}", model.display()))
        })?;
        Ok(Self { extractor })
    }

    /// Embeddings of overlapping windows across a speech segment, so one
    /// segment can hold several speakers. Each item is the part of the
    /// segment it speaks for, in seconds from the segment start:
    /// windows are `win_s` long every `hop_s`, and each one stands for the
    /// `hop_s` around its centre (the first and last reach the segment edges).
    pub fn embed_windows(&self, pcm: &[f32], win_s: f64, hop_s: f64) -> Vec<(f64, f64, Vec<f32>)> {
        let sr = SAMPLE_RATE as f64;
        let len_s = pcm.len() as f64 / sr;
        if len_s <= win_s {
            return self
                .embed(pcm)
                .map(|e| vec![(0.0, len_s, e)])
                .unwrap_or_default();
        }
        let mut starts = Vec::new();
        let mut t = 0.0;
        while t + win_s < len_s {
            starts.push(t);
            t += hop_s;
        }
        starts.push(len_s - win_s); // last window flush with the end
        let n = starts.len();
        let mut out = Vec::with_capacity(n);
        for (i, &st) in starts.iter().enumerate() {
            let a = (st * sr) as usize;
            let b = (((st + win_s) * sr) as usize).min(pcm.len());
            let Some(e) = self.embed(&pcm[a..b]) else {
                continue;
            };
            let centre = st + win_s / 2.0;
            let from = if i == 0 { 0.0 } else { centre - hop_s / 2.0 };
            let to = if i + 1 == n {
                len_s
            } else {
                centre + hop_s / 2.0
            };
            out.push((from.max(0.0), to.min(len_s), e));
        }
        out
    }

    /// L2-normalized embedding of a mono 16 kHz segment, or `None` if the
    /// segment is too short for the model.
    pub fn embed(&self, pcm: &[f32]) -> Option<Vec<f32>> {
        let stream = self.extractor.create_stream()?;
        stream.accept_waveform(SAMPLE_RATE as i32, pcm);
        stream.input_finished();
        if !self.extractor.is_ready(&stream) {
            return None;
        }
        let mut e = self.extractor.compute(&stream)?;
        let norm = e.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norm > 0.0 {
            e.iter_mut().for_each(|x| *x /= norm);
        }
        Some(e)
    }
}
