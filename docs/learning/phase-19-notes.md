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
