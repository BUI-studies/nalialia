//! File diarization through sherpa-onnx's pyannote pipeline (segmentation,
//! embeddings, clustering over the whole recording).

use std::path::Path;

use sherpa_onnx::{
    FastClusteringConfig, OfflineSpeakerDiarization, OfflineSpeakerDiarizationConfig,
    OfflineSpeakerSegmentationModelConfig, OfflineSpeakerSegmentationPyannoteModelConfig,
    SpeakerEmbeddingExtractorConfig,
};

use crate::{DiarizeError, Turn, path_arg, threads};

pub struct FileDiarizer {
    inner: OfflineSpeakerDiarization,
}

impl FileDiarizer {
    /// `threshold` is the clustering distance threshold: smaller values give
    /// more speakers.
    pub fn load(
        segmentation: &Path,
        embedding: &Path,
        threshold: f32,
    ) -> Result<Self, DiarizeError> {
        let config = OfflineSpeakerDiarizationConfig {
            segmentation: OfflineSpeakerSegmentationModelConfig {
                pyannote: OfflineSpeakerSegmentationPyannoteModelConfig {
                    model: path_arg(segmentation)?,
                    ..Default::default()
                },
                num_threads: threads(),
                ..Default::default()
            },
            embedding: SpeakerEmbeddingExtractorConfig {
                model: path_arg(embedding)?,
                num_threads: threads(),
                ..Default::default()
            },
            clustering: FastClusteringConfig {
                num_clusters: -1,
                threshold,
                ..Default::default()
            },
            min_duration_on: 0.3,
            min_duration_off: 0.5,
        };
        let inner = OfflineSpeakerDiarization::create(&config).ok_or_else(|| {
            DiarizeError::Load("sherpa-onnx rejected the diarization models".into())
        })?;
        Ok(Self { inner })
    }

    pub fn process(&self, pcm: &[f32]) -> Result<Vec<Turn>, DiarizeError> {
        let result = self
            .inner
            .process(pcm)
            .ok_or_else(|| DiarizeError::Process("diarization failed".into()))?;
        Ok(result
            .sort_by_start_time()
            .into_iter()
            .map(|s| Turn {
                start: s.start as f64,
                end: s.end as f64,
                speaker: format!("spk{}", s.speaker),
            })
            .collect())
    }
}
