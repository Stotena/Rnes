//! A tiny cpal output stream backed by a shared ring buffer.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};

pub struct AudioOutput {
    _stream: Stream,
    buffer: Arc<Mutex<VecDeque<f32>>>,
    sample_rate: u32,
    channels: usize,
    volume: f32,
}

impl AudioOutput {
    pub fn new() -> Option<Self> {
        let host = cpal::default_host();
        let device = host.default_output_device()?;
        let supported = device.default_output_config().ok()?;
        let sample_rate = supported.sample_rate().0;
        let channels = supported.channels() as usize;
        let sample_format = supported.sample_format();
        let config = StreamConfig {
            channels: supported.channels(),
            sample_rate: supported.sample_rate(),
            buffer_size: cpal::BufferSize::Default,
        };

        let buffer = Arc::new(Mutex::new(VecDeque::<f32>::with_capacity(
            sample_rate as usize,
        )));

        let err_fn = |err| eprintln!("Rnes audio: {err}");
        let cb_buffer = buffer.clone();

        let stream = match sample_format {
            SampleFormat::F32 => device
                .build_output_stream(
                    &config,
                    move |data: &mut [f32], _| fill(data, &cb_buffer, channels),
                    err_fn,
                    None,
                )
                .ok()?,
            SampleFormat::I16 => device
                .build_output_stream(
                    &config,
                    move |data: &mut [i16], _| {
                        let mut scratch = vec![0.0f32; data.len()];
                        fill(&mut scratch, &cb_buffer, channels);
                        for (out, value) in data.iter_mut().zip(scratch) {
                            *out = (value.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                        }
                    },
                    err_fn,
                    None,
                )
                .ok()?,
            SampleFormat::U16 => device
                .build_output_stream(
                    &config,
                    move |data: &mut [u16], _| {
                        let mut scratch = vec![0.0f32; data.len()];
                        fill(&mut scratch, &cb_buffer, channels);
                        for (out, value) in data.iter_mut().zip(scratch) {
                            let v = (value.clamp(-1.0, 1.0) * 0.5 + 0.5) * u16::MAX as f32;
                            *out = v as u16;
                        }
                    },
                    err_fn,
                    None,
                )
                .ok()?,
            _ => return None,
        };

        stream.play().ok()?;

        Some(Self {
            _stream: stream,
            buffer,
            sample_rate,
            channels,
            volume: 0.7,
        })
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate as f64
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
    }

    pub fn push(&self, samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        let mut buffer = match self.buffer.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let capacity = (self.sample_rate as usize).saturating_mul(2);
        for &sample in samples {
            if buffer.len() >= capacity {
                buffer.pop_front();
            }
            buffer.push_back(sample * self.volume);
        }
    }
}

fn fill(data: &mut [f32], buffer: &Arc<Mutex<VecDeque<f32>>>, channels: usize) {
    let mut queue = match buffer.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let channels = channels.max(1);
    for frame in data.chunks_mut(channels) {
        let value = queue.pop_front().unwrap_or(0.0);
        for sample in frame {
            *sample = value;
        }
    }
}
