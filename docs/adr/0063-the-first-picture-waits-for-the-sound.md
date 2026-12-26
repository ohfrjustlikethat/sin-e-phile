# 0063 — The first picture waits for the sound: a sleeping sound device's wake is waited for

- **Status:** Accepted 2026-12-26. The author, asked P16 (docs/DECISIONS_PENDING.md): "your call"; this is the default
  that question named.
- **Date:** 2026-12-26
- **Phase:** 22
- **Amends:** `SPEC.md` section 2.3, the row "Press play → first frame (cached/local)": the budget is for the app's own
  work, measured with the sound device awake; a sleeping device's wake is waited for, and recorded beside it.

## Context

Measuring I20 (a busy sound device must not delay the picture) found something larger: when nothing has had the sound
device open for a while, Windows takes 0.6 to 1.35 s to wake it on the development machine, and a film's first frame
waits for it, whichever part opens it (before I20 mpv did; now the question I20 asks does, and mpv's own opening is then
quick). Measured in the constrained test configuration (docs/eval-results.md, Phase 22, 22.6: I20; docs/PERFORMANCE.md):

| sound device | local first frame |
|---|---|
| awake (something played a moment ago) | 363 to 373 ms |
| held by another app (I20: the film plays without sound, and says so) | 475 to 501 ms |
| asleep | 2,134 to 2,145 ms, of which the wake is 1,350 |

Waking the device at launch does not help a play that comes later: tried, and the device sleeps again.

## Decision

Picture and sound start together: a film whose sound device was asleep starts about a second later than one whose
device was awake. Not chosen:

- **Picture first, sound joining** (the film loaded with sound off and turned on at its first frame): the picture in
  about 300 ms, the sound 0.6 to 1.35 s after it. Every film on a sleeping device would start with up to a second of
  silence, and a film resumed mid-scene would lose its first second of dialogue: that reads as a fault, where a second's
  wait for both reads as a film starting.
- **Keeping the device awake** (a silent stream held open while the app runs): the device never sleeps (power on a
  laptop), and another app asking for it exclusively finds it taken.

Section 2.3's local first-frame budget is the app's own work, measured with the device awake; the wake is the
device's, waited for deliberately, and recorded beside the budget wherever it is measured, never hidden.

## Consequences

- Phase 22's E1 judges the local first frame with the device awake (363 to 373 ms at Tier 0, met) and records the
  asleep number beside it.
- If the author finds the second's wait worse than a silent start, picture-first is a contained change
  (`Player::set_sound`, I20, already turns sound on and off per film).
