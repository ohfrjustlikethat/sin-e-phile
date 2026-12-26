# Phase 23 — Vision Layer (Tier 2)

**Status:** in_progress · **Depends on:** 11 · **Sessions:** 1–2

> The single file a session reads to know what it is doing. Generated from
> `SPEC.md` §15 by `tools/phasedoc/generate.py`. Working file, not a document.

## Goal

The pause overlay knows who is on screen.

## Deliverables

On pause (Tier 2 only): capture the current frame, run face detection, generate embeddings for detected faces, and match against embeddings precomputed from the title's cast photos (Wikidata's portraits on Wikimedia Commons, with no key, and TMDB's with the profile's own key; ADR-0064; only the embeddings are kept, per title, computed lazily on first play). The overlay shows the face cut from the paused frame, never a published photo; the frame is not written down or sent. Show the matched actors prominently in the overlay with character names, with the full cast still available below. All models via ONNX Runtime; a small face detector plus a face-recognition embedding model, both quantised. Strict budget: the whole pass must complete in under 400 ms or it is abandoned and the overlay shows the full cast list. Confidence threshold — showing the wrong actor is worse than showing none. Models are an optional download, not bundled, with a clear size and purpose shown before downloading. Graceful and complete absence on Tier 0 and 1.

## Exit criteria

- [ ] **E1** Correct identification on a hand-checked set of 50 paused frames across varied films, lighting, and eras.
- [ ] **E2** The pass never blocks the UI and never exceeds 400 ms.
- [ ] **E3** Wrong identifications are rarer than 2% — below-threshold matches show nothing rather than guessing.
- [ ] **E4** Tier 0 and Tier 1 users see a well-designed cast panel with no hint anything is missing.
- [ ] **E5** Models are optional and the app is fully functional without them.

## Subtasks

_none authored yet — write them when the phase is planned._

## Learning note

Face detection versus face recognition; embeddings again, this time for images; why the confidence threshold matters more than the accuracy number; running ONNX models in Rust.

---

<!-- subtask log: appended during the phase -->

## Work log

