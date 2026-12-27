//! Microphone capture (16 kHz mono PCM16 for the talker) and speaker playback (24 kHz talker audio),
//! both on the OS default devices. cpal callbacks run on audio threads and never block.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, SampleFormat, Stream, StreamConfig};

pub const TALKER_IN_RATE: u32 = 16_000;
pub const TALKER_OUT_RATE: u32 = 24_000;
/// 40 ms at 16 kHz.
pub const CHUNK: usize = 640;
/// How long the microphone stays gated after talker audio stops (speaker mode).
pub const ECHO_TAIL: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioError {
    /// No default input device.
    NoMic,
    /// No default output device.
    NoSpeaker,
    /// The device exists but the stream could not be built or started.
    Device,
}

/// Streaming linear-interpolation resampler for one mono channel.
/// shortcut: no anti-aliasing filter, fine for speech into a 16 kHz model; switch to a sinc
/// resampler if users report harsh audio from 44.1/48 kHz devices.
pub struct Resampler {
    step: f64,
    pos: f64,
    prev: f32,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        Self {
            step: from as f64 / to as f64,
            pos: 0.0,
            prev: 0.0,
        }
    }

    /// Appends the resampled `input` to `out`. State carries across calls, so chunk borders are seamless.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        // `pos` is measured from `prev` (index -1 of `input`).
        while self.pos < input.len() as f64 {
            let i = self.pos.floor() as usize;
            let frac = (self.pos - i as f64) as f32;
            let a = if i == 0 { self.prev } else { input[i - 1] };
            let b = input[i];
            out.push(a + (b - a) * frac);
            self.pos += self.step;
        }
        self.pos -= input.len() as f64;
        if let Some(&last) = input.last() {
            self.prev = last;
        }
    }
}

/// Speaker mode: the microphone must not reach the talker while it speaks or for `ECHO_TAIL` after.
/// Headphones mode never gates, so the user can interrupt.
pub fn echo_gate_open(headphones: bool, playing: bool, since_last_output: Duration) -> bool {
    headphones || (!playing && since_last_output >= ECHO_TAIL)
}

/// Root mean square of a block, 0.0–1.0 for normalised samples.
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

/// State shared between the audio callbacks and the voice controller.
pub struct Shared {
    epoch: Instant,
    /// f32 bits.
    mic_level: AtomicU32,
    out_level: AtomicU32,
    /// Milliseconds since `epoch` of the last non-empty output callback.
    last_output_ms: AtomicU64,
    playing: AtomicBool,
    pub headphones: AtomicBool,
    /// Set by a stream error callback; the controller rebuilds the streams.
    pub broken: AtomicBool,
    queue: Mutex<VecDeque<f32>>,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            epoch: Instant::now(),
            mic_level: AtomicU32::new(0),
            out_level: AtomicU32::new(0),
            last_output_ms: AtomicU64::new(0),
            playing: AtomicBool::new(false),
            headphones: AtomicBool::new(false),
            broken: AtomicBool::new(false),
            queue: Mutex::new(VecDeque::new()),
        }
    }
}

impl Shared {
    fn now_ms(&self) -> u64 {
        self.epoch.elapsed().as_millis() as u64
    }

    pub fn levels(&self) -> (f32, f32) {
        (
            f32::from_bits(self.mic_level.load(Ordering::Relaxed)),
            f32::from_bits(self.out_level.load(Ordering::Relaxed)),
        )
    }

    pub fn playing(&self) -> bool {
        self.playing.load(Ordering::Relaxed)
    }

    pub fn gate_open(&self) -> bool {
        let since = self
            .now_ms()
            .saturating_sub(self.last_output_ms.load(Ordering::Relaxed));
        echo_gate_open(
            self.headphones.load(Ordering::Relaxed),
            self.playing(),
            Duration::from_millis(since),
        )
    }

    /// Queues samples already at the output device rate.
    pub fn enqueue(&self, samples: &[f32]) {
        let mut q = self.queue.lock().unwrap();
        q.extend(samples);
        self.playing.store(true, Ordering::Relaxed);
    }

    /// Drops queued talker audio at once (barge-in).
    pub fn flush(&self) {
        self.queue.lock().unwrap().clear();
        // Nothing is queued now; the output callback would say so too, but there may be no stream.
        self.playing.store(false, Ordering::Relaxed);
    }

    fn error_callback(self: &Arc<Self>) -> impl FnMut(cpal::Error) + Send + 'static {
        let shared = self.clone();
        move |e: cpal::Error| {
            // Glitches are not worth a rebuild; everything else (device lost, default changed) is.
            if !matches!(e.kind(), ErrorKind::Xrun | ErrorKind::RealtimeDenied) {
                shared.broken.store(true, Ordering::Relaxed);
            }
        }
    }
}

/// An open microphone. Dropping it closes the input stream (and the OS mic indicator).
pub struct Capture {
    _stream: Stream,
}

impl Capture {
    /// Opens the default input device. `sink` gets 40 ms PCM16 chunks at 16 kHz while the echo
    /// gate is open; it runs on the audio thread and must not block.
    pub fn start(
        shared: &Arc<Shared>,
        mut sink: impl FnMut(Vec<i16>) + Send + 'static,
    ) -> Result<Self, AudioError> {
        let device = cpal::default_host()
            .default_input_device()
            .ok_or(AudioError::NoMic)?;
        let supported = device
            .default_input_config()
            .map_err(|_| AudioError::Device)?;
        let format = supported.sample_format();
        let config: StreamConfig = supported.config();
        let channels = config.channels as usize;
        let mut resampler = Resampler::new(config.sample_rate, TALKER_IN_RATE);
        let mut mono = Vec::new();
        let mut resampled = Vec::new();
        let mut pending: Vec<i16> = Vec::with_capacity(CHUNK);
        let state = shared.clone();
        // The level of the last capture must not count for this one.
        state.mic_level.store(0, Ordering::Relaxed);
        let mut on_frames = move |frames: &mut dyn Iterator<Item = f32>| {
            mono.clear();
            // Downmix: average every frame's channels.
            let mut acc = 0.0;
            for (i, s) in frames.enumerate() {
                acc += s;
                if i % channels == channels - 1 {
                    mono.push(acc / channels as f32);
                    acc = 0.0;
                }
            }
            state
                .mic_level
                .store(rms(&mono).to_bits(), Ordering::Relaxed);
            resampled.clear();
            resampler.process(&mono, &mut resampled);
            if !state.gate_open() {
                pending.clear();
                return;
            }
            for &s in &resampled {
                pending.push((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16);
                if pending.len() == CHUNK {
                    sink(std::mem::replace(&mut pending, Vec::with_capacity(CHUNK)));
                }
            }
        };
        let err = shared.error_callback();
        let stream = match format {
            SampleFormat::F32 => device.build_input_stream::<f32, _, _>(
                config,
                move |d, _| on_frames(&mut d.iter().copied()),
                err,
                None,
            ),
            SampleFormat::I16 => device.build_input_stream::<i16, _, _>(
                config,
                move |d, _| on_frames(&mut d.iter().map(|&s| s as f32 / 32768.0)),
                err,
                None,
            ),
            _ => return Err(AudioError::Device),
        }
        .map_err(|_| AudioError::Device)?;
        stream.play().map_err(|_| AudioError::Device)?;
        Ok(Self { _stream: stream })
    }
}

/// The talker's voice on the default output device.
pub struct Playback {
    _stream: Stream,
    /// Output device rate; talker audio is resampled to it before `enqueue`.
    pub rate: u32,
}

impl Playback {
    pub fn start(shared: &Arc<Shared>) -> Result<Self, AudioError> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or(AudioError::NoSpeaker)?;
        let supported = device
            .default_output_config()
            .map_err(|_| AudioError::Device)?;
        let format = supported.sample_format();
        let config: StreamConfig = supported.config();
        let rate = config.sample_rate;
        let channels = config.channels as usize;
        let state = shared.clone();
        // Fills `out` frame by frame from the queue, silence when it runs dry.
        let fill = move |out: &mut dyn FnMut(usize, f32), frames: usize| {
            let mut q = state.queue.lock().unwrap();
            let mut sum = 0.0;
            let mut got = 0;
            for f in 0..frames {
                let s = q.pop_front();
                if let Some(s) = s {
                    sum += s * s;
                    got += 1;
                }
                let s = s.unwrap_or(0.0);
                for c in 0..channels {
                    out(f * channels + c, s);
                }
            }
            let empty = q.is_empty();
            drop(q);
            if got > 0 {
                state
                    .last_output_ms
                    .store(state.now_ms(), Ordering::Relaxed);
            }
            let level = if got > 0 {
                (sum / got as f32).sqrt()
            } else {
                0.0
            };
            state.out_level.store(level.to_bits(), Ordering::Relaxed);
            state.playing.store(!empty, Ordering::Relaxed);
        };
        let err = shared.error_callback();
        let stream = match format {
            SampleFormat::F32 => device.build_output_stream::<f32, _, _>(
                config,
                move |d: &mut [f32], _| {
                    let n = d.len() / channels;
                    fill(&mut |i, s| d[i] = s, n)
                },
                err,
                None,
            ),
            SampleFormat::I16 => device.build_output_stream::<i16, _, _>(
                config,
                move |d: &mut [i16], _| {
                    let n = d.len() / channels;
                    fill(&mut |i, s| d[i] = (s.clamp(-1.0, 1.0) * 32767.0) as i16, n)
                },
                err,
                None,
            ),
            _ => return Err(AudioError::Device),
        }
        .map_err(|_| AudioError::Device)?;
        stream.play().map_err(|_| AudioError::Device)?;
        Ok(Self {
            _stream: stream,
            rate,
        })
    }
}

/// PCM16 little-endian bytes to normalised f32.
pub fn pcm16_to_f32(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b) as f32 / 32768.0)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resample_len(from: u32, to: u32, chunk: usize) -> usize {
        let mut r = Resampler::new(from, to);
        let input = vec![0.5f32; from as usize];
        let mut out = Vec::new();
        for c in input.chunks(chunk) {
            r.process(c, &mut out);
        }
        out.len()
    }

    #[test]
    fn audio_resampler_length_matches_duration() {
        // 1 s of input in odd-sized device buffers gives 1 s at the target rate.
        for (from, chunk) in [(44_100, 441), (48_000, 480), (48_000, 1031), (16_000, 160)] {
            let n = resample_len(from, TALKER_IN_RATE, chunk);
            assert!((n as i64 - 16_000).abs() <= 1, "{from} Hz gave {n}");
        }
        let n = resample_len(TALKER_OUT_RATE, 48_000, 960);
        assert!((n as i64 - 48_000).abs() <= 1, "24k to 48k gave {n}");
    }

    #[test]
    fn audio_resampler_is_continuous_across_chunks() {
        // A ramp split into chunks resamples to a monotonic ramp: no jump at chunk borders.
        let input: Vec<f32> = (0..4800).map(|i| i as f32 / 4800.0).collect();
        let mut r = Resampler::new(48_000, 16_000);
        let mut out = Vec::new();
        for c in input.chunks(333) {
            r.process(c, &mut out);
        }
        assert!(out.windows(2).all(|w| w[1] > w[0]));
    }

    #[test]
    fn echo_gate_speaker_mode() {
        let ms = Duration::from_millis;
        assert!(!echo_gate_open(false, true, ms(0)), "gated while playing");
        assert!(
            !echo_gate_open(false, false, ms(299)),
            "gated inside the tail"
        );
        assert!(echo_gate_open(false, false, ms(300)), "open after the tail");
    }

    #[test]
    fn echo_gate_headphones_never_gates() {
        assert!(echo_gate_open(true, true, Duration::ZERO));
        assert!(echo_gate_open(true, false, Duration::ZERO));
    }

    #[test]
    fn audio_pcm16_decode() {
        let v = pcm16_to_f32(&[0x00, 0x80, 0xff, 0x7f, 0, 0]);
        assert_eq!(v[0], -1.0);
        assert!((v[1] - 1.0).abs() < 1e-4);
        assert_eq!(v[2], 0.0);
    }
}
