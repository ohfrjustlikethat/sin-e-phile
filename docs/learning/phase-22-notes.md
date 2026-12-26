# Phase 22 — learning notes

*Started during the phase (2026-12-26) and completed at its close; the five questions are written at close.*

## 1. What we built

- **A constrained test configuration** (22.0, ADR-0061): `tools/tier0/launch.py` runs the app inside a Windows Job
  Object with 4 GB for the whole process tree, 2 CPUs and hardware decode off, so this fast machine measures something
  like the low end.
- **Measuring tools** (22.1): the whole tree's private memory (`tools/perf/tree_memory.py`), cold and warm launches,
  Home's interactive time, and a soak (`tools/perf/soak.py`).
- **Idle memory from 398 MB to 173 MB** (22.2, E3): the Films and TV index built when it is asked for and let go after
  10 idle minutes; the query model loaded only when something needs it, and Home's moods read from remembered vectors.
- **Database care at exit** (I65): `PRAGMA optimize` and a WAL checkpoint when the app closes; the integrity check
  weekly, not every launch.
- **Tracked benchmarks in CI** (22.4, E4): the allocations and bytes of the hot paths, held to a baseline at 10%.
- **Search** (I37, I36): an exact title skips the meaning half; misspelt titles are respelt from the index's own words.
- **TMDB picture addresses kept** (I82), **HEIC and AVIF profile pictures** through Windows' decoders (I83), and **logs
  that follow the data folder** (I85).
- **The database looked at query by query** (22.3): an audit of every statement's plan, and two indexes rebuilt so a cold
  Tier 0 Home fell from 5.0 to 2.6 s and director searches from 115 to 0.1 ms; Home's fonts preloaded (850 to 510 ms).
- **The installed app made whole** (ADR-0062): the installer now carries the player it always needed, checked at every
  bundle, under a 200 MB budget, with the exe 10% smaller (fat LTO).
- **A security fix through a major upgrade** (D92): sqlx 0.9 and a patched SQLite, with every dynamic SQL string audited.
- **Hover previews** for films on this PC (D96), built once their cost at Tier 0 was measured.

## 2. Why

- **Count allocations, not time, in CI**: a shared runner's clock moves more than 10% from one run to the next, while
  the number of allocations for the same input repeats exactly.
- **Load on demand, let go when idle**: memory held for a feature nobody is using counts against the 250 MB budget like
  any other. The index costs a 2 s rebuild after an idle spell, and the model about a second.
- **The exact tier judges the speller**: a correction is used only if it names a real title, so a wrong guess costs a
  lookup, never a result. That made it safe to correct boldly.
- **Count words only as far as the rule looks**: FTS5's vocabulary table counts a word by reading every title that has
  it (26 ms for "the"). A match that stops at 51 costs 0.02 ms for any word, and that is all the rule needs.
- **The trigram tier no longer runs after an exact title**: once I37 skipped the meaning half, a page with a single
  exact title set off a 510 ms scan to fill itself.

## 3. New concepts

- **A Windows Job Object limiting a process tree** — `tools/tier0/launch.py:92`.
- **A counting global allocator** (`#[global_allocator]`, `unsafe impl GlobalAlloc`) — `tools/bench/src/main.rs:18`.
- **A `const fn` constructor, so a holder can live in a `static`** — `crates/search-engine/src/holding.rs:23`.
- **Load on demand, let go when idle, as one pure function** — `crates/search-engine/src/model.rs:20`.
- **A partial covering index and `INDEXED BY`** — `crates/persistence/src/repositories/browse.rs:39`.
- **Weekly upkeep from a stored timestamp** — `crates/persistence/src/care.rs:15`; at exit, `crates/persistence/src/db.rs:147`.
- **COM from Rust: Windows Imaging Component decoding a picture** — `crates/artwork/src/avatar.rs:65`.
- **Edit distance with swaps (optimal string alignment), three rows on the stack** — `crates/search-engine/src/spell.rs:238`.
- **Ranked combinations, capped, as a generator of guesses** — `crates/search-engine/src/spell.rs:110`.
- **A capped count (`SELECT count(*) FROM (… LIMIT n)`) over a full-text index** —
  `crates/persistence/src/repositories/search.rs:280`.
- **FTS5's vocabulary table (`fts5vocab`)** — `crates/persistence/migrations/0047_search_vocabulary.up.sql`.
- **A partial index used only when the query repeats its WHERE** — `crates/persistence/src/repositories/search.rs` (`warm`).
- **A covering index: the columns a read checks carried in the index, so the table is never read** —
  `crates/persistence/migrations/0049_votes_index_covers.up.sql`.
- **`LIKE 'x%'` uses an index only if the index ignores case as LIKE does (`COLLATE NOCASE`)** —
  `crates/persistence/migrations/0050_people_name_nocase.up.sql`.
- **`font-display: block` and a late-found font: preload what the first screen paints with** — `index.html`.
- **Least recently used by file time, never the one in use** — `crates/player/src/thumbs.rs` (`trim`).
- **WASAPI: opening a device in shared mode to learn whether another app holds it** — `crates/desktop/src/win.rs`
  (`audio_busy`).
- **DXGI's output colour space (HDR on) and D3D11's decoder profiles (which codecs the GPU decodes)** —
  `crates/tiers/src/lib.rs` (`probe_hdr_display`, `probe_decoders`).
- **One torrent, several downloads: the file selection as the union of what runs** — `crates/downloads/src/backend.rs`
  (`selection_after`).

## 4. The five questions

1. Idle memory fell from 398 MB to 173 MB without making anything slower to use. Which two things did the app stop
   holding, how does each come back when it is needed, and what does that cost the person the first time?
2. CI's benchmarks count allocations and bytes, not milliseconds. Why would a 10% gate on time fail CI for nothing, and
   what kind of slowdown could a count of allocations miss?
3. The cold Tier 0 Home took 5 s because of one read. Why did it cost 1.9 s cold and almost nothing warm, and why did a
   *covering* index fix it where the index it already used did not?
4. The local first frame is about 380 ms with the sound device awake and about a second with it asleep. Where does the
   second go, why did waking the device at launch not help, and what would the "picture first" option have cost?
5. sqlx 0.9 refuses `sqlx::query(&format!(...))` until the string is said to be audited. What makes a dynamic SQL string
   safe in this code base, and which one string did we bind instead of asserting safe, and why?
