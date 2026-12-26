# Phase 24 — Binge Intelligence

**Status:** complete · **Depends on:** 11, 12 · **Sessions:** 1–2

> The single file a session reads to know what it is doing. Generated from
> `SPEC.md` §15 by `tools/phasedoc/generate.py`. Working file, not a document.

## Goal

Watching a series feels as smooth as it does on a commercial streamer.

## Deliverables

**Intro detection** by audio fingerprinting across episodes of a season — find the common segment, and offer a "Skip Intro" button positioned exactly right. **Recap detection** using the same approach plus subtitle heuristics. **Credit detection** via scene-change and audio analysis, driving a next-episode prompt that appears at the right moment rather than a fixed offset from the end. Chapter extraction from container metadata where present, generated where not. Seamless next-episode transition: prefetch and pre-buffer the next episode during the current one's credits so it starts instantly. Binge state: remembering where you are in a series across sessions and profiles. "Skip intro" preference learned per user — someone who never skips stops being asked.

## Exit criteria

- [ ] **E1** Intro detection is accurate to within 2 s on a test set of 10 series across different runtimes and structures. — *carried to Phase 28*
- [x] **E2** Next episode starts in < 1 s when prefetched.
- [x] **E3** Detection runs in the background without affecting playback.
- [ ] **E4** Failures are silent — no intro detected means no button, never a wrong button. — *carried to Phase 28*

## Subtasks

- [x] **24.0** crates/segments: openings by sound shared between a season's episodes, their two edges by the pictures there; recaps by lines repeated from earlier episodes; credits by the picture; chapters where scenes change; named chapters first. Rules chosen on tuning sets, judged once on sealed ones.
- [x] **24.1** crates/binge and migration 0051: which copies to read and when, a stream read as it comes, prints kept, evidence by FFmpeg, habits; the reading thread behind everything else.
- [x] **24.2** The player: Skip intro, recap and credits (pad A, Enter), learnt from; the next episode made ready and played in the same player; the sleep timer (I02), Still watching? (I03), chapters listed (I08).
- [x] **24.3** Sound and subtitles: night mode (I04), a show remembers its sound, subtitles and shift (I05), a second language (I06), Try the next subtitle (I11), subtitles in the torrent and a stream's hash (I53, D70, D71).
- [x] **24.4** Streams and picture: a stall says why and offers Download instead (I07), A-B repeat (I09), automatic deinterlacing (I10).
- [x] **24.5** Shows: a random episode (I12), a season downloaded in one press and the next N kept downloaded (I13).
- [x] **24.6** D107 fixed and measured; D106 decided.
- [x] **24.7** The evaluation: sealed sets of series labelled by eye before the detector sees them, one run each of the frozen detector (E1); E2 and E3 in the real app; E4; every rule seen to fail; eval intros as a harness. On the way: an episode nothing can play is not offered (c5866f0), a small show's episodes are read when its page opens (c0480a9), web streams get Skip intro (3cb6b41).
- [x] **24.8** docs/specs/binge.md, the learning note, SETUP and the author's page, regression check, close.

## Improvements assigned (SPEC.md Appendix F)

Deliverables, not exit criteria: each is done or carried by name at close (ADR-0046).

- [x] **I02** (S) Sleep timer: stop in 30, 60 or 90 minutes, or at the end of this episode · `c58d719`
- [x] **I03** (S) "Still watching?" after three episodes played with no input · `c58d719`
- [x] **I04** (S) Night mode: the volume levelled so speech is audible and loud scenes are not, per profile · `5cdadf0`
- [x] **I05** (S) Per-series memory of the audio track, the subtitle track and the subtitle delay · `5cdadf0`
- [x] **I06** (M) Two subtitle languages at once · `5cdadf0`
- [x] **I07** (M) What is buffered shown on the seek bar for streams and torrents; a stall says why (peers, speed against what is needed) and offers "Download instead" · `5cdadf0`
- [x] **I08** (S) Chapter marks on the seek bar and a chapter list in the panel · `c58d719`
- [x] **I09** (S) A–B repeat · `5cdadf0`
- [x] **I10** (S) Automatic deinterlacing · `5cdadf0`
- [x] **I11** (S) "Try the next subtitle": one press when the chosen one is wrong · `5cdadf0`
- [x] **I12** (S) Play a random episode of a show · `5cdadf0`
- [x] **I13** (M) A whole season downloaded in one press; optionally the next N unwatched episodes of a followed show kept downloaded, from the user's own sources · `5cdadf0`
- [x] **I53** (M) Subtitle files inside a torrent used (D70); a stream hashed for subtitle lookup (D71) · `5cdadf0`

## Learning note

Audio fingerprinting; finding a common subsequence across files; scene-change detection; prefetching and its memory cost.

---

<!-- subtask log: appended during the phase -->

## Work log
- **24.0** crates/segments: openings by sound shared between a season's episodes, their two edges by the pi · `d093d66`
- **24.1** crates/binge and migration 0051: which copies to read and when, a stream read as it comes, print · `afbb076`
- **24.2** The player: Skip intro, recap and credits (pad A, Enter), learnt from; the next episode made rea · `c58d719`
- **24.3** Sound and subtitles: night mode (I04), a show remembers its sound, subtitles and shift (I05), a  · `5cdadf0`
- **24.4** Streams and picture: a stall says why and offers Download instead (I07), A-B repeat (I09), autom · `5cdadf0`
- **24.5** Shows: a random episode (I12), a season downloaded in one press and the next N kept downloaded ( · `5cdadf0`
- **24.6** D107 fixed and measured; D106 decided. · `c64dd78`
- **24.7** The evaluation: sealed sets of series labelled by eye before the detector sees them, one run eac · `86ae285`
- **24.8** docs/specs/binge.md, the learning note, SETUP and the author's page, regression check, close. · `f1cea44`

<!-- closed: written at phase end -->

---

## Outcome

**Complete.** Merged as `e634f2d`.

### Evidence per criterion

**E1** — Intro detection is accurate to within 2 s on a test set of 10 series across different runtimes and structures.

**Not met; carried to Phase 28.** Section 10.9: five sealed attempts, each after a different fix. The line is every button within 2 s; what is left is mostly buttons that land early (they show some titles, and skip nothing). Phase 28 runs one more sealed set with what real libraries have shown by then, or records it as not met in the case study.

> MEASURED, NOT MET: `eval intros <folder> <set>` (fixtures/intros/labels.tsv, labels committed before each set's one run; docs/eval-results.md 24.7). Five sealed sets, 76 series: wrong buttons 1 of 17 (C), 15 of 59 (D), 13 of 41 (E), 15 of 44 (F), 6 of 23 (G, 5a89cf2: 17 right, 20 rightly silent, 3 missed). After each set's faults were fixed, all 98 series, tuned on: 228 right, 28 wrong of 256 (bfb3abb).

**E2** — Next episode starts in < 1 s when prefetched.

> docs/eval-results.md 24.7 (E2): in the real app (3cb6b41, debug build), press of the next-episode card to the first picture 62 and 74 ms for files on this PC, 627 to 642 ms from a web source answering in 80 ms at 4 MB/s, both made ready; target 1,000 ms.

**E3** — Detection runs in the background without affecting playback.

> docs/eval-results.md 24.7 (E3): in the real app (ab30b11, debug build) a 1080p24 episode dropped 0 frames in 75 s while six episodes of its season were read behind it for 72 of them, 0 in 70 s with the app and its readers held to four logical processors, and 0 in 75 s from a web stream whose start was written out and read; 0 in 31 s with nothing to read. mpv's frame-drop-count, asked every second.

**E4** — Failures are silent — no intro detected means no button, never a wrong button.

**Not met; carried to Phase 28.** Judged by the same sealed sets as E1: 'never' is not something they show. Carried with it to Phase 28.

> HALF MET: silence holds: on sealed sets F and G, 40 of 40 episodes that owe no button got none; without FFmpeg, on Tier 0 or with a first episode alone there is no button and nothing is said (crates/binge tests). A WRONG BUTTON STILL HAPPENS: sealed set G 3 of 23 skipped a six-second greeting (fixed since, bfb3abb), sealed set F 8 of 44 skipped some of the programme, worst 11 s (fixed in 5a89cf2). A press is undone by 'Go back' on the same button (PlayerScreen.test.tsx).

### Debt incurred

- **D108** WASAPI UNDER-RUN 0.8 S AFTER THE SOUND DEVICE WAKES (seen while measuring Phase 24's E3, mpv's log at `v`): once a film, with files on this PC too, not every time, and with nothing being read or written meanwhile. Nobody has heard it: whether it is audible needs ears (docs/MANUAL_TESTS.md). If it is, the lever is a longer first buffer (`audio-buffer`) while the device wakes (ADR-0063).

### Next phase starts by

Phase 25 on branch phase/25-live-channels. 25.0 is committed there (cebdb73: crates/live, migration 0052, crates/player/src/live.rs; cb71e29: SPEC 4.13.0, ADR-0065, ADR-0066). Next, 25.1: src-tauri/src/commands/live.rs over sinephile_live, with player::begin_channel, a recordings loop, sinephile_desktop::win::wake_at, and closing.rs counting recordings; then the screens in src/features/live/. After Phase 26, report to the author.
