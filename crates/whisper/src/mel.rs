//! Whisper's input: a log-mel spectrogram of 30 seconds of 16 kHz mono audio, 80 mel bands by 3000 frames, computed
//! exactly as Whisper's own feature extractor does, because the model only understands what it was trained on.
//!
//! The audio is padded with silence (or cut) to 30 s. A short-time Fourier transform: a periodic Hann window of 400
//! samples (25 ms), a hop of 160 (10 ms), the signal reflected 200 samples at each end so the first frame is centred
//! on the first sample; 3001 frames, the last dropped. Each frame's power spectrum (201 bins, 40 Hz apart) is
//! weighed by 80 triangular mel filters (the Slaney mel scale and area normalisation librosa uses), then
//! `log10(max(mel, 1e-10))`, floored at 8 below the loudest value, and scaled as `(x + 4) / 4`.

use rustfft::num_complex::Complex32;
use rustfft::FftPlanner;

pub const SAMPLE_RATE: usize = 16_000;
pub const N_FFT: usize = 400;
pub const HOP: usize = 160;
pub const N_MELS: usize = 80;
/// 30 seconds.
pub const N_SAMPLES: usize = 30 * SAMPLE_RATE;
pub const N_FRAMES: usize = N_SAMPLES / HOP;
const BINS: usize = N_FFT / 2 + 1;

/// The Slaney mel scale: linear to 1 kHz (15 mels), logarithmic above.
pub fn hz_to_mel(f: f64) -> f64 {
    let (f_sp, min_log_hz, min_log_mel) = (200.0 / 3.0, 1000.0, 15.0);
    let logstep = (6.4f64).ln() / 27.0;
    if f < min_log_hz {
        f / f_sp
    } else {
        min_log_mel + (f / min_log_hz).ln() / logstep
    }
}

pub fn mel_to_hz(m: f64) -> f64 {
    let (f_sp, min_log_hz, min_log_mel) = (200.0 / 3.0, 1000.0, 15.0);
    let logstep = (6.4f64).ln() / 27.0;
    if m < min_log_mel {
        m * f_sp
    } else {
        min_log_hz * ((m - min_log_mel) * logstep).exp()
    }
}

/// The 80 filters over the 201 frequency bins, row by row (librosa's `filters.mel(sr=16000, n_fft=400, n_mels=80)`).
pub fn filters() -> Vec<[f32; BINS]> {
    let top = hz_to_mel(SAMPLE_RATE as f64 / 2.0);
    let points: Vec<f64> = (0..N_MELS + 2)
        .map(|i| mel_to_hz(top * i as f64 / (N_MELS + 1) as f64))
        .collect();
    let freq = |k: usize| k as f64 * SAMPLE_RATE as f64 / N_FFT as f64;
    (0..N_MELS)
        .map(|i| {
            let (lo, mid, hi) = (points[i], points[i + 1], points[i + 2]);
            let norm = 2.0 / (hi - lo);
            let mut row = [0f32; BINS];
            for (k, w) in row.iter_mut().enumerate() {
                let rising = (freq(k) - lo) / (mid - lo);
                let falling = (hi - freq(k)) / (hi - mid);
                *w = (rising.min(falling).max(0.0) * norm) as f32;
            }
            row
        })
        .collect()
}

/// The periodic Hann window of `N_FFT` samples.
fn hann() -> Vec<f32> {
    (0..N_FFT)
        .map(|n| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * n as f64 / N_FFT as f64).cos()) as f32)
        .collect()
}

/// The log-mel spectrogram of `samples` (16 kHz mono, -1..1), padded or cut to 30 s: `N_MELS` rows of `N_FRAMES`,
/// row-major, as the encoder's `input_features` takes it.
pub fn log_mel(samples: &[f32]) -> Vec<f32> {
    let mut audio = vec![0f32; N_SAMPLES];
    let n = samples.len().min(N_SAMPLES);
    audio[..n].copy_from_slice(&samples[..n]);

    // Reflected at each end by half a window, as a centred STFT does.
    let pad = N_FFT / 2;
    let mut padded = Vec::with_capacity(N_SAMPLES + 2 * pad);
    padded.extend((1..=pad).rev().map(|i| audio[i]));
    padded.extend_from_slice(&audio);
    padded.extend((0..pad).map(|j| audio[N_SAMPLES - 2 - j]));

    let window = hann();
    let bank = filters();
    let fft = FftPlanner::<f32>::new().plan_fft_forward(N_FFT);
    let mut buf = vec![Complex32::new(0.0, 0.0); N_FFT];
    let mut mel = vec![0f32; N_MELS * N_FRAMES];
    let mut power = [0f32; BINS];
    for frame in 0..N_FRAMES {
        let start = frame * HOP;
        for (i, c) in buf.iter_mut().enumerate() {
            *c = Complex32::new(padded[start + i] * window[i], 0.0);
        }
        fft.process(&mut buf);
        for (k, p) in power.iter_mut().enumerate() {
            *p = buf[k].norm_sqr();
        }
        for (m, row) in bank.iter().enumerate() {
            let v: f32 = row.iter().zip(power.iter()).map(|(w, p)| w * p).sum();
            mel[m * N_FRAMES + frame] = v;
        }
    }
    for v in &mut mel {
        *v = v.max(1e-10).log10();
    }
    let loudest = mel.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    for v in &mut mel {
        *v = (v.max(loudest - 8.0) + 4.0) / 4.0;
    }
    mel
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slaney_scale_is_linear_to_a_kilohertz_then_logarithmic() {
        assert!((hz_to_mel(1000.0) - 15.0).abs() < 1e-9);
        assert!((hz_to_mel(500.0) - 7.5).abs() < 1e-9);
        for f in [0.0, 300.0, 1000.0, 4000.0, 8000.0] {
            assert!((mel_to_hz(hz_to_mel(f)) - f).abs() < 1e-6, "{f}");
        }
    }

    #[test]
    fn the_filters_are_triangles_rising_through_the_spectrum() {
        let bank = filters();
        assert_eq!(bank.len(), N_MELS);
        let peaks: Vec<usize> = bank
            .iter()
            .map(|r| {
                r.iter()
                    .enumerate()
                    .max_by(|a, b| a.1.total_cmp(b.1))
                    .unwrap()
                    .0
            })
            .collect();
        assert!(
            peaks.windows(2).all(|w| w[0] <= w[1]),
            "peaks in order: {peaks:?}"
        );
        assert!(bank.iter().flatten().all(|w| *w >= 0.0));
        assert!(
            bank.iter().all(|r| r.iter().any(|w| *w > 0.0)),
            "no empty filter"
        );
        // Slaney's normalisation gives every triangle an area of 1 (its peak is 2 / its width in Hz): once a filter
        // spans several 40 Hz bins, its weights times the bin width come to about 1.
        let bin = (SAMPLE_RATE / N_FFT) as f32;
        for (i, r) in bank.iter().enumerate().skip(40) {
            let area = r.iter().sum::<f32>() * bin;
            assert!((area - 1.0).abs() < 0.1, "filter {i}: area {area}");
        }
    }

    #[test]
    fn silence_is_the_floor_everywhere() {
        let mel = log_mel(&[]);
        assert_eq!(mel.len(), N_MELS * N_FRAMES);
        assert!(
            mel.iter().all(|v| (*v - -1.5).abs() < 1e-6),
            "log10(1e-10) = -10, scaled: -1.5"
        );
    }

    #[test]
    fn a_tone_lights_the_band_that_holds_it() {
        // One second of 1 kHz: the band whose triangle peaks nearest 1000 Hz is the loudest in the frames it fills.
        let tone: Vec<f32> = (0..SAMPLE_RATE)
            .map(|n| {
                (2.0 * std::f32::consts::PI * 1000.0 * n as f32 / SAMPLE_RATE as f32).sin() * 0.5
            })
            .collect();
        let mel = log_mel(&tone);
        let frame = 50;
        let loudest = (0..N_MELS)
            .max_by(|a, b| mel[a * N_FRAMES + frame].total_cmp(&mel[b * N_FRAMES + frame]))
            .unwrap();
        let top = hz_to_mel(8000.0);
        let centre = |m: usize| mel_to_hz(top * (m + 1) as f64 / (N_MELS + 1) as f64);
        assert!(
            (centre(loudest) - 1000.0).abs() < 60.0,
            "band {loudest} centred at {}",
            centre(loudest)
        );
        // After the tone ends, silence: the floor.
        assert!(mel[loudest * N_FRAMES + 2000] < mel[loudest * N_FRAMES + frame]);
    }
}
