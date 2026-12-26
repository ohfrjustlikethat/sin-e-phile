//! Half a minute of film heard with the times of its phrases, for subtitles (D100).
//!
//! What a spoken title does not need and a film does: the decoder with its memory (the "merged" export takes the last
//! step's keys and values back, so each token costs one step and not the whole sequence again), and Whisper's own
//! timestamps. Asked for them, the model writes `<|0.00|> words <|2.40|><|2.40|> more words <|5.00|>`: a time token
//! every 0.02 s of the window. [`Marks::next`] holds it to that shape, by the rules OpenAI's decoder uses.

use std::path::Path;

use ort::session::builder::GraphOptimizationLevel;
use ort::session::{Session, SessionInputValue};
use ort::value::{DynValue, Tensor, TensorRef, ValueType};

use crate::{decode, mel, WhisperError};

/// Seconds between two of the model's time tokens.
pub const TICK: f32 = 0.02;
/// The first phrase starts within a second of the window: the window is cut to start at speech.
const FIRST_WITHIN: u32 = 50;
/// The most tokens the decoder can write for one window.
const MOST: usize = 224;

/// The model's own tokens that are not words, read from its tokenizer: the English and the many-language models number
/// them differently.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marks {
    pub end: u32,
    pub start: u32,
    /// `<|0.00|>`; the last time token is `<|30.00|>`, 1,500 later.
    pub zero: u32,
    /// Symbols that are never words on their own (`generation_config.json`), sorted.
    pub never: Vec<u32>,
}

impl Marks {
    fn time(&self, token: u32) -> bool {
        token >= self.zero
    }

    /// The next token and its log probability, from one step's scores and what has been said since the prompt.
    ///
    /// Times come in pairs around words: after a lone time comes a word or the end's pair, after a pair a word; they
    /// never go back; the first token is a time. And when the time tokens together are likelier than any one word, a
    /// time it is, though no single one may win on its own.
    pub fn next(&self, scores: &[f32], said: &[u32]) -> (u32, f32) {
        let mut scores = scores.to_vec();
        let out = f32::NEG_INFINITY;
        let (end, zero) = (self.end as usize, (self.zero as usize).min(scores.len()));
        for id in &self.never {
            if let Some(s) = scores.get_mut(*id as usize) {
                *s = out;
            }
        }
        // Languages, tasks and the rest: everything between the end of the text and the first time.
        scores[end + 1..zero].fill(out);

        let last = said.last().is_some_and(|t| self.time(*t));
        let before = said.len() < 2 || self.time(said[said.len() - 2]);
        if said.is_empty() {
            scores[..zero].fill(out);
            let late = (zero + FIRST_WITHIN as usize + 1).min(scores.len());
            scores[late..].fill(out);
        } else if last && before {
            scores[zero..].fill(out);
        } else if last {
            scores[..end].fill(out);
        }
        if let Some(latest) = said.iter().rev().find(|t| self.time(**t)) {
            // The second of a pair may repeat its time; a phrase may not end where it began.
            let from = if last && !before {
                *latest
            } else {
                *latest + 1
            };
            let to = (from as usize).clamp(zero, scores.len());
            scores[zero..to].fill(out);
        }

        let most = scores.iter().copied().fold(out, f32::max);
        let total: f32 = scores.iter().map(|s| (s - most).exp()).sum();
        let times: f32 = scores[zero..].iter().map(|s| (s - most).exp()).sum();
        let word = scores[..zero].iter().copied().fold(out, f32::max);
        if times > (word - most).exp() {
            scores[..zero].fill(out);
        }
        let (id, score) = scores
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(i, s)| (i as u32, *s))
            .unwrap_or((self.end, out));
        (id, score - most - total.ln())
    }

    /// The phrases in what was said (each token with its log probability): their words between two times, in seconds
    /// from the window's start, and how sure of them the model was. A last phrase with no second time (cut off, or
    /// stopped for repeating itself) is not one.
    pub fn phrases(&self, said: &[(u32, f32)]) -> Vec<(f32, f32, Vec<u32>, f32)> {
        let mut out = Vec::new();
        let mut from: Option<f32> = None;
        let (mut words, mut sure): (Vec<u32>, f32) = (Vec::new(), 0.0);
        for &(t, s) in said {
            if self.time(t) {
                let at = (t - self.zero) as f32 * TICK;
                match from {
                    Some(start) if !words.is_empty() => {
                        let mean = sure / words.len() as f32;
                        out.push((start, at.max(start), std::mem::take(&mut words), mean));
                        (from, sure) = (None, 0.0);
                    }
                    _ => from = Some(at),
                }
            } else if t < self.end {
                words.push(t);
                sure += s;
            }
        }
        out
    }
}

/// What was heard in one window.
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub phrases: Vec<Phrase>,
    /// It began repeating itself: what came before that is kept, what came after is not known.
    pub stuck: bool,
}

/// Seconds from the window's start.
#[derive(Debug, Clone, PartialEq)]
pub struct Phrase {
    pub start: f32,
    pub end: f32,
    pub text: String,
    /// The mean log probability of its words: near 0 when sure, under -1 when guessing.
    pub sureness: f32,
}

/// What to write down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    /// The words as spoken.
    Transcribe,
    /// English, whatever is spoken (the many-language models only).
    Translate,
}

pub struct Timed {
    encoder: Session,
    decoder: Session,
    tokenizer: tokenizers::Tokenizer,
    marks: Marks,
    /// What the model is told first: that a transcript starts, and for one of many languages, which and what to do.
    prompt: Vec<i64>,
    /// The decoder's memory: each input's name, its output's, its heads and their size.
    memory: Vec<(String, String, i64, i64)>,
    /// The languages it knows, by their token (`en`, `fr`): none for an English model.
    languages: Vec<(u32, String)>,
    /// While it is deciding which is spoken ([`Self::expect_any`]): how likely each has been, and how many windows
    /// more it listens to.
    sums: Vec<f32>,
    left: usize,
}

/// How many windows of speech decide a film's language: its opening may be a song, or another country.
const ENOUGH: usize = 6;

/// Add how likely `scores` make each of `ids` (among themselves) to `sums`, and return the likeliest so far.
fn likeliest(sums: &mut [f32], scores: &[f32], ids: &[u32]) -> Option<usize> {
    let of = |id: &u32| scores.get(*id as usize).copied().unwrap_or(f32::MIN);
    let most = ids.iter().map(of).fold(f32::MIN, f32::max);
    let all: f32 = ids.iter().map(|id| (of(id) - most).exp()).sum();
    for (sum, id) in sums.iter_mut().zip(ids) {
        *sum += (of(id) - most).exp() / all;
    }
    (0..sums.len()).max_by(|a, b| sums[*a].total_cmp(&sums[*b]))
}

impl Timed {
    /// Load the model in `dir`, to run on `threads` of the PC's threads.
    pub fn load(dir: &Path, threads: usize) -> Result<Self, WhisperError> {
        let fail = |path: &Path, e: &dyn std::fmt::Display| WhisperError::Load {
            path: path.display().to_string(),
            message: e.to_string(),
        };
        let session = |name: &str| {
            let path = dir.join(name);
            Session::builder()
                .map_err(|e| fail(&path, &e))?
                .with_optimization_level(GraphOptimizationLevel::Level3)
                .map_err(|e| fail(&path, &e))?
                .with_intra_threads(threads)
                .map_err(|e| fail(&path, &e))?
                .commit_from_file(&path)
                .map_err(|e| fail(&path, &e))
        };
        let path = dir.join("tokenizer.json");
        let tokenizer = tokenizers::Tokenizer::from_file(&path).map_err(|e| fail(&path, &e))?;
        let id = |names: &[&str]| {
            names
                .iter()
                .find_map(|n| tokenizer.token_to_id(n))
                .ok_or_else(|| fail(&path, &format!("no {} token", names[0])))
        };
        let marks = Marks {
            end: id(&["<|endoftext|>"])?,
            start: id(&["<|startoftranscript|>"])?,
            zero: id(&["<|notimestamps|>"])? + 1,
            never: never(dir).unwrap_or_else(|| decode::SUPPRESS.to_vec()),
        };
        let decoder = session("decoder_model_merged_quantized.onnx")?;
        let memory = decoder
            .inputs()
            .iter()
            .filter(|i| i.name().starts_with("past_key_values."))
            .filter_map(|i| match i.dtype() {
                ValueType::Tensor { shape, .. } => Some((
                    i.name().to_string(),
                    i.name().replacen("past_key_values", "present", 1),
                    *shape.get(1)?,
                    *shape.get(3)?,
                )),
                _ => None,
            })
            .collect();
        Ok(Self {
            encoder: session("encoder_model_quantized.onnx")?,
            decoder,
            tokenizer,
            prompt: vec![i64::from(marks.start)],
            marks,
            memory,
            languages: languages(dir).unwrap_or_default(),
            sums: Vec::new(),
            left: 0,
        })
    }

    /// For a model of many languages: the one spoken (`en`, `fr`), and what to write.
    pub fn expect(&mut self, language: &str, task: Task) -> Result<(), WhisperError> {
        let id = |name: String| {
            self.tokenizer
                .token_to_id(&name)
                .map(i64::from)
                .ok_or(WhisperError::Inference(format!(
                    "this speech model has no {name}"
                )))
        };
        let task = match task {
            Task::Transcribe => "transcribe",
            Task::Translate => "translate",
        };
        self.prompt = vec![
            i64::from(self.marks.start),
            id(format!("<|{language}|>"))?,
            id(format!("<|{task}|>"))?,
        ];
        Ok(())
    }

    /// For a model of many languages and a film that does not say which it is in: the model decides from the first
    /// [`ENOUGH`] windows, more sure with each. English is written as spoken, anything else in English.
    pub fn expect_any(&mut self) -> Result<(), WhisperError> {
        if self.languages.is_empty() {
            return Err(WhisperError::Inference(
                "this speech model knows one language".into(),
            ));
        }
        self.sums = vec![0.0; self.languages.len()];
        self.left = ENOUGH;
        Ok(())
    }

    fn listen_for_language(&mut self, hidden: &DynValue) -> Result<(), WhisperError> {
        if self.left == 0 {
            return Ok(());
        }
        self.left -= 1;
        let scores = self.step(hidden, &mut self.blank()?, &[self.marks.start.into()], true)?;
        let ids: Vec<u32> = self.languages.iter().map(|l| l.0).collect();
        let Some(best) = likeliest(&mut self.sums, &scores, &ids) else {
            return Ok(());
        };
        let language = self.languages[best].1.clone();
        let task = if language == "en" {
            Task::Transcribe
        } else {
            Task::Translate
        };
        self.expect(&language, task)
    }

    /// The decoder's memory before the first step: one blank step of each shape, which the model is told to ignore.
    fn blank(&self) -> Result<Vec<DynValue>, WhisperError> {
        self.memory
            .iter()
            .map(|(_, _, heads, size)| {
                let blank = vec![0f32; (heads * size) as usize];
                Tensor::from_array(([1, *heads, 1, *size], blank)).map(|t| t.into_dyn())
            })
            .collect::<Result<_, _>>()
            .map_err(|e: ort::Error| WhisperError::Inference(e.to_string()))
    }

    /// Give the decoder `feed`, keep what it remembers, and return how likely each word is to come next.
    fn step(
        &mut self,
        hidden: &DynValue,
        memory: &mut [DynValue],
        feed: &[i64],
        first: bool,
    ) -> Result<Vec<f32>, WhisperError> {
        let map = |e: ort::Error| WhisperError::Inference(e.to_string());
        let mut inputs: Vec<(&str, SessionInputValue)> = vec![
            (
                "input_ids",
                Tensor::from_array(([1, feed.len() as i64], feed.to_vec()))
                    .map_err(map)?
                    .into(),
            ),
            ("encoder_hidden_states", hidden.into()),
            (
                "use_cache_branch",
                Tensor::from_array(([1_i64], vec![!first]))
                    .map_err(map)?
                    .into(),
            ),
        ];
        for ((name, _, _, _), value) in self.memory.iter().zip(memory.iter()) {
            inputs.push((name, value.into()));
        }
        let mut out = self.decoder.run(inputs).map_err(map)?;
        let last = {
            let (shape, scores) = out["logits"].try_extract_tensor::<f32>().map_err(map)?;
            let words = *shape.last().unwrap_or(&0) as usize;
            if words == 0 || scores.len() < words {
                return Err(WhisperError::Inference("the decoder gave no scores".into()));
            }
            scores[scores.len() - words..].to_vec()
        };
        for ((_, name, _, _), value) in self.memory.iter().zip(memory) {
            // What it remembers of the sound does not change after the first step, and comes back empty.
            if first || name.contains(".decoder.") {
                if let Some(kept) = out.remove(name) {
                    *value = kept;
                }
            }
        }
        Ok(last)
    }

    /// The phrases spoken in `samples` (16 kHz mono, -1..1, at most 30 s).
    pub fn hear(&mut self, samples: &[f32]) -> Result<Heard, WhisperError> {
        let map = |e: ort::Error| WhisperError::Inference(e.to_string());
        let features = mel::log_mel(samples);
        let shape = [1_i64, mel::N_MELS as i64, mel::N_FRAMES as i64];
        let mut encoded = self
            .encoder
            .run(ort::inputs!["input_features" => TensorRef::from_array_view((shape, features.as_slice())).map_err(map)?])
            .map_err(map)?;
        let name = encoded.keys().next().unwrap_or_default().to_string();
        let hidden = encoded
            .remove(&name)
            .ok_or_else(|| WhisperError::Inference("the encoder gave nothing".into()))?;
        drop(encoded);

        self.listen_for_language(&hidden)?;
        let mut memory = self.blank()?;
        let mut said: Vec<u32> = Vec::new();
        let mut sure: Vec<f32> = Vec::new();
        let mut feed = self.prompt.clone();
        let mut stuck = false;
        while said.len() < MOST {
            let scores = self.step(&hidden, &mut memory, &feed, said.is_empty())?;
            let (token, likely) = self.marks.next(&scores, &said);
            sure.push(likely);
            said.push(token);
            if token == self.marks.end {
                break;
            }
            if let Some(keep) = decode::looping(&said) {
                said.truncate(keep);
                stuck = true;
                break;
            }
            feed = vec![i64::from(token)];
        }
        let phrases = self
            .marks
            .phrases(&said.iter().copied().zip(sure).collect::<Vec<_>>())
            .into_iter()
            .map(|(start, end, words, sureness)| {
                Ok(Phrase {
                    start,
                    end,
                    text: self
                        .tokenizer
                        .decode(&words, true)
                        .map_err(|e| WhisperError::Inference(e.to_string()))?
                        .trim()
                        .to_string(),
                    sureness,
                })
            })
            .collect::<Result<_, WhisperError>>()?;
        Ok(Heard { phrases, stuck })
    }
}

/// What the model's folder says of it (`generation_config.json`).
fn config(dir: &Path) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(dir.join("generation_config.json")).ok()?;
    serde_json::from_str(&text).ok()
}

/// The model's `suppress_tokens`, where its folder has them.
fn never(dir: &Path) -> Option<Vec<u32>> {
    let all = config(dir)?;
    let ids = all.get("suppress_tokens")?.as_array()?;
    Some(
        ids.iter()
            .filter_map(|v| v.as_u64())
            .map(|v| v as u32)
            .collect(),
    )
}

/// The languages a many-language model knows (`lang_to_id`: `"<|en|>": 50259`).
fn languages(dir: &Path) -> Option<Vec<(u32, String)>> {
    let all = config(dir)?;
    let ids = all.get("lang_to_id")?.as_object()?;
    Some(
        ids.iter()
            .filter_map(|(name, id)| {
                let code = name.strip_prefix("<|")?.strip_suffix("|>")?;
                Some((id.as_u64()? as u32, code.to_string()))
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small vocabulary: words 0 to 9, the end 10, specials 11 and 12, "no times" 13, then the times.
    fn marks() -> Marks {
        Marks {
            end: 10,
            start: 11,
            zero: 14,
            never: vec![3],
        }
    }
    fn scores(high: &[(u32, f32)]) -> Vec<f32> {
        let mut s = vec![0f32; 14 + 1501];
        for &(id, v) in high {
            s[id as usize] = v;
        }
        s
    }
    const AT: fn(u32) -> u32 = |t| 14 + t;

    #[test]
    fn a_film_s_language_is_what_most_of_its_speech_is_in() {
        // Three languages at tokens 1, 2 and 3; token 0 is a word, and its score is no language's.
        let ids = [1, 2, 3];
        let mut sums = vec![0.0; 3];
        // It opens in the second, not very surely...
        assert_eq!(likeliest(&mut sums, &[9.0, 1.0, 1.5, -2.0], &ids), Some(1));
        // ...and then the first is spoken, surely.
        assert_eq!(likeliest(&mut sums, &[9.0, 5.0, 0.0, -2.0], &ids), Some(0));
        assert!(
            (sums.iter().sum::<f32>() - 2.0).abs() < 1e-4,
            "each window counts once"
        );
        assert_eq!(likeliest(&mut [], &[1.0], &[]), None);
    }

    #[test]
    fn the_first_token_is_a_time_within_a_second() {
        let s = scores(&[(1, 90.0), (AT(400), 80.0), (AT(12), 40.0)]);
        assert_eq!(marks().next(&s, &[]).0, AT(12));
    }

    #[test]
    fn times_pair_around_words_and_never_go_back() {
        let m = marks();
        // A phrase has begun: a word, however likely another time.
        let s = scores(&[(AT(60), 90.0), (2, 30.0)]);
        assert_eq!(m.next(&s, &[AT(0)]).0, 2);
        // It has ended: a time or the end, never a word.
        let s = scores(&[(2, 90.0), (AT(50), 30.0)]);
        assert_eq!(m.next(&s, &[AT(0), 2, AT(50)]).0, AT(50));
        // And never before the last one.
        let s = scores(&[(AT(20), 90.0), (AT(70), 30.0)]);
        assert_eq!(m.next(&s, &[AT(0), 2, AT(50), AT(50), 4]).0, AT(70));
        // A phrase of no length would show for no time.
        let s = scores(&[(AT(50), 90.0), (AT(51), 30.0)]);
        assert_eq!(m.next(&s, &[AT(50), 2]).0, AT(51));
    }

    #[test]
    fn times_that_are_likelier_together_win() {
        // No one time beats the word, but there are fifteen hundred of them.
        let mut s = scores(&[(2, 5.0)]);
        s[14..].fill(1.0);
        s[AT(9) as usize] = 1.5;
        assert_eq!(marks().next(&s, &[AT(0), 4]).0, AT(9));
        // Where the times are nowhere, the word.
        let mut s = scores(&[(2, 5.0)]);
        s[14..].fill(-20.0);
        let (token, sure) = marks().next(&s, &[AT(0), 4]);
        assert_eq!(token, 2);
        assert!(sure < 0.0 && sure > -0.1, "{sure}");
    }

    #[test]
    fn symbols_and_specials_are_never_said() {
        let mut s = scores(&[(3, 90.0), (12, 80.0), (4, 10.0)]);
        s[14..].fill(-20.0);
        assert_eq!(marks().next(&s, &[AT(0), 4]).0, 4);
    }

    #[test]
    fn phrases_are_the_words_between_two_times() {
        let m = marks();
        let sure = |said: &[u32]| said.iter().map(|t| (*t, -(*t as f32))).collect::<Vec<_>>();
        let said = [AT(0), 1, 2, AT(100), AT(150), 4, AT(200), AT(200), 5, 10];
        assert_eq!(
            m.phrases(&sure(&said)),
            [(0.0, 2.0, vec![1, 2], -1.5), (3.0, 4.0, vec![4], -4.0)],
            "the last has no end, so it is not one; how sure is of its words, not its times"
        );
        assert!(m.phrases(&sure(&[AT(0), 10])).is_empty());
    }
}
