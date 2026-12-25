# Phase 20 — Watchlist and External Sync

**Status:** complete · **Depends on:** 19 · **Sessions:** 1–2

> The single file a session reads to know what it is doing. Generated from
> `SPEC.md` §15 by `tools/phasedoc/generate.py`. Working file, not a document.

## Goal

The watchlist becomes a tool a cinephile actually uses, connected to the services they already use.

## Deliverables

**Watch stats** (ADR-0043): a private page of hours watched, the directors and decades the viewer returns to, and their year in film; nothing leaves the PC. Watchlist with multiple named lists, drag-and-drop ordering, priority, notes, and tags. Smart views: "available now", "hard to find", "short enough for tonight", "leaving soon" where determinable, "matches your current mood". Availability tracking — the watchlist knows what has become newly available and surfaces it. **Two-way sync**: Trakt (watch history, ratings, collection, and live scrobbling during playback), Letterboxd (CSV import and export — no public write API), IMDb ratings export import, MAL/AniList (import and export, with anime list status mapping). Conflict resolution rules for two-way sync, documented and tested. Sync status UI showing what synced, when, and any conflicts.

## Exit criteria

- [ ] **E1** Trakt scrobbling correctly marks items watched at the right threshold. — *carried to Phase 21*
- [x] **E2** A round-trip Letterboxd export → import → export preserves all data.
- [x] **E3** Sync conflicts are detected and resolved per the documented rules, never silently losing data.
- [ ] **E4** Smart views return sensible results on a real watchlist. — *carried to Phase 22*
- [x] **E5** Sync failures degrade gracefully and never block the app.

## Subtasks

- [x] **20.0** Plan and decisions: ADR-0059 (Trakt through each person's own Development app, device flow, client id only, no key ships; Trakt's 2026 guides re-verified into docs/SETUP.md); docs/specs/sync.md, the conflict rules with a named test per rule, committed before any sync code (E3); the lists data model chosen. DONE 2026-12-25 (2788525): the ADR, the nine rules, SETUP.md re-verified, the ADR index brought up to 0059. Lists: the Watchlist stays watchlist_items (every reader keeps working) and gains position, priority and note; named lists use the collections and collection_items tables 0004 made for user lists and nothing has used yet (position and note already there; priority and added_at added); tags belong to a title for a profile, in one table, so a tag means the same on every list.
- [x] **20.1** The watchlist as a tool: named lists beside the Watchlist, order by drag and drop and by pad, priority, notes and tags; a migration, a repository with every method in repository_surface.rs, IPC, the Watchlist page grown into lists (src/features/watchlist/). DONE 2026-12-25: migration 0038 and ListRepository (88085e3; the placing trigger and the back-fill each seen to fail), Home's fingerprint follows the watchlist's order (26c7e72, seen to fail), the page and a Lists button on every title (320edb0, 2b-style ledger capped at 1120px). Pad: X picks a line up, the D-pad moves it (src/lib/gamepad.ts moveHeld), A or B puts it down; LB/RB were first given to moving and trapped a pad cycling tabs (seen in the pad flow), so they stay the tabs. The archive (crates/persistence/src/archive.rs) does not yet carry lists, order, priority, notes or tags: 20.6's backup (I58) adds them.
- [x] **20.2** Smart views and availability (E4): available now, hard to find, short enough for tonight, leaving soon where determinable, matches your mood; newly available tracked and surfaced on Home and the list; judged on a real watchlist by rules written before the run. DONE 2026-12-25: rules first (docs/specs/smart-views.md, a7f896b; the moods' genre gates 02ff07a before their code); migration 0039 and the sources' answers recorded on every plan and by a daily check of listed titles (302fa63, b41dc24; Settings, Sources switch f797251); sinephile_taste::views, each rule a test (seen to fail); the page's view row and Home's 'Now available from your lists' (48a808d); eval views (a7b01e0). Leaving soon not offered (no source says it; D97). E4: four views met; Matches your mood 4 of 6 moods within the bar on the judged list, so NOT met (docs/eval-results.md, Phase 20).
- [x] **20.3** Files out and round trips (E2): Letterboxd CSV export whose export -> import -> export is the same; MAL XML export with anime status mapping; I60 Netflix viewing-activity CSV, Kodi and Jellyfin watched state. DONE 2026-12-25: the round-trip rule first (docs/specs/sync.md section 5, ab36e96); letterboxd::export and the reader's dates, tags and lists (023c704, 93665dc after a truncated edit); MAL export (175678c, 5c25c09); Settings, Profiles export buttons (b407ae9); Netflix and Kodi (dbe4d76); Jellyfin by its API (15f2488). A rating alone is no longer a watch (Letterboxd's own export lists rated films as watched); eval import unchanged (598 right, 0 wrong, 349 ratings, 548 watches). A title with no year is placed only when plainly one (100x the votes of the next).
- [x] **20.4** Trakt (E1, E3, E5): device-flow sign-in per profile, tokens refreshed with the single-use refresh token written atomically, two-way history, ratings and watchlist by /sync/last_activities, collection out, a write queue in the database, 429/420/5xx handled, live scrobbling from the player; tested against a fake Trakt; Settings, Sync. DONE 2026-12-25: crates/sync (cb082a4): auth (device flow, one DPAPI secret for both tokens), engine (the nine rules, links, queue, conflicts, unplaced), scrobble; migration 0040 and SyncRepository in the surface test; abandoned viewings never travel (49cf840, also fixed in the Letterboxd and MAL exports); in the app (c0bdfb5): Settings, Profile's Trakt (kept inside Profile: the author's nine sections stand), hourly sync from the launch loop, scrobbles from the player and end_viewing. Films' ratings only: a show's season ratings (ADR-0056) are not sent to Trakt yet (D98).
- [x] **20.5** Watch stats (ADR-0043): hours watched, the directors and decades returned to, the year in film, private; I32 library statistics; I61 a share card saved as an image. DONE 2026-12-25 (8d3cea1): sinephile_taste::stats (pure, each number a test; abandoned viewings count their time, never as a film, seen to fail), LibraryRepository::file_shapes in the surface test, watch_stats and save_share_card, src/features/stats/ (opened from Settings, Profile, 'See <name>'s watching', Back to Settings), the card drawn flat on a canvas.
- [x] **20.6** Appendix F's rest for Phase 20: I47 follow a show and an Upcoming page; I58 back up and restore (one file, a daily backup kept seven days, an integrity check at launch); I59 a private session and hiding a title from history. The archive and the backup carry 20.1's lists, order, priority, notes and tags. DONE 2026-12-25: I59 (1af1967: a private session that keeps nothing and says so in the masthead; Hide from your history); I47 (2a854a7: migration 0041, Follow on a show's page, the Watchlist page's Upcoming tab: AniList's dated airings and this month's new episodes; the catalogue has no air dates); I58 (46b5e7b: archive version 2 with ratings, which it had never carried, season ratings, lists, tags and profile settings, still reading version 1; one backup file of every profile, restored by name and additively; a daily copy kept seven; PRAGMA quick_check at launch; Settings, About).
- [x] **20.7** Close: learning note (OAuth device flow, two-way sync and conflicts, idempotency), HOW_IT_WORKS, README, the author batch (Trakt on their own account, Phase 19 E11, Phase 7 E7, Phase 14 E6), regression check, merge and tag phase-20.

## Improvements assigned (SPEC.md Appendix F)

Deliverables, not exit criteria: each is done or carried by name at close (ADR-0046).

- [x] **I32** (S) Library statistics: hours, size by resolution and codec · `8d3cea1`
- [x] **I47** (M) Follow a show, and an Upcoming page: new episodes of followed shows by date · `2a854a7`
- [x] **I58** (M) Back up and restore: one file of profiles, history, ratings, watchlist and settings (never the catalogue); a daily backup kept seven days; an integrity check at launch · `46b5e7b`
- [x] **I59** (S) Private session: watch without recording history or changing taste; hide a title from history · `1af1967`
- [x] **I60** (M) Import a Netflix viewing-activity CSV, and watched state from Kodi and Jellyfin · `dbe4d76, 15f2488`
- [x] **I61** (S) A share card: a film with your rating, or your year in film, saved as an image · `8d3cea1`

## Risks named by this phase

- **R11** — Third-party API terms change under the project *(new, Phase 0)*

## Learning note

OAuth device flow; two-way sync and conflict resolution; why sync is harder than it looks; idempotency.

---

<!-- subtask log: appended during the phase -->

## Work log
- **20.0** Plan and decisions: ADR-0059 (Trakt through each person's own Development app, device flow, clie · `2788525`
- **20.1** The watchlist as a tool: named lists beside the Watchlist, order by drag and drop and by pad, pr · `320edb0`
- **20.2** Smart views and availability (E4): available now, hard to find, short enough for tonight, leavin · `a7b01e0`
- **20.3** Files out and round trips (E2): Letterboxd CSV export whose export -> import -> export is the sa · `15f2488`
- **20.4** Trakt (E1, E3, E5): device-flow sign-in per profile, tokens refreshed with the single-use refres · `c0bdfb5`
- **20.5** Watch stats (ADR-0043): hours watched, the directors and decades returned to, the year in film,  · `8d3cea1`
- **20.6** Appendix F's rest for Phase 20: I47 follow a show and an Upcoming page; I58 back up and restore  · `46b5e7b`
- **20.7** Close: learning note (OAuth device flow, two-way sync and conflicts, idempotency), HOW_IT_WORKS, · `7ddbc7a`

<!-- closed: written at phase end -->

---

## Outcome

**Complete.** Merged as `7ddbc7a`.

### Evidence per criterion

**E1** — Trakt scrobbling correctly marks items watched at the right threshold.

**Not met; carried to Phase 21.** The app's half is built and tested against a fake Trakt applying the documented threshold; whether Trakt itself marks the 95% stop watched and keeps the 50% one's place needs a real account, which only the author has (their own Development app, ADR-0059). Asked in docs/MANUAL_TESTS.md's Phase 20 batch; the author asked to keep going, so Phase 21's author batch receives it.

> MEASURED 2026-12-25 (cb082a4, c0bdfb5): `cargo test -p sinephile-sync --test rules a_stop_past_the_threshold_is_a_watch_and_one_before_it_is_a_place`, against a fake Trakt applying the 80% scrobble threshold: a stop at 95% counted by both is linked to the app's watch and never sent again; at 85% Trakt counts it, the app (credits or 90%) does not, it is said and does not become a watch here; at 50% Trakt keeps the place; seen to fail with the link not written. The app sends the exact progress and records Trakt's answer rather than assuming the threshold. NOT MET until checked on a real Trakt account (the author's own app): asked in Phase 20's author batch.

**E2** — A round-trip Letterboxd export → import → export preserves all data.

> MET 2026-12-25 (023c704, 93665dc): `cargo test -p sinephile-imports --test import a_letterboxd_export_imported_and_exported_again_is_the_same_files`: a profile's history (watch days with a rewatch and two watches on one day, dated ratings incl. one with no watch, a dated Watchlist, tags, a named list in its own order with notes and a description, a title with a comma and quotes, a show left out) exported, imported into a fresh profile and exported again gives the same files byte for byte (watched, diary, ratings, watchlist, lists/), and the files hold what docs/specs/sync.md section 5 says; seen to fail with the importer dropping the saved day ('watchlist.csv differs after the round trip'). What Letterboxd's format cannot hold (the Watchlist's order, priority, notes; season ratings; times of day) is listed there and said beside the export buttons.

**E3** — Sync conflicts are detected and resolved per the documented rules, never silently losing data.

> MET 2026-12-25 (cb082a4, 49cf840): `cargo test -p sinephile-sync --test rules`: each of docs/specs/sync.md's nine rules is a test against a stateful fake Trakt (first sync a union; one sitting within 10 minutes; a removal loses to a newer change; both rated, the newer wins and the older is kept as a conflict with 'use this instead'; unmatched waits and is placed after a catalogue refresh; a sync run twice sends nothing; a failed push stays queued; the app answers while Trakt hangs; scrobbles reported, Trakt decides), each seen to fail by breaking the code its rule protects (rules 1, 2 and 6 by a real bug, local watches read before the pull; rules 3, 4, 5, 7, 8 and 9 by mutation).

**E4** — Smart views return sensible results on a real watchlist.

**Not met; carried to Phase 22.** Four views meet their definitions both ways on a real watchlist; Matches your mood is right for 10 of 13 on the judged list, 4 of 6 moods within the bar. The cause is the one B19 found for search: plot-first documents say what a film is about, rarely how it feels. B19's option (a), thematic documents from Wikidata re-embedded, is Phase 22's (decided by the author), so Phase 22 receives this with Phase 5 E3 and E4; the author's own-watchlist look is asked in Phase 20's batch too.

> MEASURED 2026-12-25 (a7b01e0, b41dc24): `SINEPHILE_DATA_DIR=<copy> target/release/eval.exe views --ask --from 1150` (docs/specs/smart-views.md section 3; a real 50-film watchlist from MovieLens' most-rated, judged once): Available now (4), Hard to find (46), Short enough for tonight (32 at 21:30) and Newly available (0 on a first answer) each hold exactly what their definition says, checked both ways against facts read straight from the database; Leaving soon not offered (no source says it, D97). Matches your mood, by meaning at the nearest tenth with genre gates: 13 shown in the moods' first fives, 3 off; 4 of 6 moods within 'at most one in five off', Strange and dreamlike (1 of 2) and Quietly devastating (1 of 3) not. NOT MET for the mood view: plot-first documents sit at much the same distance from every mood (B19's cause). Tuning runs and the 2% cut tried first are in docs/eval-results.md, Phase 20.

**E5** — Sync failures degrade gracefully and never block the app.

> MET 2026-12-25 (cb082a4, c0bdfb5): `cargo test -p sinephile-sync --test rules a_failed_push_stays_queued_and_goes_later the_app_answers_while_trakt_hangs`: a 503 leaves the write queued with its attempt and reason, a 420 says Trakt's account limit, and Trakt back sends it; while every request hangs the app rates, saves and reads the watchlist within 2 s, and every request carries a 20 s limit (seen to fail without it). Every sync runs off the command's path (background from the launch loop, sign-in and Sync now), and Settings says the last error in words, never a dialog.

### Debt incurred

- **D97** Leaving soon (Phase 20's smart views, 'where determinable') is not offered: no source the app speaks says when a title leaves it. The stream cache could say it of a streamed title (its next evictions, ADR-0057), which needs each streamed torrent mapped to its title when it is opened (the cache keys streams by info hash only). Small; worth it only if streamed-and-paused films are common. Revisit in Phase 22, where the stream cache's working is measured.
- **D98** Trakt sync sends and receives films' ratings only. A show is rated by season here (ADR-0056); Trakt holds season ratings at /sync/ratings/seasons (show ids and the season number). Mapping them both ways, with the same rules as films' ratings, is the follow-up; until then a show's season ratings stay here and are not overwritten by Trakt.
- **D99** Home's E1 (Phase 19: 20 rails painted under 800 ms at 4x CPU throttle, `node tools/uiaudit/home.mjs`) has lost its margin under the Chrome the harness drives, which updated itself to 159.0.8154.113 at 02:48 on 2026-12-25, after Phase 19's 582 to 636 ms were recorded (00:16). Since then the cold first load is 766 to 841 ms for phase-19's own build and 730 to 868 ms for Phase 20's; warm loads unchanged (204 to 372 ms). A probe of the first load: DOMContentLoaded at about 150 ms (60 warm), the rest running Home's first render without V8's code cache. Splitting twelve screens off (main chunk 635 to 363 KB) left it at 802 to 829 ms, since V8 only fully compiles what runs, so it was reverted. Phase 22 (performance on Tier 0, measured in WebView2) to make Home's first render cheaper on a cold engine (what runs before the first rail paints) so the budget holds with margin.

### Next phase starts by

Phase 21, 21.0: write docs/adr/0060-shell-integration.md (every registration per user under HKCU from one manifest that Settings' Remove from Windows and the uninstaller both read; the overlay slot limit, R5; shell extensions as a COM DLL crate), then 21.1 in a new crate crates/shell (testable registry manifest: what is written, and that removal leaves nothing, checked against a scratch HKCU key) and src-tauri/src/commands/ for single instance and magnet: forwarding.
