# Phase 27 — Connected Playback

**Status:** complete · **Depends on:** 11 · **Sessions:** 2

> The single file a session reads to know what it is doing. Generated from
> `SPEC.md` §15 by `tools/phasedoc/generate.py`. Working file, not a document.

## Goal

Playback leaves the desktop.

## Deliverables

**DLNA/UPnP renderer discovery** and casting, with the app as a full remote (transport controls, seek, track selection). **Chromecast** support via the Cast protocol, with conversion by the shipped libmpv where the receiver doesn't support the source (ADR-0070), and only then. A local HTTP serving layer so a cast device can pull from the torrent stream. **Watch Together**: synchronised playback with a friend, directly between the two PCs, or by a tiny optional self-hosted relay when no way between them is open (ADR-0071; no mandatory server), with play/pause/seek sync, drift correction, and text chat. A join-by-link or join-by-code flow.

## Exit criteria

- [ ] **E1** Casting works to at least one real DLNA renderer and one Chromecast. — *carried to Phase 28*
- [x] **E2** Transcoding engages only when required, and is documented.
- [x] **E3** Watch Together keeps two clients within 500 ms of each other over a 90-minute film.
- [x] **E4** Watch Together degrades gracefully when a peer disconnects.
- [x] **E5** No mandatory server component was introduced.

## Subtasks

- [x] **27.0** Casting to a DLNA renderer: found on the network, played, paused, sought and its tracks chosen from here; what is played served from this PC to that one device, with a token.
- [x] **27.1** Chromecast: found, launched, controlled; what the receiver cannot play made into what it can, and only then.
- [x] **27.2** Watch Together: a room by link or code, in step within 500 ms, a peer that leaves, chat; with no server anyone has to run.
- [x] **27.3** All of it by mouse, keyboard and pad; checked against a renderer, a receiver and a peer made on this PC, every rule seen to fail; judged in the real window.
- [x] **27.4** docs/specs/connected.md, the learning note, SETUP and the documents, regression check, close.

## Learning note

DLNA/UPnP discovery; the Cast protocol; transcoding versus remuxing; a sealed connection from a shared secret; clock synchronisation and drift correction.

---

<!-- subtask log: appended during the phase -->

## Work log
- **27.0** Casting to a DLNA renderer: found on the network, played, paused, sought and its tracks chosen f · `40eb388`
- **27.1** Chromecast: found, launched, controlled; what the receiver cannot play made into what it can, an · `e0bb08f`
- **27.2** Watch Together: a room by link or code, in step within 500 ms, a peer that leaves, chat; with no · `16d8bfa`
- **27.3** All of it by mouse, keyboard and pad; checked against a renderer, a receiver and a peer made on  · `ca2faa9`
- **27.4** docs/specs/connected.md, the learning note, SETUP and the documents, regression check, close. · `38a0fb8`

<!-- closed: written at phase end -->

---

## Outcome

**Complete.** Merged as `9db6b29`.

### Evidence per criterion

**E1** — Casting works to at least one real DLNA renderer and one Chromecast.

**Not met; carried to Phase 28.** Only a real screen is missing, and putting a film on somebody's monitor, or having a Chromecast, is the author's: docs/MANUAL_TESTS.md, 'Another screen, and a friend'.

> BUILT AND TESTED, not yet done on a real one: a DLNA television and a Chromecast made on this PC, found, played on, paused, sought and followed to the end (crates/cast/tests/television.rs a_television_is_found_and_played_on_from_the_middle_to_the_end; chromecast.rs a_chromecast_is_launched_given_a_film_with_subtitles_and_driven); the real window drove the made television. A Samsung Smart Monitor on the author's network answers as a DLNA screen and said what it plays (`cargo run -p sinephile-cast --example screens`); nothing was put on it.

**E2** — Transcoding engages only when required, and is documented.

> `cargo test -p sinephile-cast --lib plan` -> a_film_a_device_plays_is_sent_as_it_is, it_is_converted_only_for_a_reason_that_can_be_said (crates/cast/src/plan.rs; each rule seen to fail, docs/eval-results.md Phase 27); what_arrives_is_the_file_itself_or_the_film_from_the_place_asked_for (crates/cast/tests/evening.rs) compares the bytes. Documented: docs/specs/connected.md section 1, ADR-0070.

**E3** — Watch Together keeps two clients within 500 ms of each other over a 90-minute film.

> MEASURED 2026-12-27 (docs/eval-results.md, 'Two players kept together'): two copies of the shipped player and rules, one film, 30 to 110 ms of delay each way, 90.2 minutes with two pauses, two skips and one leaving and coming back: 5,337 comparisons while playing, worst 0.139 s, 99 in 100 under 0.027 s; of all 5,409, four over 0.5 s, each the one second of a skip or the start. The app's own window with a friend, 55 minutes: worst 0.170 s. And ninety minutes simulated with drifting clocks, in CI: `cargo test -p sinephile-together --lib two_players_stay_within_half_a_second_for_ninety_minutes`.

**E4** — Watch Together degrades gracefully when a peer disconnects.

> `cargo test -p sinephile-together --test evening` -> whoever_goes_the_other_ones_film_goes_on, a_line_that_breaks_is_opened_again (each seen to fail); in the real window (2026-12-27) the app closed with the friend at minute 55: the friend was told 'probe closed the room' and their film went on at its ordinary speed.

**E5** — No mandatory server component was introduced.

> Two PCs meet by a code and talk directly: a_friend_comes_in_by_the_code_and_the_two_stay_together (crates/together/tests/evening.rs) with no relay set. The relay (crates/together/src/bin/relay.rs) is optional, empty by default, and never named: docs/specs/connected.md section 3, ADR-0071.

### Debt incurred

- **D113** A FILM MADE FOR ANOTHER SCREEN IS ALWAYS ENCODED (Phase 27, docs/specs/connected.md 1): a Chromecast that would take the picture and only not the container or the sound gets a picture made again, because the player's encoder cannot copy a stream. FFmpeg's own muxers are in the shipped libmpv but not reachable through its interface. It costs the processor's time and some quality, never the film. A remux by hand (Matroska read in Rust, fragmented MP4 written) is about a week's work and would serve H.264 films in Matroska on older Chromecasts, which is the common case there; the televisions met open Matroska themselves.
- **D114** WHAT PHASE 27 COULD NOT BE SHOWN ON: a real television and a real Chromecast (27 E1), a router's own door opening (made routers only), two homes. In the batch of manual checks. If the Samsung Smart Monitor on the author's network refuses something, its answer is in the app's log under `cast`.
- **D115** THE PAGE'S OWN MEMORY IS NOT BESIDE THE DATA. The tab it was left on, the film that was playing, the pad's settings and the player's keys are in WebView2's folder (%LOCALAPPDATA%\dev.sinephile.app), one for every copy of the app: a portable copy moved to another PC leaves them behind, and a test run changes them for the installed app. For Phase 28 (packaging): set WEBVIEW2_USER_DATA_FOLDER to <data>/webview before the first window, and take `Default/Local Storage` over from the old folder once. Measure cold start with the new folder empty and full. Until then a test window is opened with WEBVIEW2_USER_DATA_FOLDER set to scratch, beside SINEPHILE_DATA_DIR.
- **D116** WHY THE LIBRARY COULD NOT BE OPENED IS SAID IN THE DATABASE'S WORDS (src/app/LibraryOpening.tsx: 'error returned from database: (code: 26) file is not a database'), and the only way on is to start again. For Phase 28's audit of what goes wrong: plain words for a full disk, a folder that cannot be written, a damaged file and a newer copy's file, with the offer to restore a backup where that is the way out.

### Next phase starts by

Phase 27 is closed and the author has the report. Phase 28 starts when they answer or say continue: read SPEC.md section 15's Phase 28 entry and docs/phases/phase-28-hardening-packaging.md; its first subtask is a table of every criterion with carried_to_phase 28 in this file, split into what needs the author's hands (docs/MANUAL_TESTS.md) and what does not, with I31 and I66 to I70 of SPEC.md Appendix F beside it.
