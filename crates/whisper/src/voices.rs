//! Where in a film someone may be speaking (D100): subtitle alignment's detector, in this crate's steps.
//!
//! It goes by loudness that rises and falls as syllables do, so it lets some music and engines through. That is the
//! right way to err: what is not speech is caught afterwards by how unsure the model is of it (`film::believed`), where
//! a voice it missed would be lost. A trained detector (Silero's) was tried and gained nothing after that rule.

/// Samples (at 16 kHz) in one step: 32 ms.
pub const STEP: usize = 512;

/// Says of each step of sound, in order, whether someone may be speaking in it.
pub trait Voices {
    /// `samples`: whole steps, following on from the last call's.
    fn next(&mut self, samples: &[f32]) -> Vec<bool>;
}

/// `subtitle_align::vad`.
pub struct Syllables;

impl Voices for Syllables {
    fn next(&mut self, samples: &[f32]) -> Vec<bool> {
        let trace = subtitle_align::vad::speech(samples, 16_000);
        let frame = 16 * subtitle_align::vad::FRAME_MS as usize;
        (0..samples.len() / STEP)
            .map(|step| {
                let from = step * STEP / frame;
                let to = ((step + 1) * STEP).div_ceil(frame).min(trace.len());
                trace[from.min(to)..to].contains(&true)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_is_found_in_its_own_steps() {
        // Four seconds: quiet, then a tone broken into syllables, then quiet.
        let samples: Vec<f32> = (0..125 * STEP)
            .map(|i| {
                let t = i as f32 / 16_000.0;
                let on = (1.5..2.5).contains(&t) && (t * 5.0).fract() < 0.6;
                if on {
                    0.4 * (t * 700.0 * std::f32::consts::TAU).sin()
                } else {
                    0.0
                }
            })
            .collect();
        let steps = Syllables.next(&samples);
        assert_eq!(steps.len(), 125);
        let first = steps.iter().position(|s| *s).unwrap();
        let last = steps.iter().rposition(|s| *s).unwrap();
        assert!(
            (45..50).contains(&first) && (72..80).contains(&last),
            "{first} {last}"
        );
    }
}
