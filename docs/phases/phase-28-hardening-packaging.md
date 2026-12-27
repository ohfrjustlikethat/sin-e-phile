# Phase 28 — Hardening, Packaging, and Portfolio Finalisation

**Status:** not_started · **Depends on:** everything · **Sessions:** 2–3

> The single file a session reads to know what it is doing. Generated from
> `SPEC.md` §15 by `tools/phasedoc/generate.py`. Working file, not a document.

## Goal

Turn a working app into a project that gets someone hired.

## Deliverables

A full error-handling audit — every failure path produces a clear, actionable message, never a raw error or a silent failure. Offline behaviour audit across every screen. A first-run experience audit with fresh eyes. Accessibility pass: keyboard completeness, focus order, screen-reader labels on the browsing surfaces, contrast re-verification. A security review: addon manifest validation hardening, path traversal in library scanning, the local HTTP server bound to loopback only with a per-session token, safe handling of all untrusted input. A dependency licence audit with the results documented and the GPL obligations satisfied. **An unsigned release** (ADR-0044): the README and download page say what Windows SmartScreen shows on first launch and why. **No pre-built catalogue is ever distributed**: the IMDb datasets are for personal, non-commercial use and MovieLens limits redistribution, so each installation builds its own on first run. `cargo audit` and `npm audit` clean, wired into CI.

## Exit criteria

- [ ] **E1** A stranger can read the README and understand what this is and why it's hard, in under three minutes.
- [ ] **E2** Every eval harness has published, current numbers.
- [ ] **E3** The author can answer every question in `INTERVIEW_PREP.md` without notes. This is the real exit criterion for the entire project.
- [ ] **E4** Fresh-clone build succeeds on a clean Windows machine following only `docs/SETUP.md`.
- [ ] **E5** Section 2.1 verified once more: no source URLs, indexer names, or catalogues anywhere in the repository or its history.
- [ ] **E6** The release artefact contains no catalogue database or dataset file, verified by listing it (ADR-0044).

## Subtasks

_none authored yet — write them when the phase is planned._

## Improvements assigned (SPEC.md Appendix F)

Deliverables, not exit criteria: each is done or carried by name at close (ADR-0046).

- [ ] **I31** (L) Optional rename-and-organise: off by default, a preview first, an undo log
- [ ] **I66** (M) Text size (90–150%) independent of TV mode; a high-contrast option
- [ ] **I67** (S) Copy a diagnostic report (versions, tier, what was found, last errors, no file names); open the log folder
- [ ] **I68** (S) An opt-in notice that a newer version exists, off by default
- [ ] **I69** (L) Interface text in one place, so a translation is possible later
- [ ] **I70** (M) A demo profile: one press fills the app with public-domain films and sample history, so a reviewer sees a living app in a minute

## Risks named by this phase

- **R1** — libmpv cannot be cleanly embedded in a Tauri v2 window
- **R2** — librqbit's streaming control is insufficient for the Phase 7 scheduler
- **R3** — ONNX Runtime is painful to build on Windows, or too slow on Tier 0
- **R4** — Catalogue ingestion is far larger or slower than expected
- **R5** — Windows shell integration hits platform limits
- **R6** — Subtitle alignment does not reach 90% on the fixture corpus
- **R7** — The project is abandoned partway
- **R8** — Dependency drift over a long project
- **R9** — The author falls behind and stops understanding the code
- **R10** — The §2.1 posture erodes

## Learning note

How to present technical work; what employers actually read; why naming your own project's weaknesses is a strength.

---

<!-- subtask log: appended during the phase -->

## Work log

