//! Real-time pure-Rust speech enhancement DSP chain for the G9N9N MEMS microphone:
//! 1. 2nd-order Butterworth high-pass biquad (95 Hz) — removes DC offset & handling rumble
//! 2. Adaptive smooth noise gate with hysteresis — suppresses idle background hiss
//! 3. Speech presence peaking EQ (2800 Hz, Q=1.0, +3.5 dB) — boosts consonant clarity
//! 4. Gentle dynamics compressor (-16 dBFS, 3:1, +3 dB makeup) — evens out vocal volume

use std::f32::consts::PI;

#[derive(Debug, Clone, Copy)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    fn high_pass(sample_rate: f32, freq_hz: f32, q: f32) -> Self {
        let w0 = 2.0 * PI * (freq_hz / sample_rate.max(1000.0)).clamp(0.001, 0.45);
        let cos_w = w0.cos();
        let sin_w = w0.sin();
        let alpha = sin_w / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self {
            b0: ((1.0 + cos_w) * 0.5) / a0,
            b1: (-(1.0 + cos_w)) / a0,
            b2: ((1.0 + cos_w) * 0.5) / a0,
            a1: (-2.0 * cos_w) / a0,
            a2: (1.0 - alpha) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn peaking_eq(sample_rate: f32, freq_hz: f32, q: f32, gain_db: f32) -> Self {
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * (freq_hz / sample_rate.max(1000.0)).clamp(0.001, 0.45);
        let cos_w = w0.cos();
        let sin_w = w0.sin();
        let alpha = sin_w / (2.0 * q);
        let a0 = 1.0 + alpha / a;
        Self {
            b0: (1.0 + alpha * a) / a0,
            b1: (-2.0 * cos_w) / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: (-2.0 * cos_w) / a0,
            a2: (1.0 - alpha / a) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }

    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

pub struct VoiceEnhancer {
    sample_rate: u32,
    hpf: Biquad,
    presence: Biquad,
    gate_env: f32,
    gate_open: bool,
    gate_gain: f32,
    comp_env: f32,
}

impl VoiceEnhancer {
    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.max(8_000);
        let sr_f = sr as f32;
        Self {
            sample_rate: sr,
            hpf: Biquad::high_pass(sr_f, 95.0, std::f32::consts::FRAC_1_SQRT_2),
            presence: Biquad::peaking_eq(sr_f, 2_800.0, 1.0, 3.5),
            gate_env: 0.0,
            gate_open: false,
            gate_gain: 0.12,
            comp_env: 0.0,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let sr = sample_rate.max(8_000);
        if sr != self.sample_rate {
            *self = Self::new(sr);
        }
    }

    pub fn reset(&mut self) {
        self.hpf.reset();
        self.presence.reset();
        self.gate_env = 0.0;
        self.gate_open = false;
        self.gate_gain = 0.12;
        self.comp_env = 0.0;
    }

    pub fn process(&mut self, samples: &mut [f32]) {
        if samples.is_empty() {
            return;
        }
        let sr = self.sample_rate as f32;

        // Time constants
        let gate_att = (-1.0 / (0.004 * sr)).exp();
        let gate_rel = (-1.0 / (0.140 * sr)).exp();
        let gate_gain_att = (-1.0 / (0.006 * sr)).exp();
        let gate_gain_rel = (-1.0 / (0.120 * sr)).exp();

        let comp_att = (-1.0 / (0.008 * sr)).exp();
        let comp_rel = (-1.0 / (0.120 * sr)).exp();

        const GATE_OPEN_THRESH: f32 = 0.012;
        const GATE_CLOSE_THRESH: f32 = 0.007;
        const GATE_FLOOR: f32 = 0.12;

        const COMP_THRESH: f32 = 0.158; // -16 dBFS
        const COMP_RATIO: f32 = 3.0;
        const COMP_MAKEUP: f32 = 1.4125; // +3.0 dB

        for s in samples.iter_mut() {
            // 1. High-pass filter (remove DC & low-frequency handling rumble)
            let mut x = self.hpf.process(*s);

            // 2. Smooth adaptive noise gate with hysteresis
            let ax = x.abs();
            let g_coeff = if ax > self.gate_env {
                gate_att
            } else {
                gate_rel
            };
            self.gate_env = g_coeff * self.gate_env + (1.0 - g_coeff) * ax;

            if self.gate_open {
                if self.gate_env < GATE_CLOSE_THRESH {
                    self.gate_open = false;
                }
            } else if self.gate_env > GATE_OPEN_THRESH {
                self.gate_open = true;
            }

            let target_gate = if self.gate_open { 1.0 } else { GATE_FLOOR };
            let gg_coeff = if target_gate > self.gate_gain {
                gate_gain_att
            } else {
                gate_gain_rel
            };
            self.gate_gain = gg_coeff * self.gate_gain + (1.0 - gg_coeff) * target_gate;
            x *= self.gate_gain;

            // 3. Speech presence EQ boost (+3.5 dB around 2.8 kHz)
            x = self.presence.process(x);

            // 4. Gentle vocal compressor + makeup gain
            let ex = x.abs();
            let c_coeff = if ex > self.comp_env {
                comp_att
            } else {
                comp_rel
            };
            self.comp_env = c_coeff * self.comp_env + (1.0 - c_coeff) * ex;

            let comp_gain = if self.comp_env > COMP_THRESH {
                let over_ratio = self.comp_env / COMP_THRESH;
                over_ratio.powf((1.0 / COMP_RATIO) - 1.0)
            } else {
                1.0
            };

            *s = (x * comp_gain * COMP_MAKEUP).clamp(-1.0, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(buf: &[f32]) -> f32 {
        if buf.is_empty() {
            return 0.0;
        }
        (buf.iter().map(|s| s * s).sum::<f32>() / buf.len() as f32).sqrt()
    }

    #[test]
    fn suppresses_dc_and_low_frequency_rumble() {
        let mut enh = VoiceEnhancer::new(16_000);
        let mut rumble: Vec<f32> = (0..4_800)
            .map(|i| 0.35 + 0.25 * (2.0 * PI * 30.0 * i as f32 / 16_000.0).sin())
            .collect();
        let before = rms(&rumble[1600..]);
        enh.process(&mut rumble);
        let after = rms(&rumble[1600..]);
        assert!(
            after < before * 0.3,
            "expected strong rumble attenuation: before={before}, after={after}"
        );
    }

    #[test]
    fn passes_and_clarifies_speech_band_within_bounds() {
        let mut enh = VoiceEnhancer::new(16_000);
        let mut tone: Vec<f32> = (0..3_200)
            .map(|i| 0.25 * (2.0 * PI * 2_800.0 * i as f32 / 16_000.0).sin())
            .collect();
        let before = rms(&tone[800..]);
        enh.process(&mut tone);
        let after = rms(&tone[800..]);
        assert!(after > before * 0.9, "speech band attenuated unexpectedly");
        assert!(tone.iter().all(|s| s.abs() <= 1.0));
    }

    #[test]
    fn noise_gate_attenuates_quiet_floor() {
        let mut enh = VoiceEnhancer::new(16_000);
        let mut hiss: Vec<f32> = (0..3_200)
            .map(|i| if i % 2 == 0 { 0.002 } else { -0.002 })
            .collect();
        let before = rms(&hiss);
        enh.process(&mut hiss);
        let after = rms(&hiss[1600..]);
        assert!(
            after < before * 0.5,
            "expected noise gate attenuation: before={before}, after={after}"
        );
    }

    #[test]
    fn reset_clears_internal_state() {
        let mut enh = VoiceEnhancer::new(16_000);
        let mut burst = vec![0.5_f32; 512];
        enh.process(&mut burst);
        enh.reset();
        let mut silence = vec![0.0_f32; 128];
        enh.process(&mut silence);
        assert!(silence.iter().all(|&s| s.abs() < 1e-6));
    }
}
