//! Spike: record the microphone and the system audio into two WAV files.
//!
//!     cargo run -p nalialia-capture --example record -- 15 [output-dir]
//!
//! Records for N seconds (default 10) into `mic.wav` and `system.wav` in the
//! output directory (default: current directory), then prints each track's level. A system track at
//! exactly 0.0 usually means the OS permission was denied.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nalialia_capture::{Capture, Sink, rms, start_mic, start_system};

type Samples = Arc<Mutex<Vec<f32>>>;

fn collector() -> (Sink, Samples) {
    let samples: Samples = Arc::default();
    let target = samples.clone();
    let sink: Sink = Box::new(move |block: &[f32]| {
        if let Ok(mut s) = target.try_lock() {
            s.extend_from_slice(block);
        }
    });
    (sink, samples)
}

fn write_wav(path: &str, rate: u32, samples: &[f32]) -> anyhow::Result<()> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec)?;
    for s in samples {
        writer.write_sample(*s)?;
    }
    writer.finalize()?;
    Ok(())
}

fn report(
    name: &str,
    capture: &dyn Capture,
    samples: &Samples,
    path: &str,
    wall_seconds: f32,
) -> anyhow::Result<()> {
    let data = samples.lock().unwrap();
    let rate = capture.sample_rate();
    write_wav(path, rate, &data)?;
    let seconds = data.len() as f32 / rate as f32;
    println!(
        "{name:<7} {seconds:>6.1}s at {rate} Hz, level (RMS) {:.4} -> {path}",
        rms(&data)
    );
    // A wrong sample rate shows up as a duration that doesn't match the clock.
    if (seconds - wall_seconds).abs() > wall_seconds * 0.1 {
        println!(
            "  WARNING: {name} captured {seconds:.1}s in {wall_seconds:.1}s of real time; \
             the real rate is about {:.0} Hz",
            data.len() as f32 / wall_seconds
        );
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let seconds: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(10);

    let (mic_sink, mic_samples) = collector();
    let (sys_sink, sys_samples) = collector();

    let mic = start_mic(mic_sink).map_err(|e| anyhow::anyhow!("microphone: {e}"))?;
    let system = start_system(sys_sink).map_err(|e| anyhow::anyhow!("system audio: {e}"))?;

    println!("Recording {seconds}s: speak, and play something (a call, a video)...");
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(seconds) {
        std::thread::sleep(Duration::from_millis(250));
    }

    let wall = start.elapsed().as_secs_f32();
    let out_dir = std::path::PathBuf::from(std::env::args().nth(2).unwrap_or_else(|| ".".into()));
    let mic_path = out_dir.join("mic.wav");
    let sys_path = out_dir.join("system.wav");
    report(
        "mic",
        mic.as_ref(),
        &mic_samples,
        &mic_path.to_string_lossy(),
        wall,
    )?;
    report(
        "system",
        system.as_ref(),
        &sys_samples,
        &sys_path.to_string_lossy(),
        wall,
    )?;
    if rms(&sys_samples.lock().unwrap()) == 0.0 {
        println!(
            "System track is silent: check System Settings -> Privacy & Security -> Screen & System Audio Recording."
        );
    }
    drop((mic, system));
    Ok(())
}
