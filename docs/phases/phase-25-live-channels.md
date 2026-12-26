# Phase 25 — Live Channels

**Status:** complete · **Depends on:** 19 · **Sessions:** 2

> The single file a session reads to know what it is doing. Generated from
> `SPEC.md` §15 by `tools/phasedoc/generate.py`. Working file, not a document.

## Goal

The fifth tab becomes real.

## Deliverables

M3U and M3U8 playlist import from a user-supplied URL or file; Xtream Codes credential support. XMLTV EPG parsing with a full programme guide UI — a proper timeline grid, not a list. Channel logos, categories, country grouping, and search. **No live service is built in** (ADR-0065): the three free ones once planned here (Pluto TV, Samsung TV Plus, Plex) do not allow another app to use them, so the page starts empty and adding a playlist is one field. One that publishes a way in for other apps can be added by an ADR that quotes it (ADR-0010). **The `iptv-org` index is not bundled**: it is a URL the user pastes like any other, which is cleaner and consistent with §2.1's rule that no default URL ships. HLS playback through libmpv with adaptive bitrate, the app choosing the size because mpv does not (ADR-0066). Channel favourites and recents. Recording to disk with scheduling from the EPG. Time-shift and pause-live where the stream supports it. Integration with the taste model so live content participates in recommendations where metadata allows.

## Exit criteria

- [x] **E1** A user-supplied M3U with 5,000 channels imports and browses smoothly.
- [x] **E2** EPG parses and displays correctly with a usable timeline.
- [x] **E3** Channel switching takes < 3 s.
- [x] **E4** Recording works and produces a file the local library correctly identifies.
- [x] **E5** Dead channels are detected and marked rather than hanging.

## Subtasks

- [x] **25.0** crates/live: playlists (M3U, a service's own list), guides (XMLTV), channels found in them, the guide's films found in the catalogue, what to do about a channel that stops, recording. Migration 0052 and its repository. The player: a channel kept on the disk as it comes, a recording as a player of its own.
- [x] **25.1** The app: commands, the recordings kept running, a PC kept awake and woken for them, the closing question, what is over played from the service.
- [x] **25.2** The Live screen: channels, the guide as a timeline, recordings, playlists, on tonight; the player over a channel; all of it by mouse, keyboard and pad.
- [x] **25.3** Checked: a 5,000-channel list and its guide (E1, E2), switching (E3), a recording in the library (E4), channels that are dead (E5); every rule seen to fail; the audits; a real run.
- [x] **25.4** docs/specs/live.md, the learning note, SETUP and the documents, regression check, close.

## Learning note

HLS and adaptive bitrate; XMLTV; why live streams break differently from files.

---

<!-- subtask log: appended during the phase -->

## Work log
- **25.0** crates/live: playlists (M3U, a service's own list), guides (XMLTV), channels found in them, the  · `cebdb73`
- **25.1** The app: commands, the recordings kept running, a PC kept awake and woken for them, the closing  · `e483e54`
- **25.2** The Live screen: channels, the guide as a timeline, recordings, playlists, on tonight; the playe · `51743aa`
- **25.3** Checked: a 5,000-channel list and its guide (E1, E2), switching (E3), a recording in the library · `841d92e`
- **25.4** docs/specs/live.md, the learning note, SETUP and the documents, regression check, close. · `841d92e`

<!-- closed: written at phase end -->

---

## Outcome

**Complete.** Merged as `81408d7`.

### Evidence per criterion

**E1** — A user-supplied M3U with 5,000 channels imports and browses smoothly.

> docs/eval-results.md, Phase 25, 25.3 (2026-12-26, the app on 5,000 invented channels): on the screen 0.50 s after Add; 300 frames of scrolling, median 4.1 ms, 99th 7.2 ms, one over 25 ms; 32 lines in the page. Tests: `five_thousand` (crates/live), `tools/uiaudit/live.mjs` (0 of 149 frames over 25 ms by pad).

**E2** — EPG parses and displays correctly with a usable timeline.

> docs/eval-results.md, Phase 25, 25.3 (2026-12-26, the app on 5,000 invented channels): 502,247 programmes read in 21.5 s behind the list; the timeline drawn in 60 ms, scrolled both ways with no frame over 25 ms. Tests: `src/features/live/LiveScreen.test.tsx`, `tools/uiaudit/live.mjs`.

**E3** — Channel switching takes < 3 s.

> docs/eval-results.md, Phase 25, 25.3 (2026-12-26, the app on 5,000 invented channels): 0.56 to 1.48 s from the key to the picture, 2.3 s for the first after launch, 2.85 s for a plain transport stream.

**E4** — Recording works and produces a file the local library correctly identifies.

> docs/eval-results.md, Phase 25, 25.3 (2026-12-26, the app on 5,000 invented channels): `Metropolis (1927).mkv` recorded while another channel was watched, attached to the 1927 film. Tests: crates/live/tests/desk.rs.

**E5** — Dead channels are detected and marked rather than hanging.

> docs/eval-results.md, Phase 25, 25.3 (2026-12-26, the app on 5,000 invented channels): a silent channel given up after 10.3 s, a refused one in 1.3 s, a web page in 0.56 s, each marked with its reason and passed over. Tests: `one_that_never_shows_a_picture_is_given_up_in_ten_seconds`, crates/live/src/zap.rs.

### Next phase starts by

Phase 26 (Reading) is being built on phase/26-manga. Done there and seen in the real window: the engine, the catalogue of works, the library, the reader, the Reading screen, search, Home and a film's page. Next: AniList progress (26.6), add-on chapters (26.7), then the audits (26.8): a panel fixture set in fixtures/reading, a strip at 60 fps and a pad pass in tools/uiaudit/controller.mjs. ADR-0067 and the SPEC amendment (six surfaces) go in with them.
