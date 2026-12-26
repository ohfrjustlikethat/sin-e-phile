# Phase 23 — Vision Layer (Tier 2)

**Status:** in_progress · **Depends on:** 11 · **Sessions:** 1–2

> The single file a session reads to know what it is doing. Generated from
> `SPEC.md` §15 by `tools/phasedoc/generate.py`. Working file, not a document.

## Goal

The pause overlay knows who is on screen.

## Deliverables

On pause (Tier 2 only): capture the current frame, run face detection, generate embeddings for detected faces, and match against embeddings precomputed from the title's cast photos (Wikidata's portraits on Wikimedia Commons, with no key, and TMDB's with the profile's own key; ADR-0064; only the embeddings are kept, per title, computed lazily on first play). The overlay shows the face cut from the paused frame, never a published photo; the frame is not kept or sent. Show the matched actors prominently in the overlay with character names, with the full cast still available below. All models via ONNX Runtime; a small face detector plus a face-recognition embedding model, both quantised. Strict budget: the whole pass must complete in under 400 ms or it is abandoned and the overlay shows the full cast list. Confidence threshold — showing the wrong actor is worse than showing none. Models are an optional download, not bundled, with a clear size and purpose shown before downloading. Graceful and complete absence on Tier 0 and 1.

## Exit criteria

- [x] **E1** Correct identification on a hand-checked set of 50 paused frames across varied films, lighting, and eras.
- [x] **E2** The pass never blocks the UI and never exceeds 400 ms.
- [x] **E3** Wrong identifications are rarer than 2% — below-threshold matches show nothing rather than guessing.
- [x] **E4** Tier 0 and Tier 1 users see a well-designed cast panel with no hint anything is missing.
- [x] **E5** Models are optional and the app is fully functional without them.

## Subtasks

- [x] **23.0** Plan and decisions: ADR-0064 (YuNet and SFace, openly licensed; the cast's photos from Wikidata and Commons with no key, and from TMDB with the profile's; the overlay shows the face from the frame itself; what the feature never does); SPEC.md section 15 amended to name both photo sources.
- [x] **23.1** crates/faces: finding faces (YuNet's grids read, repeats dropped), one face turned upright (five points, least squares), its 128 numbers (SFace), whose it is (likeness, lead, one face a person), and a title's cast kept as numbers; each rule seen to fail.
- [x] **23.2** The evaluation (E1, E2, E3): captioned stills from Commons as a tuning and a test set, `eval faces`: the rules chosen on the tuning set, 50 hand-checked test stills, thousands of comparisons with strangers, the pass timed.
- [x] **23.3** In the app (E2, E4, E5): the cast's photos gathered in the background at the first play; the pass on pause, off the UI thread, abandoned at 400 ms; On screen at the top of the pause panel; the download in Settings, on Tier 2 only; nothing said of it on Tier 0 and 1.
- [x] **23.4** Subtitles made on this PC (D100): Whisper over a whole film on Tier 2, in the background with progress, when no subtitles are found; timed cues, measured against published subtitles.
- [ ] **23.5** Close: learning note, HOW_IT_WORKS, README, the pause panel's screenshots looked at, regression check, merge and tag phase-23.

## Learning note

Face detection versus face recognition; embeddings again, this time for images; why the confidence threshold matters more than the accuracy number; running ONNX models in Rust.

---

<!-- subtask log: appended during the phase -->

## Work log
- **23.0** Plan and decisions: ADR-0064 (YuNet and SFace, openly licensed; the cast's photos from Wikidata  · `91fa165`
- **23.1** crates/faces: finding faces (YuNet's grids read, repeats dropped), one face turned upright (five · `ef90b1e`
- **23.2** The evaluation (E1, E2, E3): captioned stills from Commons as a tuning and a test set, `eval fac · `553069b`
- **23.3** In the app (E2, E4, E5): the cast's photos gathered in the background at the first play; the pas · `5292a4d`
- **23.4** Subtitles made on this PC (D100): Whisper over a whole film on Tier 2, in the background with pr · `793e580`
