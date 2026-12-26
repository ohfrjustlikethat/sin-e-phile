# Phase 22 — Performance Engineering and the Low-End Path

**Status:** complete · **Depends on:** 19 (21 optional) · **Sessions:** 2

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
- [x] **22.7** Close: learning note (profiling rather than guessing, caching and eviction, memoisation's cost, performance regression tests), HOW_IT_WORKS, README, the author batch (Phase 21's E2, E3, E5 and what it carried in, plus the Tier 0 plan), regression check, merge and tag phase-22.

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
- **22.7** Close: learning note (profiling rather than guessing, caching and eviction, memoisation's cost,  · `851b1c5`

<!-- closed: written at phase end -->

---

## Outcome

**Complete.** Merged as `851b1c5`.

### Evidence per criterion

**E1** — Every budget in Section 2.3 met on the constrained test configuration.

**Not met; carried to Phase 23.** Every row measured in the constrained configuration and met but two that need the author: a real healthy swarm's first frame (the app's own path on loopback 24-33 ms; peers found on the internet in 2-55 s here, D61) and Home's scroll in the real window (met headless). docs/MANUAL_TESTS.md, the Phase 22 batch.

> NOT MET, measured 2026-12-26 inside the constrained test configuration (ADR-0061; docs/PERFORMANCE.md, docs/eval-results.md Phase 22): cold start to interactive Home 2.59 s cold (with migration 0049 run in it; 5.04 s before 0049), 1.23 s median warm (MET, < 4 s); search p95 9.3-9.6 ms exact titles and 14.6-15.5 ms meaning and filter queries with the embedding (MET, < 80 ms; eval search holds both); idle memory median 168 MB (MET, < 250; E3); Home scroll worst frame 17 ms headless at 4x throttle (met headless; the real window by hand); local first frame 363-373 ms with the sound device awake, 475-501 ms held, 2.13-2.15 s with it asleep (the wake, 1.35 s; NOT MET asleep: P16, the author's); healthy swarm: the app's own path on loopback 24-33 ms, a real swarm's first frame by hand (D61: peers take 2 to 55 s to find here); installed size about 195 MB against 120 (NOT MET: P15, the author's). The manual rows: docs/MANUAL_TESTS.md, the Phase 22 batch. AMENDED 2026-12-26 by the author's answers (ADR-0062, ADR-0063; SPEC 4.11.0, A48 and A49): installed size now under 200 MB with the player, 186 MB as Windows counts with fat LTO (the installer now carries libmpv, checked at bundling by tools/bundle/check_size.py); the local first frame measured with the sound device awake (363-373 ms at Tier 0, met), the sleeping device's 2.1 s recorded beside it. Left for E1: a real swarm's first frame and the real window's scroll, by hand.

**E2** — No memory growth over a 4-hour session with continuous playback.

> MET 2026-12-26: four hours of continuous playback in the release build inside the constrained test configuration (ADR-0061; software decode), the whole process tree's private working set every 60 s by tools/perf/soak.py (244 samples): after the first hour 623.6 MB to 603.5 MB, growth -20.1 MB; least-squares slope +0.81 MB an hour over 181 samples, a sawtooth (about 1 MB per 10 minutes, falling back 12 to 25 MB each hour) whose slope is at most 3.2 MB over four hours. docs/eval-results.md, Phase 22, 22.2: E2. tools/perf/soak.py --selftest passes.

**E3** — Idle memory is measured over the whole process tree, WebView2's processes included, in the release build, and meets §2.3 (ADR-0044).

> MET 2026-12-26 (a5dec96): idle memory over the whole process tree, WebView2's six processes included, release build, 45 s after Home: median 173 MB (worst 178) inside the constrained test configuration (Tier 0, ADR-0061) and 173 MB (worst 177) unconstrained, against §2.3's 250 MB (Tier 0) and 200 MB (Tier 2); `python tools/perf/launches.py --exe target/release/sin-e-phile.exe --data <scratch copy> --runs 5 --settle 45 [--tier0]` (tools/perf/tree_memory.py: private working set, Task Manager's "Memory"). Baseline 398 MB / 311 MB (929bb9e). docs/eval-results.md Phase 22, 22.2.

**E4** — CI fails on a > 10% regression in any tracked benchmark.

> MET 2026-12-26 (4be8252): tools/bench counts the heap allocations and bytes of the hot paths over fixed synthetic data (file names, the browse index's build and 336 questions, 100 keyword searches, 300 identifications) and tools/bench/compare.py holds them and the frontend's script and style bytes (13 tracked costs) to tools/bench/baseline.json, failing at more than 10% above, in CI (both jobs) and the pre-push run. Costs, not times: they repeat exactly (the database paths within 0.1%), where a shared runner's clock moves more than 10% (docs/PERFORMANCE.md). Green in CI: run 51821265149 (10 Rust costs and 3 frontend costs within 10%). Seen to fail IN CI: run 51824557248 on a throwaway branch (deleted) carrying a needless copy of every title in the browse index's build failed its 'Tracked benchmarks (E4)' step: browse_build_allocs +24.4%, browse_build_bytes +16.8%; every other job green.

**E5** — The Tier 0 experience is genuinely good, not merely functional — verified by the manual test plan.

**Not met; carried to Phase 23.** A judgement of the Tier 0 experience on real use, which is the author's (docs/MANUAL_TESTS.md, the Phase 22 batch: a weak PC, or this one inside tools/tier0/launch.py). Everything measurable at Tier 0 is measured and met (E1, E2, E3).

> NOT MET YET: needs the author's eyes on a weak machine (or this one inside tools/tier0/launch.py): the plan is docs/MANUAL_TESTS.md, the Phase 22 batch (2026-12-26).

### Debt incurred

- **D104** A HANG SEEN ONCE, NOT REPRODUCED: crates/playback/tests/end_to_end.rs (search_to_first_frame_over_a_swarm, headless mpv over a loopback swarm) hung for over 30 minutes inside the gate run of 2026-12-26 03:50 (stopped by PID; the gate failed on it). Alone it passed 9 runs of 9 in about 0.6 s, and the rerun gate passed. Suspects if it recurs: libmpv's shutdown with the event thread waiting, or the swarm stalling with no timeout in the test. If it recurs: run the binary with RUST_LOG and SINEPHILE_MPV_LOG=v, and give the test its own deadline so a hang fails instead of stalling CI.
- **D105** B19 RESOLVED 2026-12-26 by its own decided path: option (a), thematic documents from Wikidata (P921, P136), probed in Phase 22 (tools/eval/src/themes.rs, `eval themes`): the meaning half's nDCG@10 0.0570 to 0.0691 on each query's 200 nearest, the grief query worse (docs/eval-results.md 22.6 B19), so option (c): Phase 5 E3 recorded as not met with its full history for Phase 28's case study, not carried again; Phase 20 E4's mood half the same. The 0.75 bar is the author's call. Was blocker B19: Phase 5 E3 (meaning nDCG@10 > 0.75) has had four distinct approaches and sits at 0.3276: the model (bge-small, P13), plot-first documents (v3), a popularity prior (18.4), negation (19.1). By section 10.9 it stops here. Options: (a) thematic documents: Wikidata's main subject (P921) and genre (P136), asked beside P495/P135 in the hourly pass (ADR-0055), added to each title's document, then a re-embed and index rebuild (hours of Tier 2 machine time, and the installer's meaning files re-hashed, ADR-0053); it attacks the cause seen in 19.1: documents say what a film is about, rarely how it feels. (b) a cross-encoder re-ranking the top 50 meaning results: the largest known lever, but a second model (~90 MB) and ~40-120 ms a meaning query on CPU, over E1's 80 ms p95 unless Tier 2 only. (c) E3 recorded as not met at Phase 19's close with its full history, for Phase 28's case study; changing the 0.75 bar is the author's call, never mine. Taken: (a), carried at Phase 19's close to Phase 22 (which also measures search on Tier 0, P8); if (a) fails there, (c). DECIDED 2026-12-24 by the author ('your call'): the default. Option (a) in Phase 22; if E3 is still below 0.75 there, it is recorded as not met (c) and not carried again.

### Next phase starts by

Phase 23, 23.1: finish crates/faces (add it to Cargo.toml's workspace, cargo test -p sinephile-faces), then tools/eval/src/faces.rs and fixtures/faces/frames.tsv per docs/adr/0064-who-is-on-screen.md.
