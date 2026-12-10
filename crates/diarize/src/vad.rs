//! Speech segmentation with Silero VAD (sherpa-onnx). Feed audio as it
//! arrives; finished speech segments come out when a pause is detected.
//! The same segments feed speech-to-text and speaker clustering.

use std::path::Path;

use sherpa_onnx::{SileroVadModelConfig, VadModelConfig, VoiceActivityDetector};

use crate::{DiarizeError, SAMPLE_RATE, path_arg};

/// A finished speech segment. `start` is in samples from the stream start.
#[derive(Debug, Clone)]
pub struct Speech {
    pub start: u64,
    pub samples: Vec<f32>,
}

impl Speech {
    pub fn start_s(&self) -> f64 {
        self.start as f64 / SAMPLE_RATE as f64
    }
    pub fn end_s(&self) -> f64 {
        (self.start + self.samples.len() as u64) as f64 / SAMPLE_RATE as f64
    }
}

pub struct Segmenter {
    vad: VoiceActivityDetector,
    window: usize,
    pending: Vec<f32>,
}

impl Segmenter {
    /// `max_speech_s` caps segment length so live text keeps flowing during
    /// long monologues.
    pub fn load(model: &Path, min_silence_s: f32, max_speech_s: f32) -> Result<Self, DiarizeError> {
        let window = 512;
        let config = VadModelConfig {
            silero_vad: SileroVadModelConfig {
                model: path_arg(model)?,
                threshold: 0.5,
                min_silence_duration: min_silence_s,
                min_speech_duration: 0.25,
                window_size: window as i32,
                max_speech_duration: max_speech_s,
            },
            sample_rate: SAMPLE_RATE as i32,
            num_threads: 1,
            ..Default::default()
        };
        let vad = VoiceActivityDetector::create(&config, 60.0).ok_or_else(|| {
            DiarizeError::Load(format!("sherpa-onnx rejected {}", model.display()))
        })?;
        Ok(Self {
            vad,
            window,
            pending: Vec::new(),
        })
    }

    /// Feeds audio; returns any segments that finished.
    pub fn push(&mut self, pcm: &[f32]) -> Vec<Speech> {
        self.pending.extend_from_slice(pcm);
        let whole = self.pending.len() / self.window * self.window;
        for chunk in self.pending[..whole].chunks_exact(self.window) {
            self.vad.accept_waveform(chunk);
        }
        self.pending.drain(..whole);
        self.drain()
    }

    /// Ends the stream and returns the last open segment, if any.
    pub fn finish(&mut self) -> Vec<Speech> {
        self.vad.flush();
        self.drain()
    }

    fn drain(&mut self) -> Vec<Speech> {
        let mut out = Vec::new();
        while !self.vad.is_empty() {
            if let Some(seg) = self.vad.front() {
                out.push(Speech {
                    start: seg.start().max(0) as u64,
                    samples: seg.samples().to_vec(),
                });
            }
            self.vad.pop();
        }
        out
    }
}
