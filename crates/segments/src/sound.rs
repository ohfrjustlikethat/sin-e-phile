//! A sound's print: 32 bits every tenth of a second, each saying whether the balance between two neighbouring pitch
//! bands has moved up or down since the moment before (Haitsma and Kalker, 2002).
//!
//! The same recording gives nearly the same bits however it was compressed and however loud it is played. Two different
//! sounds agree on about half of their bits, as coins would, and that gap is what a comparison rests on.
//!
//! A band that hardly moved gives a bit that hiss alone decides, so each moment also says which of its bits are sure.
//! Comparing only those is what tells a worn copy of the same theme from another theme.

use std::sync::Arc;

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

/// The samples a second a print is made from.
pub const RATE: usize = 16_000;
/// Moments a second.
pub const PER_SECOND: usize = 10;
const HOP: usize = RATE / PER_SECOND;
const WINDOW: usize = 4096;
const BANDS: usize = 33;
/// The pitches compared, in Hz. Below them an old print rumbles; above them a low bitrate has thrown the detail away.
const LOW: f32 = 300.0;
const HIGH: f32 = 3000.0;
/// The power under which a moment is silence: -55 dB, quieter than the hiss of an old print.
const SILENCE: f32 = 3.2e-6;
/// How far a balance must move, in natural logarithms of power, for its bit to be sure: about 2 dB.
const SURE: f32 = 0.5;

/// One moment: its bits, and whether there was any sound to take them from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    pub bits: u32,
    pub sure: u32,
    pub heard: bool,
}

/// Makes prints. Building one plans the transform and the bands, so it is made once and reused.
pub struct Printer {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    edges: Vec<usize>,
}

impl Default for Printer {
    fn default() -> Self {
        let edges = (0..=BANDS)
            .map(|b| {
                let hz = LOW * (HIGH / LOW).powf(b as f32 / BANDS as f32);
                (hz * WINDOW as f32 / RATE as f32).round() as usize
            })
            .collect();
        let window = (0..WINDOW)
            .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / WINDOW as f32).cos())
            .collect();
        Self {
            fft: FftPlanner::new().plan_fft_forward(WINDOW),
            window,
            edges,
        }
    }
}

impl Printer {
    /// The print of `samples` (16 kHz, mono): moment `i` is centred `i / PER_SECOND` seconds in.
    pub fn print(&self, samples: &[i16]) -> Vec<Moment> {
        let mut last = [0f32; BANDS];
        let mut buf = vec![Complex32::default(); WINDOW];
        (0..samples.len() / HOP)
            .map(|i| {
                let from = (i * HOP) as isize - (WINDOW / 2) as isize;
                let mut power = 0.0;
                for (k, slot) in buf.iter_mut().enumerate() {
                    let at = usize::try_from(from + k as isize).ok();
                    let x = at.and_then(|at| samples.get(at)).copied().unwrap_or(0);
                    let x = f32::from(x) / 32768.0;
                    power += x * x;
                    *slot = Complex32::new(x * self.window[k], 0.0);
                }
                self.fft.process(&mut buf);
                let mut bands = [0f32; BANDS];
                for (b, band) in bands.iter_mut().enumerate() {
                    let (from, to) = (self.edges[b], self.edges[b + 1].max(self.edges[b] + 1));
                    let sum: f32 = buf[from..to].iter().map(|c| c.norm_sqr()).sum();
                    *band = (sum / (to - from) as f32 + 1e-9).ln();
                }
                let (mut bits, mut sure) = (0u32, 0u32);
                for b in 0..BANDS - 1 {
                    let moved = (bands[b] - bands[b + 1]) - (last[b] - last[b + 1]);
                    bits |= u32::from(moved > 0.0) << b;
                    sure |= u32::from(moved.abs() > SURE) << b;
                }
                last = bands;
                Moment {
                    bits,
                    sure,
                    heard: power / WINDOW as f32 > SILENCE,
                }
            })
            .collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Something like music: a new chord every quarter of a second, chosen by `seed`.
    pub(crate) fn music(seed: u64, seconds: f32) -> Vec<i16> {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut out = Vec::with_capacity((seconds * RATE as f32) as usize);
        let mut chord = [0f32; 6];
        for i in 0..(seconds * RATE as f32) as usize {
            if i % (RATE / 4) == 0 {
                for hz in &mut chord {
                    *hz = 300.0 + (next() % 2700) as f32;
                }
            }
            let t = i as f32 / RATE as f32;
            let x: f32 = chord
                .iter()
                .map(|hz| (hz * t * std::f32::consts::TAU).sin())
                .sum();
            out.push((x * 2500.0) as i16);
        }
        out
    }

    /// The share of the bits both are sure of that differ.
    fn apart(a: &[Moment], b: &[Moment]) -> f32 {
        let (mut far, mut of) = (0, 0);
        for (x, y) in a.iter().zip(b) {
            let both = x.sure & y.sure;
            far += ((x.bits ^ y.bits) & both).count_ones();
            of += both.count_ones();
        }
        far as f32 / of as f32
    }

    #[test]
    fn a_quieter_noisier_copy_prints_nearly_the_same_and_other_music_does_not() {
        let printer = Printer::default();
        let song = music(1, 20.0);
        let mut noise = 7u32;
        let copy: Vec<i16> = song
            .iter()
            .map(|x| {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                x / 3 + ((noise >> 24) as i16 - 128)
            })
            .collect();
        let (a, b) = (printer.print(&song), printer.print(&copy));
        let other = printer.print(&music(2, 20.0));
        assert_eq!(a.len(), 200);
        assert!(apart(&a, &b) < 0.15, "a copy: {}", apart(&a, &b));
        assert!(
            apart(&a, &other) > 0.42,
            "other music: {}",
            apart(&a, &other)
        );
    }

    #[test]
    fn silence_is_marked_as_nothing_heard() {
        let mut sound = vec![0i16; RATE * 2];
        sound.extend(music(3, 2.0));
        let print = Printer::default().print(&sound);
        assert!(!print[5].heard && !print[15].heard);
        assert!(print[25].heard && print[35].heard);
    }
}
