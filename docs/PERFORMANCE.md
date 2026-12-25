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

From `SPEC.md` §2.3. Latest: 22.1's baseline, 2026-12-25 (`docs/eval-results.md`, Phase 22).

| Metric | Budget (Tier 0) | Unconstrained | Tier 0 configuration | Status |
|---|---|---|---|---|
| Cold start to interactive Home | < 4.0 s (< 2.0 s Tier 2) | median 1.99 s (first frame 559 ms) | median 891 ms (first frame 712 ms) | Tier 0 met; Tier 2 at the edge |
| Search keystroke → results, incl. query embedding | < 80 ms p95 | 19.8 ms | 19.3 ms (23.4 ms throttled to 50%) | met |
| Play → first frame, local | < 500 ms | 764 to 1460 ms | 792 to 981 ms | **not met** |
| Play → first frame, healthy swarm | < 8 s | 9 of 10 under 8 s (Phase 7) | — | to measure in the job |
| Idle RAM, whole process tree | < 250 MB (< 200 MB Tier 2) | median 398 MB | median 311 MB | **not met** |
| Home screen scroll | 60 fps sustained | worst frame 17 ms | — | met headless |
| Installed size, excluding optional downloads | < 120 MB | 210.8 MB (exe 77.6, libmpv 115.5, DirectML 17.7) | — | **not met** |
| Home render, 20 rails | < 800 ms (4x CPU throttle) | 617 to 680 ms | — | met |
| Scan 10,000 files | < 3 min | 37.4 s | 87.8 s | met |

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
