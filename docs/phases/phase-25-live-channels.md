# Phase 25 — Live Channels

**Status:** in_progress · **Depends on:** 19 · **Sessions:** 2

> The single file a session reads to know what it is doing. Generated from
> `SPEC.md` §15 by `tools/phasedoc/generate.py`. Working file, not a document.

## Goal

The fifth tab becomes real.

## Deliverables

M3U and M3U8 playlist import from a user-supplied URL or file; Xtream Codes credential support. XMLTV EPG parsing with a full programme guide UI — a proper timeline grid, not a list. Channel logos, categories, country grouping, and search. Free legal FAST services as built-in options the user can enable: Pluto TV, Samsung TV Plus and Plex FAST — offered as *choices*, never defaults, and each added to `tools/guard/allowlist.txt` with its own justification and ADR (ADR-0010). **The `iptv-org` index is not bundled**: it is a URL the user pastes like any other, which is cleaner and consistent with §2.1's rule that no default URL ships. HLS playback through libmpv with adaptive bitrate. Channel favourites and recents. Recording to disk with scheduling from the EPG. Time-shift and pause-live where the stream supports it. Integration with the taste model so live content participates in recommendations where metadata allows.

## Exit criteria

- [ ] **E1** A user-supplied M3U with 5,000 channels imports and browses smoothly.
- [ ] **E2** EPG parses and displays correctly with a usable timeline.
- [ ] **E3** Channel switching takes < 3 s.
- [ ] **E4** Recording works and produces a file the local library correctly identifies.
- [ ] **E5** Dead channels are detected and marked rather than hanging.

## Subtasks

- [ ] **25.0** crates/live: playlists (M3U, a service's own list), guides (XMLTV), channels found in them, the guide's films found in the catalogue, what to do about a channel that stops, recording. Migration 0052 and its repository. The player: a channel kept on the disk as it comes, a recording as a player of its own.
- [ ] **25.1** The app: commands, the recordings kept running, a PC kept awake and woken for them, the closing question, what is over played from the service.
- [ ] **25.2** The Live screen: channels, the guide as a timeline, recordings, playlists, on tonight; the player over a channel; all of it by mouse, keyboard and pad.
- [ ] **25.3** Checked: a 5,000-channel list and its guide (E1, E2), switching (E3), a recording in the library (E4), channels that are dead (E5); every rule seen to fail; the audits; a real run.
- [ ] **25.4** docs/specs/live.md, the learning note, SETUP and the documents, regression check, close.

## Learning note

HLS and adaptive bitrate; XMLTV; why live streams break differently from files.

---

<!-- subtask log: appended during the phase -->

## Work log

