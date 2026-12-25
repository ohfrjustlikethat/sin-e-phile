# Phase 20 — learning notes

## 1. What we built

- **Lists** (20.1): named lists beside the Watchlist, each in the person's own order, with priority, notes and tags; a
  ledger page; moving by drag, Alt+Up/Down, or a pad's pick-up mode (X, the D-pad, A or B); Lists on every title.
- **Smart views** (20.2): Available now, Hard to find, Short enough for tonight, Matches your mood and Newly available,
  over any list; what the sources offered for a title recorded on every plan and by a daily check of listed titles;
  Home's "Now available from your lists". Leaving soon is not offered: nothing says it (D97).
- **Files out** (20.3): a Letterboxd export whose round trip gives the same bytes (E2), MyAnimeList's XML out, and
  Netflix, Kodi and Jellyfin in (I60).
- **Trakt** (20.4): the device-flow sign-in with the person's own app, a two-way sync under nine written rules, a write
  queue, conflicts kept, scrobbling from the player (E1 against a fake; the real account is the author's check).
- **Watch stats** (20.5): hours, directors returned to, decades, a year in film, the files on this PC (I32), share cards
  (I61). **Private sessions and hiding from history** (I59), **following a show and Upcoming** (I47), **back up and
  restore** with a daily copy and a launch check (I58).

## 2. Why

- **Each person's own Trakt app** (ADR-0059): Trakt's Development apps sign in their owner without review; a shared
  app would need a Production review, a privacy policy and a domain, which is an account outside the repo.
- **Rules before code** (docs/specs/sync.md, docs/specs/smart-views.md): sync is where data is lost quietly; writing
  the rules first, each with its test name, made "never silently losing data" (E3) checkable.
- **Links, not diffs alone**: a removal looks the same as "never synced" unless the app remembers what it synced, item by
  item. The links table is that memory, and what stops a write being sent twice.
- **A rating alone is not a watch**: needed for an exact round trip, and true of the person; Letterboxd's own export
  lists every rated film as watched anyway, so nothing real is lost.
- **A judged list, apart from the tuning list** (E4): the mood views' cut and gates were set on one real watchlist and
  judged once on another, so the judgement is not of the tuning itself.
- **Abandoned viewings are not watches**: they are kept (with completed = 0) for the taste model, and three readers
  (the sync, two exports) had to be told.

## 3. New concepts

- **A trigger keeps an invariant no writer can forget** — `crates/persistence/migrations/0038_lists.up.sql:22`.
- **Renumbering a list in one transaction** — `crates/persistence/src/repositories/lists.rs:247` (`move_entry`).
- **An optimistic update, undone on failure** — `src/features/watchlist/lists.ts:45` (`onMutate`, `onError`).
- **A held line: the D-pad sent to it as keys** — `src/lib/gamepad.ts:389` (`moveHeld`).
- **SQLite's SET reads the old row** (an upsert that knows the previous value) —
  `crates/persistence/src/repositories/availability.rs:43`.
- **An order-sensitive fingerprint** — `crates/persistence/src/repositories/profiles.rs:743` (`group_concat` in order).
- **A cut from the data, not a constant** — `crates/taste/src/views.rs:289` (`mood_cut`: the cosine at the nearest
  tenth of the index); gates by genre at `:198`.
- **Pure choosing, gathered facts** — `crates/taste/src/views.rs:99` (`plays_now`) and `crates/taste/src/stats.rs:86`
  (`compute`): every rule a unit test.
- **CSV quoting** — `crates/imports/src/letterboxd.rs:254` (`field`); a byte-identical round trip at `:282`.
- **The OAuth device flow** — `crates/sync/src/auth.rs:86` (`poll`: pending, slow down, denied, expired, a token).
- **Single-use refresh tokens, kept in one write** — `crates/sync/src/auth.rs:179` (`current`).
- **HTTP statuses as decisions** (429 wait, 420 stop that kind, 401 sign out, 5xx later) — `crates/sync/src/api.rs:49`.
- **Incremental sync by last activities** — `crates/sync/src/engine.rs:238` (`moved`).
- **Idempotency by links** — `crates/persistence/src/repositories/sync.rs:110` (`link`), `:168` (`enqueue`, once).
- **A queue that keeps what failed** — `crates/sync/src/engine.rs:819` (`push`).
- **Linking on purpose to nothing** (a scrobble Trakt counted and the app did not) — `crates/sync/src/engine.rs:276`.
- **A stateful fake server** — `crates/sync/tests/fake/mod.rs` (the rules' tests run against it).
- **Two dates for one fact** (the day a rating was given, the day this app learnt it; a view reads the later) —
  `crates/persistence/migrations/0042_rating_learnt.up.sql`.
- **Versioned files that still read old versions** — `crates/persistence/src/archive.rs:82` (`#[serde(default)]`).
- **An additive restore** — `crates/persistence/src/backup.rs:59`; **a rolling daily copy** at `:129`.
- **SQLite's own integrity check** — `crates/persistence/src/db.rs:146` (`PRAGMA quick_check`).
- **A process-wide flag behind every write** — `src-tauri/src/commands/profiles.rs:241` (`is_private`).

## 4. Five questions

1. A watch removed on Trakt is removed here, but a rating removed on Trakt is not always. What decides it, and why is a
   watch different?
2. Why does the sync keep a link for a scrobble with `local_at` "scrobble:<id>" and no watch here, and what would the
   next sync do without it?
3. The importer used to count a rating as a watch. What broke in the Letterboxd round trip because of it, and why does
   the change lose nothing from a real Letterboxd export?
4. The mood views were judged on a second watchlist. What would it have meant to judge them on the list whose results
   the genre gates were written after seeing?
5. Why are the Trakt access and refresh tokens kept as one secret rather than two, and what goes wrong if the app
   crashes between writing a new refresh token and using it?
