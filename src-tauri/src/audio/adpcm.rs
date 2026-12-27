//! Pure Rust IMA/DVI ADPCM decoder tailored for ATVV voice streams.
//! Supports both ATVV v0.4 framed packets (6-byte header + 128-byte payload)
//! and ATVV v1.0 headerless continuous ADPCM streams (high-nibble first).

const STEP_TABLE: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

const INDEX_TABLE: [i32; 16] = [-1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8];

pub const ATVV_V04_FRAME_SIZE: usize = 134;
pub const ATVV_V04_HEADER_SIZE: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdpcmMode {
    /// ATVV v0.4: 6-byte header (seq_hi, seq_lo, id, pred_hi, pred_lo, step_index) + 128 bytes
    FramedV04,
    /// ATVV v1.0: raw continuous IMA-ADPCM stream, high-nibble first
    Headerless,
}

#[derive(Debug, Clone)]
pub struct AdpcmDecoder {
    mode: AdpcmMode,
    predictor: i32,
    step_index: i32,
    reassembly: Vec<u8>,
}

impl AdpcmDecoder {
    pub fn new(mode: AdpcmMode) -> Self {
        Self {
            mode,
            predictor: 0,
            step_index: 0,
            reassembly: Vec::with_capacity(ATVV_V04_FRAME_SIZE * 2),
        }
    }

    pub fn set_mode(&mut self, mode: AdpcmMode) {
        if self.mode != mode {
            self.mode = mode;
            self.reset();
        }
    }

    pub fn reset(&mut self) {
        self.predictor = 0;
        self.step_index = 0;
        self.reassembly.clear();
    }

    #[inline]
    fn decode_nibble(&mut self, nibble: u8) -> i16 {
        let code = (nibble & 0x0F) as usize;
        let step = STEP_TABLE[self.step_index as usize];

        let mut diff = step >> 3;
        if (code & 4) != 0 {
            diff += step;
        }
        if (code & 2) != 0 {
            diff += step >> 1;
        }
        if (code & 1) != 0 {
            diff += step >> 2;
        }

        if (code & 8) != 0 {
            self.predictor -= diff;
        } else {
            self.predictor += diff;
        }
        self.predictor = self.predictor.clamp(i16::MIN as i32, i16::MAX as i32);

        self.step_index = (self.step_index + INDEX_TABLE[code]).clamp(0, 88);
        self.predictor as i16
    }

    fn decode_payload_f32(&mut self, payload: &[u8], out: &mut Vec<f32>) {
        out.reserve(payload.len() * 2);
        for &byte in payload {
            // ATVV sends high nibble first
            let high = self.decode_nibble(byte >> 4);
            let low = self.decode_nibble(byte & 0x0F);
            out.push(high as f32 / 32768.0);
            out.push(low as f32 / 32768.0);
        }
    }

    /// Feed an arbitrary BLE notification chunk and return decoded mono `f32` PCM samples (`-1.0..=1.0`).
    pub fn push_chunk(&mut self, chunk: &[u8]) -> Vec<f32> {
        let mut samples = Vec::new();
        match self.mode {
            AdpcmMode::Headerless => {
                self.decode_payload_f32(chunk, &mut samples);
            }
            AdpcmMode::FramedV04 => {
                self.reassembly.extend_from_slice(chunk);
                while self.reassembly.len() >= ATVV_V04_FRAME_SIZE {
                    let frame: Vec<u8> = self.reassembly.drain(..ATVV_V04_FRAME_SIZE).collect();
                    // Predictor is big-endian signed 16-bit at bytes 3..5, step index at byte 5
                    let pred = i16::from_be_bytes([frame[3], frame[4]]) as i32;
                    let idx = (frame[5] as i32).clamp(0, 88);
                    self.predictor = pred;
                    self.step_index = idx;
                    self.decode_payload_f32(&frame[ATVV_V04_HEADER_SIZE..], &mut samples);
                }
            }
        }
        samples
    }
}

/// Compute a normalized RMS level (`0.0..=1.0`) suitable for UI voice meters.
pub fn rms_level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
    let rms = (sum_sq / samples.len() as f32).sqrt();
    // Apply gentle perceptual scaling so normal speech fills ~40%-85% of the bar
    (rms * 3.8).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headerless_decodes_two_samples_per_byte() {
        let mut dec = AdpcmDecoder::new(AdpcmMode::Headerless);
        let samples = dec.push_chunk(&[0x00, 0x00, 0x80, 0x7F]);
        assert_eq!(samples.len(), 8);
        for s in &samples {
            assert!(*s >= -1.0 && *s <= 1.0);
        }
    }

    #[test]
    fn framed_v04_reassembles_20_byte_chunks() {
        let mut dec = AdpcmDecoder::new(AdpcmMode::FramedV04);
        let mut frame = vec![0u8; ATVV_V04_FRAME_SIZE];
        // Header: predictor = 1000 (0x03E8), step index = 12
        frame[3] = 0x03;
        frame[4] = 0xE8;
        frame[5] = 12;
        for b in &mut frame[ATVV_V04_HEADER_SIZE..] {
            *b = 0x24;
        }

        let mut total = Vec::new();
        for chunk in frame.chunks(20) {
            total.extend(dec.push_chunk(chunk));
        }
        // 128 payload bytes -> 256 PCM samples
        assert_eq!(total.len(), 256);
        assert!(total.iter().any(|&s| s.abs() > 0.01));
    }

    #[test]
    fn rms_level_bounds() {
        assert_eq!(rms_level(&[]), 0.0);
        assert_eq!(rms_level(&[0.0; 16]), 0.0);
        let loud = rms_level(&[0.5; 64]);
        assert!(loud > 0.9 && loud <= 1.0);
    }
}
