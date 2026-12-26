# Phase 24 — Binge Intelligence

**Status:** in_progress · **Depends on:** 11, 12 · **Sessions:** 1–2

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
- [ ] **24.8** docs/specs/binge.md, the learning note, SETUP and the author's page, regression check, close.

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
