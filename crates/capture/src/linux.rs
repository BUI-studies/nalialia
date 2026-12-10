//! Linux system audio: the default sink's monitor source. Works on PulseAudio
//! and on PipeWire through pipewire-pulse (the default on modern distros).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use libpulse_binding::sample::{Format, Spec};
use libpulse_binding::stream::Direction;
use libpulse_simple_binding::Simple;

use crate::{Capture, CaptureError, Sink, Source};

const RATE: u32 = 48_000;
/// 20 ms of mono f32 per read.
const FRAMES_PER_READ: usize = (RATE as usize) / 50;

struct PulseCapture {
    running: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Capture for PulseCapture {
    fn source(&self) -> Source {
        Source::System
    }
    fn sample_rate(&self) -> u32 {
        RATE
    }
}

impl Drop for PulseCapture {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

pub fn start(mut sink: Sink) -> Result<Box<dyn Capture>, CaptureError> {
    // Ask the server for mono f32 so it does the downmix for us.
    let spec = Spec {
        format: Format::FLOAT32NE,
        channels: 1,
        rate: RATE,
    };
    let simple = Simple::new(
        None,
        "nalialia",
        Direction::Record,
        Some("@DEFAULT_MONITOR@"),
        "meeting audio",
        &spec,
        None,
        None,
    )
    .map_err(|e| CaptureError::Backend(format!("PulseAudio: {e}")))?;

    let running = Arc::new(AtomicBool::new(true));
    let flag = running.clone();
    let thread = std::thread::Builder::new()
        .name("nalialia-capture-System".into())
        .spawn(move || {
            let mut bytes = vec![0u8; FRAMES_PER_READ * 4];
            let mut samples = vec![0f32; FRAMES_PER_READ];
            while flag.load(Ordering::SeqCst) {
                if let Err(e) = simple.read(&mut bytes) {
                    eprintln!("nalialia-capture: PulseAudio read failed: {e}");
                    break;
                }
                let (frames, _) = bytes.as_chunks::<4>();
                for (s, b) in samples.iter_mut().zip(frames) {
                    *s = f32::from_ne_bytes(*b);
                }
                sink(&samples);
            }
        })
        .map_err(|e| CaptureError::Backend(e.to_string()))?;

    Ok(Box::new(PulseCapture {
        running,
        thread: Some(thread),
    }))
}
