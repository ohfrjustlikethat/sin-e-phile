# Phase 23 — learning notes

## 1. What we built

- **Who is on screen** (23.0 to 23.3, ADR-0064): pausing a film names the actors in the frame, on a Tier 2 PC that has
  fetched the 39 MB of models. Faces are found (YuNet), turned upright, turned into 128 numbers each (SFace), and
  compared with the numbers of the film's own cast's published photos.
- **The pause screen by D-pad**: Down walks from Resume to the people on screen and the cast, A opens someone's films,
  B comes back to them.
- **An evaluation of it** (`tools/eval/src/faces.rs`): 440 captioned film stills, with every still also compared with
  casts it cannot contain.
- **Subtitles made on this PC** (23.4, D100): Whisper listens to a film and writes timed subtitles while it plays; a
  language other than English is put into English (`docs/specs/made-subtitles.md`).
- **More, in the player, without a pad**: the full panel (find, load, make subtitles, timing, speed, picture) had no way
  in from the mouse or keyboard.

## 2. Why

- **Finding a face and knowing whose it is are two problems, so two models**: the first says where, the second is only
  ever shown one upright face at a time.
- **The question asked is small on purpose**: "is this one of these twenty people?", never "who is this?". It is easier
  to get right, and it is the only version of the feature that is not a surveillance tool.
- **A wrong name is worse than none**, so the threshold comes from measuring wrong names, and what it costs (it names
  one person in three) is written beside it.
- **Whisper invents words over music.** Its own confidence and its repeating itself gave it away better than a separate
  speech detector did.
- **Labels are part of the measurement.** Most of the first "wrong names" were right: the stills' labels had left people out.

## 3. New concepts

- **Face detection with anchors on grids of three sizes** — `crates/faces/src/detect.rs:120`.
- **Non-maximum suppression: many boxes on one face, the surest kept** — `crates/faces/src/detect.rs:161`.
- **A similarity transform by least squares, in closed form** — `crates/faces/src/align.rs:33`.
- **Averaging samples when shrinking a picture (aliasing)** — `crates/faces/src/align.rs:90`.
- **Embeddings again, of faces: cosine likeness of unit vectors** — `crates/faces/src/matching.rs:54`.
- **A threshold and a lead: sure, and surer than of anyone else** — `crates/faces/src/matching.rs:68`.
- **A time budget checked between steps (`until: Option<Instant>`)** — `crates/faces/src/lib.rs:116`.
- **A log-mel spectrogram: sound as a picture** — `crates/whisper/src/mel.rs`.
- **An autoregressive decoder with its keys and values fed back** — `crates/whisper/src/timed.rs` (`step`).
- **Constrained decoding: rules on which token may come next** — `crates/whisper/src/timed.rs:45`.
- **Generic over a trait, so the slow model can be a script in a test (`impl Ears`)** — `crates/whisper/src/film.rs:45`.
- **`as_chunks`: a slice as arrays of a fixed size, with no bounds to check** — `crates/whisper/src/film.rs`.
- **A child process as a stream (`Stdio::piped`), stopped by killing it** — `src-tauri/src/commands/made.rs`.
- **A discriminated prop rather than two buttons: one element through every state keeps focus** —
  `src/features/player/MadeHere.tsx`.

## 4. The five questions

1. The recogniser gives 128 numbers for a face and never a name. How does the app get from the numbers to "Cyd
   Charisse", and why does it need a photo from somewhere else to do it?
2. Why is a likeness of 0.45 the rule and not 0.40, when 0.40 names a fifth more people correctly?
3. Every still is also compared with the casts of 192 other films. What does that measure that the still's own film
   cannot, and why does it give so many more chances to be wrong?
4. Whisper wrote "Thank you." over music where nobody spoke. Why would a speech model do that, and which two signs let
   the app drop it without a second model?
5. The subtitles are made from where the viewer is, then the part before. What would go wrong, for the person watching,
   if it simply started at the beginning?
