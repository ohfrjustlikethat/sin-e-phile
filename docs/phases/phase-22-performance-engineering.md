# Phase 22 — Performance Engineering and the Low-End Path

**Status:** in_progress · **Depends on:** 19 (21 optional) · **Sessions:** 2

> The single file a session reads to know what it is doing. Generated from
> `SPEC.md` §15 by `tools/phasedoc/generate.py`. Working file, not a document.

## Goal

Meet every budget in Section 2.3 on a genuinely weak machine.

## Deliverables

Profiling of every hot path — startup, search, home render, playback start, library scan, recommender ranking — with before/after numbers recorded. Startup optimisation: lazy module initialisation, deferred index loading, a fast path to first paint. Memory: audit every cache, add explicit budgets and eviction, verify no leaks over a long session. Database: query plan review, index audit, batching, prepared-statement reuse. Frontend: bundle analysis and code splitting, render profiling, memoisation where measured (not speculatively), image decode off the main thread. Tier 0 path fully implemented and *tested on real constrained hardware or a hard-constrained VM* — 4 GB RAM, 2 cores, no hardware decode. Benchmarks added to CI with regression thresholds so performance can't silently rot. A `docs/PERFORMANCE.md` recording every budget, current measurement, and how it was achieved.

## Exit criteria

- [ ] **E1** Every budget in Section 2.3 met on the constrained test configuration. — *carried to Phase 23*
- [x] **E2** No memory growth over a 4-hour session with continuous playback.
- [x] **E3** Idle memory is measured over the whole process tree, WebView2's processes included, in the release build, and meets §2.3 (ADR-0044).
- [x] **E4** CI fails on a > 10% regression in any tracked benchmark.
- [ ] **E5** The Tier 0 experience is genuinely good, not merely functional — verified by the manual test plan. — *carried to Phase 23*

## Subtasks

- [x] **22.0** Plan and decisions: the constrained test configuration (Windows 11 Home has no Hyper-V: a Job Object capping memory at 4 GB and the CPU at 2 cores, hardware decode off, on this machine, unless the author has real Tier 0 hardware; recorded in an ADR); what each budget in SPEC.md section 2.3 is measured by; the phase's order; Phase 21's author batch re-asked. DONE 2026-12-25 (aa15dc5): ADR-0061; tools/tier0/launch.py (4 GB, 2 CPUs, decode off, --slow); tiers::detect honours the job and affinity (inside it: 4096 MB, 2 cores, no decoder, Tier 0); the player's hwdec follows the profile.
- [x] **22.1** Profile every hot path before changing anything (startup, search, Home's render, playback start, a library scan, the recommender's ranking), each with a before number and its command in docs/PERFORMANCE.md and docs/eval-results.md; D99 (Home's cold first render under the Chrome the harness drives) among them. DONE 2026-12-25 (929bb9e): docs/eval-results.md Phase 22, docs/PERFORMANCE.md. Not met: idle memory (398 MB, 311 MB as Tier 0), local first frame (764 to 1460 ms), installed size (210.8 MB), interactive Home on Tier 2 (2.0 s). Causes found: browse index built and rebuilt at launch, a 27 s integrity check every launch, libmpv's size.
- [x] **22.2** Startup and memory (E2, E3): lazy initialisation, deferred index loading, a fast path to first paint; every cache given a budget and eviction; idle memory measured over the whole process tree, WebView2's processes included, in the release build; a 4-hour session of continuous playback with no growth. PROGRESS 2026-12-26: E3 met (a5dec96): idle tree 398 to 173 MB; Home interactive 1.0 s (Tier 0 1.45 s). The integrity check weekly (640c595, I65); the browse index built when asked and read from a partial covering index (851e13a, 5.2-10 s to 2.1 s); the query model on demand with Home's fixed texts remembered, and the meaning job loading its model only to embed (a5dec96). E2 MET (four hours, growth -20.1 MB, slope +0.81 MB/h). Every cache's budget DONE (3d764f6): each named with its bound in docs/PERFORMANCE.md; scrub thumbnails (200 MB, least recently played out) and logs (30 days) bounded, the two that had none.
- [x] **22.3** The database and the frontend: query plans and an index audit, batching, prepared statements; bundle analysis and code splitting, render profiling, memoisation only where measured, image decoding off the main thread. PROGRESS 2026-12-26: Home's cold first paint 827-860 to 499-523 ms (373ac4b, fonts preloaded; splitting measured, not kept); the index audit (tools/perf/query_plans.py, 5bc5b07: the warm-up 520 to 2.9 ms, voice phrases 409 to 14.7 ms, the launch's matrix check); the votes index covering (f0dab13, 0049: acclaimed 2.2 s to 2.9 ms) and the names index without case (c525dc6, 0050: director lookups 115 to 0.1 ms). Render profiling DONE: R1 in tools/uiaudit/home.mjs (a held arrow along a rail at 4x throttle: 2 to 6 of 178 frames over 25 ms, no long tasks); trace and profile found nothing to memoise and image decoding negligible (docs/eval-results.md 22.3).
- [x] **22.4** Benchmarks in CI (E4): the tracked numbers with a threshold that fails CI on a more than 10% regression, the check seen to fail. DONE 2026-12-26 (4be8252): E4 met; seen to fail in CI (run 51824557248). The E11 frame check made to time the shrink's own frames (a9249aa), after two CI flakes on the page render around it.
- [x] **22.5** The Tier 0 path (E1, E5): every section 2.3 budget measured on the constrained configuration, and the Tier 0 manual test plan in docs/MANUAL_TESTS.md. DONE 2026-12-26: every section 2.3 budget measured in the constrained configuration (E1's evidence; docs/PERFORMANCE.md updated), fixing on the way a cold Home of 5.0 s (migration 0049, f0dab13) and meaning-query p95 of 115 ms (migration 0050, c525dc6); the Tier 0 manual plan written (docs/MANUAL_TESTS.md, the Phase 22 batch). E1 not met on two rows that are the author's decisions (P15 installed size, P16 a sleeping sound device) and two by hand.
- [x] **22.6** Appendix F for Phase 22 (I19 HDR, I20 a busy sound device, I36 typo tolerance, I37 exact titles skip the embedding, I51 connection health, I52 faster torrent starts, I65 database care, I82 TMDB posters cached, I83 HEIC and AVIF pictures, I84 two episodes of a pack at once, I85 logs and downloads follow the data folder), and what was carried here: Phase 5 E3 with B19 (thematic documents, option a), Phase 20 E4's mood half, D96 hover previews, D92. PROGRESS 2026-12-26: I65 (640c595), I37 exact titles skip meaning and indexes warmed (08ec9ac), I82 TMDB addresses kept (0a34542, migration 0046), I83 HEIC/AVIF via WIC (0c9f78e), I85 logs follow the data folder (b97b94d, to verify in the app after the soak), I36 misspelt titles respelt from the index's words (4800e27: typo set 24/26 first from 13, p95 39.6 ms from 690; D31 resolved, D30 narrowed; docs/specs/spelling.md). I84 two episodes of one pack at once (77536ca; D87 resolved), I20 a busy sound device no longer delays the picture (1cc63b2; measured live: 319 to 333 ms with the device held; a sleeping free device costs about 1 s, P16). I51 connection health in Downloads (9700c1d). I52 DHT saved every 10 s and abandoned swarms paused (6c80b28; D69 resolved, D61/D63 narrowed). I19 HDR passed through or tone-mapped, display and GPU decoders probed (1bccc0b; D67 narrowed to throughput). Appendix F items for 22 all built. D92 resolved (sqlx 0.9.1, libsqlite3-sys 0.40). D96 resolved (hover previews for films on this PC). Phase 5 E3 (B19), Phase 20 E4's mood half, D96, D92. DONE 2026-12-26: every Appendix F item for 22 built (I19, I20, I36, I37, I51, I52, I65, I82, I83, I84, I85); D92 and D96 resolved; B19's option (a) probed and failed, so Phase 5 E3, E4 and Phase 20 E4's mood half carried to Phase 28's case study (D105).
- [ ] **22.7** Close: learning note (profiling rather than guessing, caching and eviction, memoisation's cost, performance regression tests), HOW_IT_WORKS, README, the author batch (Phase 21's E2, E3, E5 and what it carried in, plus the Tier 0 plan), regression check, merge and tag phase-22.

## Improvements assigned (SPEC.md Appendix F)

Deliverables, not exit criteria: each is done or carried by name at close (ADR-0046).

- [x] **I19** (M) HDR handled deliberately: passed through on an HDR display, tone-mapped on SDR; the display and decoder probed (D67) · `1bccc0b`
- [x] **I20** (S) A busy sound device does not delay the picture, and the player says the device is in use (D64) · `1cc63b2`
- [x] **I36** (M) Typo tolerance that works: a weak keyword hit no longer blocks a good fuzzy one (D31), within the budget (D30) · `4800e27`
- [x] **I37** (S) Exact-title searches skip the embedding (D35); the indices warmed after launch (D34, D82) · `08ec9ac`
- [x] **I51** (S) Connection health in Downloads: port reachable, DHT nodes, the bound adapter · `9700c1d`
- [x] **I52** (M) Faster torrent starts: DHT state saved sooner and the best copy pre-started (D61, D63); an abandoned swarm removed (D69) · `6c80b28`
- [x] **I65** (S) Database care: `PRAGMA optimize` on exit, a WAL checkpoint, a weekly integrity check · `640c595`
- [x] **I82** (S) TMDB's poster address cached per title on disk (one `find` call per title per session today) · `0a34542`
- [x] **I83** (S) HEIC and AVIF profile pictures, through Windows' own decoder · `0c9f78e`
- [x] **I84** (M) Two episodes of one season pack downloading at once (D87) · `77536ca`
- [x] **I85** (S) Logs and Downloads follow the data folder the app opened (D88) · `b97b94d`

## Learning note

How to profile rather than guess; where time actually goes in a desktop app; caching and eviction; why premature memoisation in React makes things slower; regression testing performance.

---

<!-- subtask log: appended during the phase -->

## Work log
- **22.0** Plan and decisions: the constrained test configuration (Windows 11 Home has no Hyper-V: a Job Ob · `aa15dc5`
- **22.1** Profile every hot path before changing anything (startup, search, Home's render, playback start, · `929bb9e`
- **22.4** Benchmarks in CI (E4): the tracked numbers with a threshold that fails CI on a more than 10% reg · `4be8252`
- **22.5** The Tier 0 path (E1, E5): every section 2.3 budget measured on the constrained configuration, an · `c525dc6`
- **22.2** Startup and memory (E2, E3): lazy initialisation, deferred index loading, a fast path to first p · `3d764f6`
- **22.3** The database and the frontend: query plans and an index audit, batching, prepared statements; bu · `c525dc6`
- **22.6** Appendix F for Phase 22 (I19 HDR, I20 a busy sound device, I36 typo tolerance, I37 exact titles  · `8017439`
