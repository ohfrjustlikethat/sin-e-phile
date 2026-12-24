# Phase 19 — learning notes

## 1. What we built

- Before the phase proper (ADR-0057, the author: the app took "a disgusting amount of space"): streaming fetches only the
  watched file; streamed torrents are a 20 GB cache, least recently watched out first; build output kept small; a
  search that is a person's name shows their films.
- 19.1: search splits what a query says it is NOT ("films about grief that aren't depressing" searches for "films about
  grief"), with a push away from the negated clause built, swept and measured at zero. E3 did not move (0.3276).
- The cold resume's audit: 29 Rust and 18 npm security advisories cleared to 3 and 0, zip 8 to 9.
- 19.2: two mockups with real catalogue data; the author chose B · Index and tinted cards (ADR-0058).
- 19.3: Home's feature band follows focus; numbered rails; cards toned by kind; a profile switch shows the Home kept
  for it (B20: 881 ms to 1.2 ms p95); a rail mounts its cards near the screen.
- 19.4: Films and TV Shows as an index: genre, decade, country, movement, director, filters and sorts, letters and
  pages (LB/RB, LT/RT on a pad), every rail's See all a grid; 238,421 titles held in memory, the slowest question 2 ms.
- 19.5: a person's page (their films, "seen 1 of 2"), More like this, a facts column, fixing a match from the page.
- 19.6: relaunch and crash restore (page, scroll, focus, the film playing); the ambient screen after five idle
  minutes in TV mode; a poster grows into its page; leaving the player shrinks the picture into its tile.
- 19.7: a design lint for §9.0's banned list, in CI; Live's designed page; the masthead's Tab order and fit at
  1024x640 measured; one sliding tab underline and a 180 ms page fade; the browsing surfaces by pad alone.
- 19.8, Appendix F's 27 items: hints that fade, locale dates and tabular figures, scan progress in the masthead, a
  layout-shift audit (it found the setup card pushing Home's rails down), rails pinned, moved and hidden, the first run
  again, Playable now (the built-in source's public-domain films, weekly), the wheel as volume, one Artwork choice in
  the first run, add-on logos, Settings search and section reset, System status, cast photos, extras, pictures from a
  title's own files, and every tile's menu completed.

## 2. Why

- 524 GB of the author's disk was streams the app never removed, mostly season packs fetched whole for one episode. A
  cache needs a size and a rule for what goes; "never" is not a rule.
- 283 GB of `target/` was debug information copied into 129 test binaries and their incremental caches; the build
  profiles decide that, not anyone's habits.
- Text ranking weighs a title far above a cast list, rightly for "Heat" and wrongly for "Zendaya": a name is a
  different question, so it gets its own answer.
- One embedding cannot hold "not": "depressing" inside the query pulls toward depressing films. Splitting removes the
  pull; pushing away needs the right answers to be near enough to find at all, and here they were not.
- A weight chosen on the eight test queries would be tuned to them; chosen on other queries first, the number reported
  on the eight means something. Variant B's rule was committed before it ran, for the same reason.
- A Home is expensive to build and cheap to keep: what matters is knowing exactly when a kept one is wrong, so the
  fingerprint lists everything it is built from, and a test changes each and checks the Home moves.
- Where state lives decides what re-renders: the focused card held by Home re-rendered twenty rails on every move.
- An index answered from memory beats one answered by SQL when the questions are filters over a quarter of a million
  rows: SQLite walked the votes index for selective filters (Wong Kar-wai took 3.7 s); a vector of compact rows is
  scanned in 2 ms.
- Continuity is a promise kept across a crash: what the page needs to come back is written as it changes, and a clean
  close is marked, so its absence says the last run ended badly.
- A lint can hold a list of bans; it cannot judge taste. So the lint is CI's and the screenshot set is the author's.
- A layout that jumps is measured, not eyeballed: the browser's own layout-shift entries, with every answer late so
  each skeleton is seen.
- A weekly job needs a timestamp it can read back; writing one format and parsing another would have asked every
  hour. The test round-trips the timestamp, and was seen to fail with the bug in.
- A guard that refuses a new path column (portability) is doing its job when it fires: the fix is a reason, not a
  silence.

## 3. New concepts

- **A cache as a pure decision** (what to evict from sizes, ages, a cap and what plays) — `crates/torrent/src/cache.rs:29`
  (`evictions`).
- **Narrowing a torrent to one file** — `crates/torrent/src/engine.rs:298` (`select_files`), used by `play::prepare`.
- **Orphans**: deleting what nothing owns, only at start, before anything can be mid-write —
  `crates/torrent/src/engine.rs:326` (`trim_streams`).
- **Cargo profiles**: `debug = "line-tables-only"`, per-package overrides, `incremental` per profile — `Cargo.toml`.
- **Folding for comparison** (Unicode NFD, then dropping combining marks) so "timothee" is "Timothée" —
  `crates/persistence/src/repositories/search.rs:185` (`person_named`, through `normalise_query`).
- **A cost on every query**: the person lookup took p95 from 17 to 38 ms until it read less — measure the hot path, not
  only the new feature.
- **Splitting a query at a phrase, whole words only** (byte offsets kept equal by replacing the curly apostrophe first) —
  `crates/search-engine/src/query.rs:370` (`negation`), the boundary test at `:381`.
- **A penalty in a ranking** (score = closeness + prior − push) — `crates/search-engine/src/lib.rs:474` (`ranked`).
- **Tuning set and test set; a rule fixed before a run** — `tools/eval/src/search.rs:188` (`tune_negation`), the guard
  that queries without a negation never move at `:215`.
- **A dependency's API change surfacing as a type error** (zip 9's names are `Result<Cow<str>>`) —
  `crates/imports/src/lib.rs:118` (`zip_names`).
- **A fingerprint of inputs as a cache key** (a cache is right while its inputs are unchanged) —
  `crates/persistence/src/repositories/profiles.rs:553` (`home_fingerprint`), used at `crates/taste/src/home.rs:193`.
- **Work done ahead, side effects deferred** (a Home built at launch records nothing until seen) —
  `crates/taste/src/home.rs:167` (`record_once`).
- **Batching reads** (one query for 500 cards instead of one each) — `crates/persistence/src/repositories/media.rs:503`.
- **State placement and re-renders in React** — `src/features/home/HomeScreen.tsx:91` (`FollowingBand`).
- **IntersectionObserver's root** (a margin extends only the root; a scroller clips) —
  `src/features/home/TitleRail.tsx:15`, the root at `:26`.
- **Measuring a UI under a slowed CPU, and focus events in a headless page** — `tools/uiaudit/home.mjs:183`, `:186`.
- **An in-memory index of compact rows**, filtered and sorted in Rust — `crates/search-engine/src/browse.rs:106`
  (`BrowseIndex`); four reads at once with `tokio::try_join` — `crates/persistence/src/repositories/browse.rs:66`.
- **A pad button that means two things by where focus is** (LB/RB a letter inside a grid, a tab outside) —
  `src/app/App.tsx:56` (`jumpInGrid`).
- **Negative ids on one trail** (a person is `-id`, so Back walks film, person, film) — `src/lib/store.ts:284`.
- **A clean-close mark and `pagehide`** (a crash leaves the mark) — `src/lib/continuity.ts:84`.
- **Persisting part of a store** (`partialize`, then `merge` on load) — `src/lib/store.ts:322`.
- **The View Transitions API** for a shared element — `src/design-system/focus/transition.ts:19` (`grow`); **the Web
  Animations API** for the shrink — `src/design-system/focus/leave.ts:41` (`shrinkInto`).
- **An idle timer that swallows the press that wakes it** — `src/app/AmbientScreen.tsx:8`.
- **A lint rule with a reasoned exception** (`design-lint: <rule> <why>`, the reason required) —
  `tools/design-lint/lint.py:58`; telling a class list from a prop name by quotes — `:68`.
- **Measuring layout before paint** (`useLayoutEffect`) for an underline that slides — `src/app/Masthead.tsx:65`.
- **Remounting by `key`** to replay an entrance — `src/app/App.tsx:365`.
- **Layout shift, measured** (`PerformanceObserver`, `layout-shift`, input-free shifts only) —
  `tools/uiaudit/home.mjs:81`.
- **A stable sort** keeps the engine's order among rails the person did not move — `crates/taste/src/home.rs:106`.
- **An optimistic update, and a race it opens** (a change before the stored value is read saves over it) —
  `src/features/home/RailArrange.tsx:27` (`onMutate`), the gate at `:34`.
- **Reading facts once and passing them down**, so a second observer cannot refetch and arrive late —
  `src/features/home/SetupCard.tsx:32`.
- **Dates as numbers** (days from the civil calendar and back) — `crates/sources/src/playable.rs:120` (`iso_of`).
- **Matching a source's film to the catalogue** by title and year, refusing a guess — `playable.rs:46` (`matched`).
- **A Windows message's packed argument** (the wheel's distance is the high word of `wParam`, signed) —
  `crates/player/src/host.rs:75` (`wheel`).
- **Counting sessions in local storage, once each** — `src/lib/controllerSettings.ts:69`.
- **A test that keeps an index honest** (every label checked against the sources, read raw by Vite) —
  `src/features/settings/settingsIndex.test.ts:6`.
- **Reusing setters for a reset** (each section's own setter, given its defaults) —
  `src-tauri/src/commands/reset.rs:12`.
- **Accepting part of an untrusted manifest** (a bad logo left out, the add-on kept) —
  `crates/source-protocol/src/stremio.rs:190`.
- **Giving a file to the folder above it** (the nearest folder holding one title) — `crates/library/src/extras.rs:10`.
- **FFmpeg's stream selection** (`-map 0:v -map -0:V`: the attached picture alone) — `crates/artwork/src/local.rs:74`;
  **a semaphore** so a rail cannot start twenty — `src-tauri/src/commands/artwork.rs:28`.
- **A guard that wants a reason** — `crates/persistence/tests/portability.rs:178`.

## 4. Five questions

Candidates so far, one list for the whole phase; the five asked at the gate are chosen at its close.

1. Why does narrowing a torrent to one file need the torrent added first, and what would go wrong narrowing a download?
2. Why is the stream opened last protected from eviction, and what would happen if the cap were lowered mid-film
   without that?
3. Why are orphan folders deleted only when the engine starts?
4. Why does a person's name get its own tier instead of a heavier weight on the people column?
5. Why does deleting streamed files alone not free the space for good?
6. (19.1) Why does the keyword half search only the part before "that aren't", and what would BM25 do with "depressing"?
7. (19.1) A push of zero won on the tuning set. Why ship the split at all, then, and what does `NEGATION_WEIGHT = None`
   mean that `Some(0.0)` does not?
8. (19.3) The kept Home is right only while its fingerprint holds. Name one thing that changes Home without changing
   the fingerprint before B20, and what the person would have seen.
9. (19.3) Why does a Home built ahead at launch not record its cards as shown, and what would the bandit learn if it did?
10. (19.3) Why did moving the focused card's state out of HomeScreen fix dropped frames, when the band looked the same?
11. (19.4) Why is the index held in memory rather than asked of SQLite, and what does it cost at launch?
12. (19.6) How does the app know, at launch, that the last run crashed, and why `pagehide` rather than `unload`?
13. (19.7) What can the design lint never catch, and who catches it instead?
14. (19.8) Pinning a rail before the stored arrangement had loaded would have saved over it. Why, and what stops it?
15. (19.8) Home's setup card pushed the rails down 0.05 of the screen. Why did reading its facts in Home, once, fix it,
   when the card itself already waited for its facts?
16. (19.8) Playable now is asked weekly. What would have happened with a date-only timestamp, and how was it caught?

**The understanding gate (end of Phase 19, a tier boundary), asked 2026-12-25**: 8, 11, 12, 14 and 6, in that order.
The author signed off E13 and asked to continue to Phase 20; the answers have not come yet, so they are asked again
with Phase 20's report and written here when they come. Development goes on meanwhile (ADR-0016 A3).
