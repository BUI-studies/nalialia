//! Engine comparison for plan step 3. One engine per process, so peak memory
//! is measured cleanly. Appends one JSON line to the output file.
//!
//!     cargo run --release -p nalialia-stt --example bench -- \
//!         whisper models/ggml-large-v3-turbo-q5_0.bin
//!     cargo run --release -p nalialia-stt --example bench -- \
//!         parakeet models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8
//!
//! Reads testdata/manifest.jsonl and testdata/mixed.{wav,json} (made by
//! scripts/fetch_testdata.py). Every clip runs in auto-language mode, as in the
//! app. Output: target/bench/results.jsonl.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, bail};
use nalialia_stt::sherpa::SherpaParakeet;
use nalialia_stt::whisper::WhisperLocal;
use nalialia_stt::{Lang, LangMode, SAMPLE_RATE, Transcriber, wer};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
struct Clip {
    path: String,
    lang: Lang,
    #[serde(rename = "ref")]
    reference: String,
}

#[derive(Deserialize)]
struct MixedSegment {
    start: f64,
    end: f64,
    lang: Lang,
    text: String,
}

#[derive(Default)]
struct LangStats {
    edits: usize,
    words: usize,
    clips: usize,
    lang_correct: usize,
    lang_reported: usize,
    examples: Vec<serde_json::Value>,
}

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

fn size_on_disk(path: &Path) -> u64 {
    if path.is_dir() {
        fs::read_dir(path)
            .map(|entries| entries.flatten().map(|e| size_on_disk(&e.path())).sum())
            .unwrap_or(0)
    } else {
        fs::metadata(path).map(|m| m.len()).unwrap_or(0)
    }
}

#[cfg(unix)]
fn peak_rss_mb() -> f64 {
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) };
    // ru_maxrss is bytes on macOS, kilobytes on Linux.
    let bytes = if cfg!(target_os = "macos") {
        usage.ru_maxrss as f64
    } else {
        usage.ru_maxrss as f64 * 1024.0
    };
    bytes / 1_048_576.0
}

/// Not measured on Windows; the benchmark is run on macOS and Linux.
#[cfg(not(unix))]
fn peak_rss_mb() -> f64 {
    0.0
}

/// One line per clip in target/bench/progress.log, so a long run can be
/// followed with `tail -f target/bench/progress.log`.
fn progress(root: &Path, line: &str) {
    let dir = root.join("target/bench");
    let _ = fs::create_dir_all(&dir);
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("progress.log"))
    {
        let _ = writeln!(f, "{line}");
    }
}

fn wer_pct(edits: usize, words: usize) -> f64 {
    if words == 0 {
        0.0
    } else {
        (edits as f64 / words as f64 * 1000.0).round() / 10.0
    }
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [kind, model] = args.as_slice() else {
        bail!("usage: bench <whisper|parakeet> <model path>");
    };
    let model = PathBuf::from(model);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");

    let load_start = Instant::now();
    let mut engine: Box<dyn Transcriber> = match kind.as_str() {
        "whisper" => Box::new(WhisperLocal::load(&model)?),
        "parakeet" => Box::new(SherpaParakeet::load(&model)?),
        other => bail!("unknown engine {other}"),
    };
    let load_s = load_start.elapsed().as_secs_f64();
    eprintln!("{} loaded in {load_s:.1}s", engine.name());
    progress(&root, &format!("{} loaded in {load_s:.1}s", engine.name()));

    let manifest = fs::read_to_string(root.join("testdata/manifest.jsonl"))
        .context("run scripts/fetch_testdata.py first")?;
    let clips: Vec<Clip> = manifest
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;

    // Warm-up (GPU kernels, caches); not counted.
    let first = read_pcm(&root.join(&clips[0].path))?;
    engine.transcribe(&first, LangMode::Auto)?;

    let mut stats: BTreeMap<&'static str, LangStats> = BTreeMap::new();
    let (mut audio_s, mut proc_s) = (0.0f64, 0.0f64);
    for (i, clip) in clips.iter().enumerate() {
        let pcm = read_pcm(&root.join(&clip.path))?;
        let t = Instant::now();
        let out = engine.transcribe(&pcm, LangMode::Auto)?;
        proc_s += t.elapsed().as_secs_f64();
        audio_s += pcm.len() as f64 / SAMPLE_RATE as f64;

        let (edits, words) = wer::score(&clip.reference, &out.text, clip.lang);
        let s = stats.entry(clip.lang.code()).or_default();
        s.edits += edits;
        s.words += words;
        s.clips += 1;
        if let Some(l) = out.lang {
            s.lang_reported += 1;
            s.lang_correct += usize::from(l == clip.lang);
        }
        if s.examples.len() < 3 {
            s.examples
                .push(json!({ "ref": clip.reference, "hyp": out.text }));
        }
        eprint!("\r  clip {}/{}", i + 1, clips.len());
        progress(
            &root,
            &format!("{}: clip {}/{}", engine.name(), i + 1, clips.len()),
        );
    }
    eprintln!();

    // Mixed-language clip: per reference segment (as the app's VAD would cut
    // it) and as one long input (no segmentation).
    let mixed = read_pcm(&root.join("testdata/mixed.wav"))?;
    let segments: Vec<MixedSegment> =
        serde_json::from_str(&fs::read_to_string(root.join("testdata/mixed.json"))?)?;
    let (mut seg_edits, mut seg_words, mut seg_lang_ok) = (0, 0, 0);
    for seg in &segments {
        let a = (seg.start * SAMPLE_RATE as f64) as usize;
        let b = ((seg.end * SAMPLE_RATE as f64) as usize).min(mixed.len());
        let out = engine.transcribe(&mixed[a..b], LangMode::Auto)?;
        let (e, w) = wer::score(&seg.text, &out.text, seg.lang);
        seg_edits += e;
        seg_words += w;
        seg_lang_ok += usize::from(out.lang == Some(seg.lang));
    }
    let whole = engine.transcribe(&mixed, LangMode::Auto)?;
    // Score the single pass word by word against the concatenated reference;
    // normalization is language-neutral apart from ё, so use uk rules.
    let joined: String = segments
        .iter()
        .map(|s| s.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let (whole_edits, whole_words) = wer::score(&joined, &whole.text, Lang::Uk);

    let per_lang: serde_json::Map<String, serde_json::Value> = stats
        .iter()
        .map(|(lang, s)| {
            (
                lang.to_string(),
                json!({
                    "wer": wer_pct(s.edits, s.words),
                    "clips": s.clips,
                    "words": s.words,
                    "lang_accuracy": if s.lang_reported > 0 {
                        Some(wer_pct(s.lang_correct, s.lang_reported))
                    } else {
                        None
                    },
                    "examples": s.examples,
                }),
            )
        })
        .collect();

    let result = json!({
        "engine": engine.name(),
        "machine": format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        "model_mb": (size_on_disk(&model) as f64 / 1_048_576.0).round(),
        "load_s": (load_s * 10.0).round() / 10.0,
        "per_lang": per_lang,
        "mixed_segments_wer": wer_pct(seg_edits, seg_words),
        "mixed_segments_lang_ok": format!("{seg_lang_ok}/{}", segments.len()),
        "mixed_whole_wer": wer_pct(whole_edits, whole_words),
        "mixed_whole_hyp": whole.text,
        "audio_s": audio_s.round(),
        "proc_s": (proc_s * 10.0).round() / 10.0,
        "rtf": (proc_s / audio_s * 1000.0).round() / 1000.0,
        "peak_rss_mb": peak_rss_mb().round(),
    });

    let out_dir = root.join("target/bench");
    fs::create_dir_all(&out_dir)?;
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(out_dir.join("results.jsonl"))?;
    writeln!(f, "{result}")?;
    progress(&root, &format!("{}: done", engine.name()));
    println!(
        "{}: WER uk {} / ru {} / en {} | mixed {} (whole {}) | RTF {} | {} MB RAM",
        result["engine"],
        result["per_lang"]["uk"]["wer"],
        result["per_lang"]["ru"]["wer"],
        result["per_lang"]["en"]["wer"],
        result["mixed_segments_wer"],
        result["mixed_whole_wer"],
        result["rtf"],
        result["peak_rss_mb"]
    );
    Ok(())
}
