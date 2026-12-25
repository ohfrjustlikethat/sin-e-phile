# Phase 20 — Watchlist and External Sync

**Status:** in_progress · **Depends on:** 19 · **Sessions:** 1–2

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
- [ ] **20.7** Close: learning note (OAuth device flow, two-way sync and conflicts, idempotency), HOW_IT_WORKS, README, the author batch (Trakt on their own account, Phase 19 E11, Phase 7 E7, Phase 14 E6), regression check, merge and tag phase-20.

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
