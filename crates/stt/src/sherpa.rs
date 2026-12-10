//! NVIDIA Parakeet-TDT 0.6B v3 (25 European languages, CC-BY-4.0) through
//! sherpa-onnx. The model picks the language itself, so [`LangMode`] is
//! ignored and the reported language is whatever sherpa returns.

use std::path::Path;

use sherpa_onnx::{
    OfflineModelConfig, OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig,
};

use crate::{Lang, LangMode, SAMPLE_RATE, SttError, Transcriber, Transcript, threads};

pub struct SherpaParakeet {
    name: String,
    recognizer: OfflineRecognizer,
}

impl SherpaParakeet {
    /// `dir` is the unpacked `sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8` folder.
    pub fn load(dir: &Path) -> Result<Self, SttError> {
        let file = |name: &str| {
            let p = dir.join(name);
            if p.exists() {
                Ok(Some(p.to_string_lossy().into_owned()))
            } else {
                Err(SttError::Load(format!("missing {}", p.display())))
            }
        };
        let config = OfflineRecognizerConfig {
            model_config: OfflineModelConfig {
                transducer: OfflineTransducerModelConfig {
                    encoder: file("encoder.int8.onnx")?,
                    decoder: file("decoder.int8.onnx")?,
                    joiner: file("joiner.int8.onnx")?,
                },
                tokens: file("tokens.txt")?,
                model_type: Some("nemo_transducer".into()),
                num_threads: threads() as i32,
                ..Default::default()
            },
            decoding_method: Some("greedy_search".into()),
            ..Default::default()
        };
        let recognizer = OfflineRecognizer::create(&config)
            .ok_or_else(|| SttError::Load(format!("sherpa-onnx rejected {}", dir.display())))?;
        Ok(Self {
            name: "sherpa parakeet-tdt-0.6b-v3-int8".into(),
            recognizer,
        })
    }
}

impl Transcriber for SherpaParakeet {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn transcribe(&mut self, pcm: &[f32], _mode: LangMode) -> Result<Transcript, SttError> {
        let stream = self.recognizer.create_stream();
        stream.accept_waveform(SAMPLE_RATE as i32, pcm);
        self.recognizer.decode(&stream);
        let result = stream
            .get_result()
            .ok_or_else(|| SttError::Transcribe("no result".into()))?;
        Ok(Transcript {
            text: result.text.trim().to_string(),
            lang: Lang::from_code(
                result
                    .lang
                    .trim_matches(|c| c == '<' || c == '>' || c == '|'),
            ),
        })
    }
}
