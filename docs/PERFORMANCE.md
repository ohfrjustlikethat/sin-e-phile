# Performance

Every budget, its current measurement, and how it was achieved. Numbers are recorded in `docs/eval-results.md` the
moment they are produced (CLAUDE.md rule 10); this page is the summary, kept to the latest.

## How it is measured

- **Two configurations** (ADR-0061): **unconstrained** on the development machine (Tier 2: 24 threads, 32 GB, a
  discrete GPU), and the **constrained test configuration**, `python tools/tier0/launch.py -- <program>`: a Windows Job
  Object with 4 GB for the whole process tree, 2 CPUs, hardware decode off (`--slow N` throttles each CPU too). Inside
  it the app classes itself Tier 0. §2.3's budgets are Tier 0 numbers; Tier 0 governs.
- **Launches**: `python tools/perf/launches.py --exe target/release/sin-e-phile.exe --data <scratch copy> [--tier0]`
  reads the app's own log (`cold_start_ms`, the first painted frame; `home_interactive_ms`, Home's rails on screen with
  their titles) and takes the whole tree's memory 45 s after Home (`tools/perf/tree_memory.py`: private working set,
  Task Manager's "Memory", WebView2's processes included, ADR-0044).
- **Search, scan, the recommender**: `target/release/eval.exe <harness>`, inside the launcher for Tier 0.
- **Home's render and scroll**: `node tools/uiaudit/home.mjs` and `npm run audit:ui` on the built frontend.

## The budgets

From `SPEC.md` §2.3. Latest: after 22.2, 2026-12-26 (`docs/eval-results.md`, Phase 22; the baseline in brackets).

| Metric | Budget (Tier 0) | Unconstrained | Tier 0 configuration | Status |
|---|---|---|---|---|
| Cold start to interactive Home | < 4.0 s (< 2.0 s Tier 2) | median 1.04 s, first frame 608 ms | **cold 2.59 s** (the first launch, migration 0049 run in it; 5.04 s before 0049), then median 1.23 s; first frame median 823 ms | **met** |
| Search keystroke → results, incl. query embedding | < 80 ms p95 | exact titles 11.5 ms, meaning queries 19.6 ms | exact titles **9.3 to 9.6 ms**, meaning and filter queries **14.6 to 15.5 ms** (111 to 115 before migration 0050) | **met** |
| Play → first frame, local | < 500 ms | device awake 367 to 383 ms; held 319 to 333; asleep 942 to 2,022 | device awake **363 to 373 ms**; held 475 to 501 (210 to 252 warm); asleep **2,134 to 2,145 ms** (waking it: 1,350) | **met** with the device awake (ADR-0063: its wake is waited for, recorded beside) |
| Play → first frame, healthy swarm | < 8 s | 9 of 10 under 8 s (Phase 7) | the app's own path, a loopback swarm, 24 to 33 ms; a real swarm's peers take 2 to 55 s to find here (D61) | pipeline met; a real swarm by hand (docs/MANUAL_TESTS.md) |
| Idle RAM, whole process tree | < 250 MB (< 200 MB Tier 2) | median 173 MB (398) | **median 168 MB** (311 before 22.2) | **met** (E3) |
| Home screen scroll | 60 fps sustained | worst frame 17 ms (headless, 4x CPU throttle) | — | met headless; the real window by hand |
| Installed size, the player included (ADR-0062) | < 200 MB as Windows counts (< 120 MB before A48) | **186.1 MB**: exe 73.98 MB (fat LTO; 81.9 without), libmpv 121.1 MB; installer 54.9 MB compressed | — | **met**; checked at every bundle (`tools/bundle/check_size.py`) |
| Home render, 20 rails | < 800 ms (4x CPU throttle) | cold 499 to 523 ms (850 before the fonts were preloaded, 22.3) | — | met |
| Scan 10,000 files | < 3 min | 37.4 s | 87.8 s | met |

## Every cache and its budget (22.2)

What the app keeps beyond what it was asked for, and what bounds each (audited 2026-12-26). In memory:

| Cache | Bound | Let go |
|---|---|---|
| The query model (ONNX, about 60 MB) | one | when idle (`crates/search-engine/src/model.rs`, `let_go`); loaded again on the Search page or a query |
| Remembered query vectors (Home's moods, a profile's own words) | the texts Home asks about, tens | kept, with `query-vectors.tsv` |
| The Films and TV browse index | one, rebuilt from its covering index in about 2 s | after 10 idle minutes (`crates/search-engine/src/holding.rs`) |
| The speller's words | 120,000 words, 1.4 MB | kept for the session (read once by the warm-up) |
| Per-folder, per-profile and per-series maps (library watchers, scans, sync, series asked) | the folders, profiles and series the person has | with them |
| TanStack Query (the page's answers) | each answer 5 minutes after nothing shows it (`gcTime`'s default) | then |
| mpv's demuxer cache while playing | 256 MiB ahead (`demuxer-max-bytes`) plus mpv's 150 MiB behind | when the film closes |

On disk:

| Cache | Bound |
|---|---|
| Streamed torrents | 20 GB, a setting, least recently watched out first (ADR-0057) |
| Artwork | 500 MB, least recently used out first (`crates/artwork/src/cache.rs`) |
| Scrub-bar thumbnails | **200 MB** (about a hundred films' sheets), least recently played out first, never the one playing (`crates/player/src/thumbs.rs`; unbounded before 22.2) |
| Logs | **the last 30 days** (`src-tauri/src/logging.rs`; every day's file was kept before 22.2) |
| mpv's shader cache, `query-vectors.tsv` | small and fixed |

## Benchmarks in CI (E4)

`cargo run -p bench` (`tools/bench`) counts the heap allocations and bytes of the hot paths over fixed synthetic data:
parsing the fixture file names ten times, building the Films and TV index from 50,000 rows, 336 of the page's
questions to it, 100 keyword searches and 300 identifications over a 3,000-title catalogue. `tools/bench/compare.py`
holds them, and the built frontend's script and style bytes, to `tools/bench/baseline.json`: more than 10% above fails
CI and the pre-push run. Costs, not times, because they repeat exactly (the database paths within about 0.1%), where a
shared runner's clock moves by more than the 10% the gate allows; more work or more memory churned shows every time. A
deliberate saving is recorded with `--update`, so the gate moves down with the code. Seen to fail: a needless copy of
every title in the index's build, +24.4% allocations.

## Recorded artefact sizes

| Artefact | Budget | Actual |
|---|---|---|
| Embedding artefact | ~77 MB per 200k titles (ADR-0014) | 329.5 MB for the published catalogue (ADR-0053) |
| Catalogue database | < 4 GB (R4 trigger) | 3.9 GB on the development data (238,421 titles with episodes, credits and the rest) |

## Phase 3 — data layer

Measured on the dev machine (Tier 2), release build, 500,000 synthetic media items.

| Operation | Budget | p50 | p99 |
|---|---|---|---|
| `by_id` | 100 ms (E3) | 0.032 ms | 0.098 ms |
| `by_exact_title` | 100 ms (E3) | 0.081 ms | 0.179 ms |
| `by_external_id` | 100 ms (E3) | 0.056 ms | 0.120 ms |

`by_exact_title` was 26.679 ms until the index was given `COLLATE NOCASE` to match the query's comparison: SQLite
silently full-scans when the collations differ.

## Rules

- **Measure before optimising, and record the numbers** (CLAUDE.md rule 10, §2.3).
- A **> 10% regression** in any tracked benchmark fails CI (Phase 22, E4).
- A quality regression in an earlier phase's eval metric blocks a merge exactly as a failing test does (§10.12).
