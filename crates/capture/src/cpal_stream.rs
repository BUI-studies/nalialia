//! cpal-backed capture: the microphone everywhere, and system audio on Windows
//! (WASAPI loopback: an output device opened as an input).

use std::sync::mpsc;
use std::thread::JoinHandle;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};

use crate::{Capture, CaptureError, Sink, Source, mix::downmix_interleaved};

/// cpal streams are not `Send` on every backend, so each one lives on its own
/// thread; dropping the handle tells that thread to drop the stream.
struct CpalCapture {
    source: Source,
    sample_rate: u32,
    stop: Option<mpsc::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Capture for CpalCapture {
    fn source(&self) -> Source {
        self.source
    }
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
}

impl Drop for CpalCapture {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

pub fn start(source: Source, sink: Sink) -> Result<Box<dyn Capture>, CaptureError> {
    let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, CaptureError>>();
    let (stop_tx, stop_rx) = mpsc::channel::<()>();

    let thread = std::thread::Builder::new()
        .name(format!("nalialia-capture-{source:?}"))
        .spawn(move || match open(source, sink) {
            Ok((stream, rate)) => {
                let _ = ready_tx.send(Ok(rate));
                // Blocks until the sender is dropped.
                let _ = stop_rx.recv();
                drop(stream);
            }
            Err(e) => {
                let _ = ready_tx.send(Err(e));
            }
        })
        .map_err(|e| CaptureError::Backend(e.to_string()))?;

    let sample_rate = ready_rx
        .recv()
        .map_err(|_| CaptureError::Backend("capture thread exited".into()))??;

    Ok(Box::new(CpalCapture {
        source,
        sample_rate,
        stop: Some(stop_tx),
        thread: Some(thread),
    }))
}

fn open(source: Source, sink: Sink) -> Result<(cpal::Stream, u32), CaptureError> {
    let host = cpal::default_host();
    let (device, config) = match source {
        Source::Microphone => {
            let d = host
                .default_input_device()
                .ok_or(CaptureError::NoDevice(source))?;
            let c = d.default_input_config().map_err(backend)?;
            (d, c)
        }
        Source::System => {
            let d = host
                .default_output_device()
                .ok_or(CaptureError::NoDevice(source))?;
            let c = d.default_output_config().map_err(backend)?;
            (d, c)
        }
    };

    let rate = config.sample_rate();
    let channels = config.channels() as usize;
    let format = config.sample_format();
    let stream_config: cpal::StreamConfig = config.into();

    let stream = match format {
        SampleFormat::F32 => build::<f32>(&device, stream_config, channels, sink),
        SampleFormat::I16 => build::<i16>(&device, stream_config, channels, sink),
        SampleFormat::I32 => build::<i32>(&device, stream_config, channels, sink),
        SampleFormat::U16 => build::<u16>(&device, stream_config, channels, sink),
        other => {
            return Err(CaptureError::Backend(format!(
                "unsupported sample format {other:?}"
            )));
        }
    }?;
    stream.play().map_err(backend)?;
    Ok((stream, rate))
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    channels: usize,
    mut sink: Sink,
) -> Result<cpal::Stream, CaptureError>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let mut float_buf: Vec<f32> = Vec::new();
    let mut mono: Vec<f32> = Vec::new();
    device
        .build_input_stream::<T, _, _>(
            config,
            move |data: &[T], _| {
                float_buf.clear();
                float_buf.extend(data.iter().map(|s| f32::from_sample(*s)));
                mono.clear();
                downmix_interleaved(&float_buf, channels, &mut mono);
                sink(&mono);
            },
            |err| eprintln!("nalialia-capture: stream error: {err}"),
            None,
        )
        .map_err(backend)
}

fn backend(e: impl std::fmt::Display) -> CaptureError {
    CaptureError::Backend(e.to_string())
}
