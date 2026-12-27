use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample, Stream};
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::sync::{Arc, Mutex};

use crate::audio::devices::{classify_device_name, VirtualMicKind};

const MAX_BUFFER_SAMPLES: usize = 48_000 * 2; // 2 seconds safety cap

/// Apply voice gain (`0.5..=4.0`) with a smooth soft-knee limiter above `0.85`
/// so normal speech stays linear and peaks never hard-clip.
pub fn apply_gain_soft_clip(samples: &mut [f32], gain: f32) {
    let gain = gain.clamp(0.5, 4.0);
    if (gain - 1.0).abs() < 0.001 {
        return;
    }
    const KNEE: f32 = 0.85;
    const HEADROOM: f32 = 0.15;
    for s in samples.iter_mut() {
        let x = *s * gain;
        let ax = x.abs();
        if ax <= KNEE {
            *s = x;
        } else {
            *s = x.signum() * (KNEE + HEADROOM * ((ax - KNEE) / HEADROOM).tanh());
        }
    }
}

struct ResampleState {
    queue: VecDeque<f32>,
    cue_queue: VecDeque<f32>,
    last_sample: f32,
    phase: f64,
    input_rate: f64,
    output_rate: f64,
}

impl ResampleState {
    fn new(output_rate: f64) -> Self {
        Self {
            queue: VecDeque::with_capacity(8192),
            cue_queue: VecDeque::with_capacity(4096),
            last_sample: 0.0,
            phase: 0.0,
            input_rate: 16_000.0,
            output_rate,
        }
    }

    fn next_sample(&mut self) -> f32 {
        // Optional subtle cue tone (open/close/test) mixes on top
        let cue = self.cue_queue.pop_front().unwrap_or(0.0);

        if self.queue.is_empty() {
            // Smoothly decay last sample toward 0 to avoid clicks when voice ends
            self.last_sample *= 0.92;
            return (self.last_sample + cue).clamp(-1.0, 1.0);
        }

        let step = self.input_rate / self.output_rate;
        self.phase += step;
        while self.phase >= 1.0 {
            self.phase -= 1.0;
            if let Some(s) = self.queue.pop_front() {
                self.last_sample = s;
            } else {
                break;
            }
        }
        let next = self.queue.front().copied().unwrap_or(self.last_sample);
        let frac = self.phase as f32;
        let voice = self.last_sample + (next - self.last_sample) * frac;
        (voice + cue).clamp(-1.0, 1.0)
    }
}

pub struct VirtualMicSink {
    stream: Option<Stream>,
    active_device_name: Option<String>,
    state: Arc<Mutex<ResampleState>>,
}

// cpal::Stream is not Send on all platforms, so we manage it from a dedicated state wrapper.
// On Windows WASAPI, Stream can be moved safely across threads; mark Send when used under Mutex.
unsafe impl Send for VirtualMicSink {}

impl VirtualMicSink {
    pub fn new() -> Self {
        Self {
            stream: None,
            active_device_name: None,
            state: Arc::new(Mutex::new(ResampleState::new(48_000.0))),
        }
    }

    pub fn active_device_name(&self) -> Option<&str> {
        self.active_device_name.as_deref()
    }

    pub fn open(&mut self, device_name: &str) -> Result<(), String> {
        if self.active_device_name.as_deref() == Some(device_name) && self.stream.is_some() {
            return Ok(());
        }
        self.close();

        let host = cpal::default_host();
        let device = host
            .output_devices()
            .map_err(|e| format!("enumerate output devices: {e}"))?
            .find(|d| d.name().ok().as_deref() == Some(device_name))
            .ok_or_else(|| format!("device not found: {device_name}"))?;

        let supported = device
            .default_output_config()
            .map_err(|e| format!("default output config: {e}"))?;

        let sample_rate = supported.sample_rate().0 as f64;
        let channels = supported.channels() as usize;
        {
            let mut st = self.state.lock().unwrap();
            st.output_rate = sample_rate;
            st.queue.clear();
            st.phase = 0.0;
            st.last_sample = 0.0;
        }

        let state = Arc::clone(&self.state);
        let sample_format = supported.sample_format();
        let config = supported.into();
        let err_fn = |err| log::warn!("virtual mic stream error: {err}");

        let stream = match sample_format {
            cpal::SampleFormat::F32 => build_stream::<f32>(&device, &config, channels, state, err_fn)?,
            cpal::SampleFormat::I16 => build_stream::<i16>(&device, &config, channels, state, err_fn)?,
            cpal::SampleFormat::U16 => build_stream::<u16>(&device, &config, channels, state, err_fn)?,
            other => return Err(format!("unsupported sample format: {other:?}")),
        };

        stream.play().map_err(|e| format!("start stream: {e}"))?;
        self.stream = Some(stream);
        self.active_device_name = Some(device_name.to_string());
        log::info!("Opened virtual mic output: {device_name} ({sample_rate}Hz, {channels}ch)");
        Ok(())
    }

    pub fn close(&mut self) {
        self.stream = None;
        self.active_device_name = None;
    }

    /// Push decoded mono PCM samples (`-1.0..=1.0`) from the remote microphone.
    pub fn push_pcm(&self, samples: &[f32], input_rate: u32) {
        if samples.is_empty() {
            return;
        }
        let mut st = self.state.lock().unwrap();
        st.input_rate = input_rate as f64;
        for &s in samples {
            if st.queue.len() >= MAX_BUFFER_SAMPLES {
                st.queue.pop_front();
            }
            st.queue.push_back(s);
        }
    }

    pub fn clear_voice_buffer(&self) {
        let mut st = self.state.lock().unwrap();
        st.queue.clear();
    }

    /// Queue a gentle dual-tone chime into the active virtual mic output.
    pub fn play_cue(&self, freq_a: f32, freq_b: f32, duration_ms: u32, gain: f32) {
        let mut st = self.state.lock().unwrap();
        let sr = st.output_rate as f32;
        let total = ((sr * duration_ms as f32) / 1000.0) as usize;
        let half = total / 2;
        for i in 0..total {
            let t = i as f32 / sr;
            let freq = if i < half { freq_a } else { freq_b };
            let local_t = if i < half {
                i as f32 / half.max(1) as f32
            } else {
                (i - half) as f32 / (total - half).max(1) as f32
            };
            // Smooth sine envelope to avoid pops
            let env = (local_t * std::f32::consts::PI).sin();
            st.cue_queue.push_back((t * TAU * freq).sin() * gain * env);
        }
    }

    pub fn play_test_tone(&self) {
        self.play_cue(523.25, 659.25, 220, 0.22);
    }

    pub fn play_mic_open_cue(&self) {
        self.play_cue(660.0, 880.0, 110, 0.14);
    }

    pub fn play_mic_close_cue(&self) {
        self.play_cue(740.0, 520.0, 110, 0.12);
    }
}

fn pick_physical_output_device() -> Option<(cpal::Device, String)> {
    let host = cpal::default_host();
    host.default_output_device()
        .and_then(|d| {
            let name = d.name().ok()?;
            (classify_device_name(&name) == VirtualMicKind::Other).then_some((d, name))
        })
        .or_else(|| {
            host.output_devices().ok()?.find_map(|d| {
                let name = d.name().ok()?;
                (classify_device_name(&name) == VirtualMicKind::Other).then_some((d, name))
            })
        })
}

fn queue_dual_tone(st: &mut ResampleState, freq_a: f32, freq_b: f32, duration_ms: u32, gain: f32) {
    let sr = st.output_rate as f32;
    let total = ((sr * duration_ms as f32) / 1000.0) as usize;
    let half = total / 2;
    for i in 0..total {
        let t = i as f32 / sr;
        let freq = if i < half { freq_a } else { freq_b };
        let local_t = if i < half {
            i as f32 / half.max(1) as f32
        } else {
            (i - half) as f32 / (total - half).max(1) as f32
        };
        let env = (local_t * std::f32::consts::PI).sin();
        st.cue_queue.push_back((t * TAU * freq).sin() * gain * env);
    }
}

pub struct MonitorSink {
    stream: Option<Stream>,
    active_device_name: Option<String>,
    state: Arc<Mutex<ResampleState>>,
}

unsafe impl Send for MonitorSink {}

impl MonitorSink {
    pub fn new() -> Self {
        Self {
            stream: None,
            active_device_name: None,
            state: Arc::new(Mutex::new(ResampleState::new(48_000.0))),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.stream.is_some()
    }

    pub fn set_enabled(&mut self, enabled: bool) -> Result<Option<String>, String> {
        if !enabled {
            self.stream = None;
            self.active_device_name = None;
            self.state.lock().unwrap().queue.clear();
            return Ok(None);
        }
        if self.stream.is_some() {
            return Ok(self.active_device_name.clone());
        }

        let Some((device, device_name)) = pick_physical_output_device() else {
            return Err("未检测到可用的扬声器或耳机".into());
        };

        let supported = device
            .default_output_config()
            .map_err(|e| format!("default monitor config: {e}"))?;
        let sample_rate = supported.sample_rate().0 as f64;
        let channels = supported.channels() as usize;
        {
            let mut st = self.state.lock().unwrap();
            st.output_rate = sample_rate;
            st.queue.clear();
            st.phase = 0.0;
            st.last_sample = 0.0;
        }

        let state = Arc::clone(&self.state);
        let sample_format = supported.sample_format();
        let config = supported.into();
        let err_fn = |err| log::warn!("monitor stream error: {err}");

        let stream = match sample_format {
            cpal::SampleFormat::F32 => build_stream::<f32>(&device, &config, channels, state, err_fn)?,
            cpal::SampleFormat::I16 => build_stream::<i16>(&device, &config, channels, state, err_fn)?,
            cpal::SampleFormat::U16 => build_stream::<u16>(&device, &config, channels, state, err_fn)?,
            other => return Err(format!("unsupported sample format: {other:?}")),
        };

        stream.play().map_err(|e| format!("start monitor stream: {e}"))?;
        self.stream = Some(stream);
        self.active_device_name = Some(device_name.clone());
        log::info!("Opened monitor output: {device_name} ({sample_rate}Hz, {channels}ch)");
        Ok(Some(device_name))
    }

    pub fn push_pcm(&self, samples: &[f32], input_rate: u32) {
        if self.stream.is_none() || samples.is_empty() {
            return;
        }
        let mut st = self.state.lock().unwrap();
        st.input_rate = input_rate as f64;
        for &s in samples {
            if st.queue.len() >= MAX_BUFFER_SAMPLES {
                st.queue.pop_front();
            }
            st.queue.push_back(s);
        }
    }

    pub fn clear_voice_buffer(&self) {
        let mut st = self.state.lock().unwrap();
        st.queue.clear();
    }

    pub fn play_cue(&self, freq_a: f32, freq_b: f32, duration_ms: u32, gain: f32) {
        let mut st = self.state.lock().unwrap();
        queue_dual_tone(&mut st, freq_a, freq_b, duration_ms, gain);
    }
}

/// Play a subtle voice open/close chime through the user's physical speakers or headphones.
pub fn play_speaker_cue(monitor: &Arc<Mutex<MonitorSink>>, open: bool) {
    let (freq_a, freq_b, duration_ms, gain) = if open {
        (660.0, 880.0, 110, 0.22)
    } else {
        (740.0, 520.0, 110, 0.18)
    };

    if let Ok(m) = monitor.lock() {
        if m.is_enabled() {
            m.play_cue(freq_a, freq_b, duration_ms, gain);
            return;
        }
    }

    let _ = std::thread::Builder::new()
        .name("monologue-cue".into())
        .spawn(move || {
            let Some((device, _name)) = pick_physical_output_device() else {
                return;
            };
            let Ok(supported) = device.default_output_config() else {
                return;
            };
            let sample_rate = supported.sample_rate().0 as f64;
            let channels = supported.channels() as usize;
            let state = Arc::new(Mutex::new(ResampleState::new(sample_rate)));
            {
                let mut st = state.lock().unwrap();
                queue_dual_tone(&mut st, freq_a, freq_b, duration_ms, gain);
            }
            let fmt = supported.sample_format();
            let config = supported.into();
            let err_fn = |err| log::warn!("cue stream error: {err}");
            let stream = match fmt {
                cpal::SampleFormat::F32 => build_stream::<f32>(&device, &config, channels, state, err_fn),
                cpal::SampleFormat::I16 => build_stream::<i16>(&device, &config, channels, state, err_fn),
                cpal::SampleFormat::U16 => build_stream::<u16>(&device, &config, channels, state, err_fn),
                _ => return,
            };
            if let Ok(s) = stream {
                if s.play().is_ok() {
                    std::thread::sleep(std::time::Duration::from_millis((duration_ms + 90) as u64));
                }
            }
        });
}

fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    state: Arc<Mutex<ResampleState>>,
    err_fn: impl FnMut(cpal::StreamError) + Send + 'static,
) -> Result<Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                let mut st = state.lock().unwrap();
                for frame in data.chunks_mut(channels) {
                    let s = T::from_sample(st.next_sample());
                    for ch in frame.iter_mut() {
                        *ch = s;
                    }
                }
            },
            err_fn,
            None,
        )
        .map_err(|e| format!("build output stream: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gain_soft_clip_identity_at_one() {
        let mut buf = vec![-0.9, -0.2, 0.0, 0.3, 0.95];
        let orig = buf.clone();
        apply_gain_soft_clip(&mut buf, 1.0);
        assert_eq!(buf, orig);
    }

    #[test]
    fn gain_soft_clip_linear_below_knee_and_bounded_above() {
        let mut quiet = vec![0.1, -0.2];
        apply_gain_soft_clip(&mut quiet, 2.5);
        assert!((quiet[0] - 0.25).abs() < 1e-5);
        assert!((quiet[1] - -0.5).abs() < 1e-5);

        let mut loud = vec![0.9, -0.9, 1.0, -1.0];
        apply_gain_soft_clip(&mut loud, 4.0);
        for s in loud {
            assert!(s.abs() <= 1.0, "sample exceeded [-1, 1]: {s}");
            assert!(s.abs() > 0.85, "expected soft compression above knee: {s}");
        }
    }
}
