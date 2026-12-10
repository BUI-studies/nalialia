//! Diarization benchmark for plan step 4.
//!
//!     cargo run --release -p nalialia-diarize --example der -- \
//!         testdata/ami/ES2004a.wav testdata/ami/ES2004a.rttm [--file-mode] [--model CAM] [--win 3]
//!
//! Compares, on a real meeting with a reference annotation:
//! - live: VAD segments -> embedding -> online clustering (what the user sees
//!   during the meeting), for each embedding model and threshold;
//! - end of session: the same embeddings re-clustered at once;
//! - file mode: sherpa-onnx's full pyannote pipeline.
//!
//! Prints a markdown table of DER (%) and the number of speakers found.

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, bail};
use nalialia_diarize::cluster::{OnlineClusterer, absorb_small, recluster};
use nalialia_diarize::der::der;
use nalialia_diarize::embed::Embedder;
use nalialia_diarize::offline::FileDiarizer;
use nalialia_diarize::vad::{Segmenter, Speech};
use nalialia_diarize::{SAMPLE_RATE, Turn, rttm};

const EMBEDDERS: [(&str, &str); 2] = [
    (
        "WeSpeaker ResNet34-LM",
        "wespeaker_en_voxceleb_resnet34_LM.onnx",
    ),
    (
        "3D-Speaker CAM++",
        "3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx",
    ),
];
const SIM_THRESHOLDS: [f32; 4] = [0.3, 0.4, 0.5, 0.6];
/// (window, hop) in seconds for speaker embeddings inside each VAD segment.
const WINDOWS: [(f64, f64); 2] = [(1.5, 0.75), (3.0, 1.5)];
/// Clusters with less speech than this are folded into the nearest speaker.
const MIN_SPEAKER_S: f64 = 10.0;
const FILE_THRESHOLDS: [f32; 3] = [0.5, 0.7, 0.9];

fn read_pcm(path: &Path) -> anyhow::Result<Vec<f32>> {
    let mut reader = hound::WavReader::open(path).with_context(|| path.display().to_string())?;
    let spec = reader.spec();
    if spec.sample_rate != SAMPLE_RATE || spec.channels != 1 {
        bail!("{}: expected 16 kHz mono", path.display());
    }
    Ok(match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => reader
            .samples::<i16>()
            .map(|s| s.map(|v| v as f32 / i16::MAX as f32))
            .collect::<Result<_, _>>()?,
    })
}

fn turns(segments: &[(f64, f64)], labels: &[usize]) -> Vec<Turn> {
    segments
        .iter()
        .zip(labels)
        .map(|(&(start, end), l)| Turn {
            start,
            end,
            speaker: format!("spk{l}"),
        })
        .collect()
}

/// "missed | false alarm | confusion" as percentages of reference speech.
fn parts(r: &nalialia_diarize::der::DerReport) -> String {
    let pct = |x: f64| x / r.total * 100.0;
    format!(
        "{:.1} | {:.1} | {:.1}",
        pct(r.missed),
        pct(r.false_alarm),
        pct(r.confusion)
    )
}

fn count(labels: &[usize]) -> usize {
    labels.iter().max().map_or(0, |m| m + 1)
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(wav), Some(rttm_path)) = (args.first(), args.get(1)) else {
        bail!("usage: der <audio.wav> <reference.rttm> [--file-mode]");
    };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let models = root.join("models");
    let pcm = read_pcm(Path::new(wav))?;
    let reference = rttm::parse(&std::fs::read_to_string(rttm_path)?);
    let ref_speakers = {
        let mut s: Vec<&str> = reference.iter().map(|t| t.speaker.as_str()).collect();
        s.sort();
        s.dedup();
        s.len()
    };
    let audio_s = pcm.len() as f64 / SAMPLE_RATE as f64;
    eprintln!("{wav}: {audio_s:.0}s, {ref_speakers} reference speakers");

    // VAD once, fed in 100 ms chunks as live capture would.
    let t = Instant::now();
    let mut seg = Segmenter::load(&models.join("silero_vad.onnx"), 0.5, 15.0)?;
    let mut speech: Vec<Speech> = Vec::new();
    for chunk in pcm.chunks(SAMPLE_RATE as usize / 10) {
        speech.extend(seg.push(chunk));
    }
    speech.extend(seg.finish());
    eprintln!(
        "VAD: {} segments in {:.1}s",
        speech.len(),
        t.elapsed().as_secs_f64()
    );

    println!(
        "| Mode | Model | Threshold | DER % | Missed % | False alarm % | Confusion % | Speakers found (true {ref_speakers}) | Embedding time |"
    );
    println!("|---|---|---|---|---|---|---|---|---|");

    let file_mode = args.iter().any(|a| a == "--file-mode");
    // Optional filters: --model <substring> and --win <seconds>.
    let flag = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let model_filter = flag("--model");
    let win_filter: Option<f64> = flag("--win").and_then(|w| w.parse().ok());
    for (name, file) in EMBEDDERS {
        if model_filter
            .as_ref()
            .is_some_and(|m| !name.contains(m.as_str()))
        {
            continue;
        }
        let path = models.join(file);
        if !path.exists() {
            eprintln!("skipping {name}: {} missing", path.display());
            continue;
        }
        let embedder = Embedder::load(&path)?;
        for (win, hop) in WINDOWS {
            if win_filter.is_some_and(|w| (w - win).abs() > 1e-9) {
                continue;
            }
            // Window embeddings once per (model, window); clustering is cheap.
            let t = Instant::now();
            let mut spans: Vec<(f64, f64)> = Vec::new();
            let mut embeddings: Vec<Vec<f32>> = Vec::new();
            for s in &speech {
                for (a, b, e) in embedder.embed_windows(&s.samples, win, hop) {
                    spans.push((s.start_s() + a, s.start_s() + b));
                    embeddings.push(e);
                }
            }
            let embed_s = t.elapsed().as_secs_f64();
            let weights: Vec<f64> = spans.iter().map(|(a, b)| b - a).collect();
            eprintln!(
                "{name} {win}s windows: {} in {embed_s:.1}s",
                embeddings.len()
            );
            let label = format!("{name}, {win}s windows");

            for th in SIM_THRESHOLDS {
                let mut online = OnlineClusterer::new(th);
                let live: Vec<usize> = embeddings.iter().map(|e| online.assign(e)).collect();
                let rep = der(&reference, &turns(&spans, &live));
                println!(
                    "| live | {label} | {th} | {:.1} | {} | {} | {embed_s:.0}s |",
                    rep.der(),
                    parts(&rep),
                    count(&live)
                );
            }
            for th in SIM_THRESHOLDS {
                let labels = recluster(&embeddings, th);
                let rep = der(&reference, &turns(&spans, &labels));
                println!(
                    "| end of session | {label} | {th} | {:.1} | {} | {} | |",
                    rep.der(),
                    parts(&rep),
                    count(&labels)
                );
                let cleaned = absorb_small(&labels, &embeddings, &weights, MIN_SPEAKER_S);
                let rep = der(&reference, &turns(&spans, &cleaned));
                println!(
                    "| end of session + cleanup | {label} | {th} | {:.1} | {} | {} | |",
                    rep.der(),
                    parts(&rep),
                    count(&cleaned)
                );
            }
        }

        // sherpa-onnx's full pyannote pipeline: ~6 min per run on this
        // meeting and worse in the first test, so only on request.
        if file_mode {
            for th in FILE_THRESHOLDS {
                let t = Instant::now();
                let fd = FileDiarizer::load(
                    &models.join("sherpa-onnx-pyannote-segmentation-3-0/model.onnx"),
                    &path,
                    th,
                )?;
                let hyp = fd.process(&pcm)?;
                let mut found: Vec<&str> = hyp.iter().map(|t| t.speaker.as_str()).collect();
                found.sort();
                found.dedup();
                let rep = der(&reference, &hyp);
                println!(
                    "| file (pyannote) | {name} | {th} | {:.1} | {} | {} | {:.0}s |",
                    rep.der(),
                    parts(&rep),
                    found.len(),
                    t.elapsed().as_secs_f64()
                );
            }
        }
    }
    println!();
    println!(
        "Audio: {audio_s:.0}s, {} VAD segments. Live and end-of-session share the same \
         window embeddings; cleanup folds speakers with under {MIN_SPEAKER_S}s of speech into the \
         nearest one. Overlapping speech is not split, so it counts as missed.",
        speech.len()
    );
    Ok(())
}
