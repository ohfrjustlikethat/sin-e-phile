//! When a spoken search has ended (D100, Whisper's voice key): the microphone is read in 30 ms pieces; speech is a
//! piece well above the room's own level, and the search is over once speech has been followed by 0.8 s of quiet.
//! The room's level is learnt from the first 0.3 s, before most people start talking, and never taken as lower than
//! a floor, so a silent microphone does not turn every breath into speech.

/// One piece: 30 ms at 16 kHz.
pub const PIECE: usize = 480;
/// The quiet after speech that ends it: 0.8 s.
pub const QUIET_PIECES: usize = 27;
/// The first 0.3 s, which set the room's level.
pub const ROOM_PIECES: usize = 10;
/// Loudness (RMS) never taken as speech, whatever the room.
pub const FLOOR: f32 = 0.01;

#[derive(Debug, Clone, Default)]
pub struct SpeechEnd {
    pieces: usize,
    room: f32,
    heard: bool,
    quiet: usize,
}

/// What a piece meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    Waiting,
    Speech,
    Quiet,
    /// Speech, then long enough quiet: the search is said.
    Done,
}

pub fn rms(piece: &[f32]) -> f32 {
    if piece.is_empty() {
        return 0.0;
    }
    (piece.iter().map(|s| s * s).sum::<f32>() / piece.len() as f32).sqrt()
}

impl SpeechEnd {
    /// The threshold now: three times the room, at least the floor.
    pub fn threshold(&self) -> f32 {
        (self.room * 3.0).max(FLOOR)
    }

    pub fn piece(&mut self, piece: &[f32]) -> Heard {
        let level = rms(piece);
        self.pieces += 1;
        if self.pieces <= ROOM_PIECES && !self.heard {
            // The room's level, as a running mean of its first pieces; loud ones still count as speech.
            let n = self.pieces as f32;
            if level < self.threshold() || self.pieces == 1 {
                self.room += (level - self.room) / n;
            }
        }
        if level >= self.threshold() {
            self.heard = true;
            self.quiet = 0;
            return Heard::Speech;
        }
        if !self.heard {
            return Heard::Waiting;
        }
        self.quiet += 1;
        if self.quiet >= QUIET_PIECES {
            Heard::Done
        } else {
            Heard::Quiet
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(level: f32) -> Vec<f32> {
        // Deterministic "noise": alternating signs at the level's RMS.
        (0..PIECE)
            .map(|i| if i % 2 == 0 { level } else { -level })
            .collect()
    }

    #[test]
    fn speech_then_quiet_ends_the_search() {
        let mut s = SpeechEnd::default();
        for _ in 0..ROOM_PIECES {
            assert_eq!(s.piece(&noise(0.004)), Heard::Waiting, "the room");
        }
        assert_eq!(s.piece(&noise(0.2)), Heard::Speech);
        for _ in 0..QUIET_PIECES - 1 {
            assert_eq!(s.piece(&noise(0.004)), Heard::Quiet);
        }
        assert_eq!(s.piece(&noise(0.004)), Heard::Done);
    }

    #[test]
    fn a_pause_between_words_is_not_the_end() {
        let mut s = SpeechEnd::default();
        s.piece(&noise(0.2));
        for _ in 0..10 {
            s.piece(&noise(0.0));
        }
        assert_eq!(
            s.piece(&noise(0.2)),
            Heard::Speech,
            "speech again resets the quiet"
        );
        for _ in 0..QUIET_PIECES - 1 {
            assert_ne!(s.piece(&noise(0.0)), Heard::Done);
        }
    }

    #[test]
    fn a_noisy_room_raises_the_threshold_and_a_silent_one_keeps_the_floor() {
        let mut loud = SpeechEnd::default();
        for _ in 0..ROOM_PIECES {
            loud.piece(&noise(0.02));
        }
        assert!((loud.threshold() - 0.06).abs() < 1e-3);
        assert_eq!(
            loud.piece(&noise(0.03)),
            Heard::Waiting,
            "the room's hum is not speech"
        );

        let mut silent = SpeechEnd::default();
        for _ in 0..ROOM_PIECES {
            silent.piece(&noise(0.0));
        }
        assert_eq!(silent.threshold(), FLOOR);
        assert_eq!(
            silent.piece(&noise(0.005)),
            Heard::Waiting,
            "a breath is not speech"
        );
    }

    #[test]
    fn nothing_said_never_ends() {
        let mut s = SpeechEnd::default();
        for _ in 0..200 {
            assert_eq!(s.piece(&noise(0.001)), Heard::Waiting);
        }
    }
}
