//! Choosing each next token, greedily, as Whisper's English model is meant to be decoded without timestamps.
//!
//! The prompt is the start of a transcript and "no timestamps" (the model's `forced_decoder_ids`). Each step takes the
//! most likely token among the text tokens and the end of the text, with the model's own suppress list masked
//! (`generation_config.json`: symbols that are never words on their own), and, on the first step only, a blank or an
//! immediate end. Every special token above the end of the text (languages, tasks, timestamps) is out: this is
//! transcription of English, nothing else.

/// `<|endoftext|>`: the transcript is done.
pub const END: u32 = 50256;
/// `<|startoftranscript|>`.
pub const START: u32 = 50257;
/// `<|notimestamps|>`.
pub const NO_TIMESTAMPS: u32 = 50362;
/// The prompt the English model takes.
pub const PROMPT: [u32; 2] = [START, NO_TIMESTAMPS];

/// `generation_config.json`'s `suppress_tokens` for whisper-base.en.
pub const SUPPRESS: [u32; 90] = [
    1, 2, 7, 8, 9, 10, 14, 25, 26, 27, 28, 29, 31, 58, 59, 60, 61, 62, 63, 90, 91, 92, 93, 357,
    366, 438, 532, 685, 705, 796, 930, 1058, 1220, 1267, 1279, 1303, 1343, 1377, 1391, 1635, 1782,
    1875, 2162, 2361, 2488, 3467, 4008, 4211, 4600, 4808, 5299, 5855, 6329, 7203, 9609, 9959,
    10563, 10786, 11420, 11709, 11907, 13163, 13697, 13700, 14808, 15306, 16410, 16791, 17992,
    19203, 19510, 20724, 22305, 22935, 27007, 30109, 30420, 33409, 34949, 40283, 40493, 40549,
    47282, 49146, 50257, 50357, 50358, 50359, 50360, 50361,
];

/// `begin_suppress_tokens`: a blank (220) or an immediate end, on the first step.
pub const BEGIN_SUPPRESS: [u32; 2] = [220, END];

/// The next token from one position's logits; `step` counts tokens generated so far.
pub fn next(logits: &[f32], step: usize) -> u32 {
    let allowed = (END as usize + 1).min(logits.len());
    let mut best = (END, f32::NEG_INFINITY);
    for (id, &score) in logits[..allowed].iter().enumerate() {
        let id = id as u32;
        if SUPPRESS.contains(&id) || (step == 0 && BEGIN_SUPPRESS.contains(&id)) {
            continue;
        }
        if score > best.1 {
            best = (id, score);
        }
    }
    best.0
}

/// The longest phrase whose repeating counts as stuck.
const LOOP_MAX: usize = 8;

/// When the tokens end in a phrase (one to `LOOP_MAX` tokens) said three times over, a greedy decoder's way of getting
/// stuck ("Xi Jinping, Xi Jinping, Xi Jinping" for a title it could not hear): how many tokens to keep, the phrase
/// once.
pub fn looping(tokens: &[u32]) -> Option<usize> {
    (1..=LOOP_MAX).find_map(|k| {
        let n = tokens.len();
        if n < 3 * k {
            return None;
        }
        let tail = &tokens[n - k..];
        (tokens[n - 2 * k..n - k] == *tail && tokens[n - 3 * k..n - 2 * k] == *tail)
            .then_some(n - 2 * k)
    })
}

/// Whether to stop: the end, or stuck in a loop.
pub fn stuck_or_done(tokens: &[u32]) -> bool {
    tokens.last() == Some(&END) || looping(tokens).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn logits(high: &[(u32, f32)]) -> Vec<f32> {
        let mut l = vec![0f32; 51_864];
        for &(id, v) in high {
            l[id as usize] = v;
        }
        l
    }

    #[test]
    fn the_likeliest_text_token_wins() {
        assert_eq!(next(&logits(&[(464, 5.0), (1000, 3.0)]), 1), 464);
    }

    #[test]
    fn suppressed_and_special_tokens_never_win() {
        // A suppressed symbol, a timestamp and a language token, each likelier than the word.
        let l = logits(&[(1, 9.0), (50400, 9.0), (50259, 9.0), (464, 2.0)]);
        assert_eq!(next(&l, 1), 464);
    }

    #[test]
    fn the_first_step_is_never_a_blank_or_the_end() {
        let l = logits(&[(220, 9.0), (END, 8.0), (464, 1.0)]);
        assert_eq!(next(&l, 0), 464);
        assert_eq!(next(&l, 1), 220, "after the first step a blank may come");
    }

    #[test]
    fn it_stops_at_the_end_or_when_stuck() {
        assert!(stuck_or_done(&[464, END]));
        assert!(stuck_or_done(&[7, 9, 9, 9]));
        assert!(!stuck_or_done(&[464, 3290, 9]));
        assert!(!stuck_or_done(&[9, 9]), "a word said twice is not a loop");
    }

    #[test]
    fn a_phrase_said_three_times_is_kept_once() {
        // "Xi Jinping," three times over, after one word: keep the word and the phrase once.
        let said = [100, 1, 2, 3, 1, 2, 3, 1, 2, 3];
        assert_eq!(looping(&said), Some(4));
        assert_eq!(
            looping(&[100, 1, 2, 3, 1, 2, 3]),
            None,
            "twice is not yet stuck"
        );
    }
}
