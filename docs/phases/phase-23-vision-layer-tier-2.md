# Phase 23 — Vision Layer (Tier 2)

**Status:** complete · **Depends on:** 11 · **Sessions:** 1–2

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
- [x] **23.5** Close: learning note, HOW_IT_WORKS, README, the pause panel's screenshots looked at, regression check, merge and tag phase-23.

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
- **23.5** Close: learning note, HOW_IT_WORKS, README, the pause panel's screenshots looked at, regression  · `051e243`

<!-- closed: written at phase end -->

---

## Outcome

**Complete.** Merged as `f6e578a`.

### Evidence per criterion

**E1** — Correct identification on a hand-checked set of 50 paused frames across varied films, lighting, and eras.

> `eval faces --report` (553069b, docs/eval-results.md Phase 23): 50 captioned stills, 1910 to 2025, labels from Commons' structured data and captions: 13 people named, all 13 correct, 0 wrong. RECALL IS LOW and said so: 58 of the 71 captioned people were not named (8 have no portrait); on the 193 wide stills 93 of 266 were (known debt D106). Real window: The Band Wagon's trailer frame paused at 8 s, all five named in the caption's order.

**E2** — The pass never blocks the UI and never exceeds 400 ms.

> `eval faces`: median 22 to 27 ms, slowest 237 ms over 243 stills. The pass runs off the UI thread and is abandoned at 400 ms (crates/faces/src/on_screen.rs BUDGET; test time_that_has_run_out_abandons_the_pass).

**E3** — Wrong identifications are rarer than 2% — below-threshold matches show nothing rather than guessing.

> `eval faces --wide`: 1 wrong of 94 names said (1.1%) on 193 stills of films and people not in the tuning set; test set 0 of 13. Strangers: 64 of 61,431 faces named against casts they cannot be in (0.10%).

**E4** — Tier 0 and Tier 1 users see a well-designed cast panel with no hint anything is missing.

> PlayerScreen.test.tsx 'who is on screen (Phase 23)' (nothing asked and no heading on a slower PC), WhoIsOnScreen.test.tsx and MadeSubtitles.test.tsx (no setting, and Settings' search does not find it). Real window without the models: the pause screen is the cast list alone, looked at 2026-12-26.

**E5** — Models are optional and the app is fully functional without them.

> Models fetched only by a button that states 39 MB (and 252 MB for made subtitles); without them the real app paused with the full cast list and asked Wikimedia for nothing (app.log, 2026-12-26). Controller flow: 165 checks by pad alone, 0 failed (793e580 and its test).

### Debt incurred

- **D106** WHO IS ON SCREEN NAMES ABOUT ONE PERSON IN THREE (docs/eval-results.md Phase 23): right when it speaks (1 wrong in 94) but usually silent, because the only photo of a cast member is one portrait, often from another decade. The lever most likely to lift it: the film's own faces as extra references. While a film plays, look at a keyframe every so often; a face surely named (0.5 or more) becomes one more photo of that person for this film only, in memory, so the same person at the same age and in the same light is then compared with themselves. Needs ADR-0064 amended (numbers from frames held in memory until the film closes) and a labelled set with several stills a film to measure it. Phase 24's background passes over a film's picture are the natural place to sample frames; decided there.
- **D107** SEARCH WITHOUT THE MEANING FILES IS SLOW FOR A SENTENCE (found by Phase 23's regression check; older than it). A copy with no meaning files (a plain build before ADR-0050's download) answers a descriptive query from the words alone: the keyword half wants every word, finds nothing, and the typo tier (crates/persistence/src/repositories/search.rs, `fuzzy`) ORs every trigram of the sentence over the whole catalogue: p50 872 ms, p95 1,283 ms against E1's 80 ms, and the answers are noise. Plan (Phase 24): the typo tier only for what could be a title (few words), and for a longer query the rarest words by themselves (FTS5 vocabulary counts), so it is fast and says something sensible; measured by `eval search` with the meaning files moved away.

### Next phase starts by

Phase 24, 24.3 (sound and subtitles): on branch phase/24-binge-intelligence finish `crates/subtitles/src/plan.rs` (Before, second, Stream) and its commands in `src-tauri/src/commands/subtitles.rs`, then night mode in `crates/player/src/player.rs`.
