# Phase 24 — learning notes

## 1. What we built

- **Openings, recaps and credits found by comparing a season's episodes** (24.0, `crates/segments`): small prints of
  their sound and pictures are slid past each other, and what comes back near the start is the titles.
- **Reading behind everything else** (24.1, `crates/binge`): which copies to read and in what order, streams read as they
  come without fetching anything twice, prints kept so that a new episode costs only its own reading.
- **The player runs on** (24.2): Skip intro, recap and credits; the next episode made ready during the credits; a sleep
  timer; "Still watching?".
- **Sound and subtitles** (24.3): night mode, a show that remembers its tracks, two languages at once, one press for the
  next subtitle.
- **Stalls that say why, a part played over and over** (24.4); **a season in one press, a random episode** (24.5).
- **An evaluation nobody could cheat** (24.7): 98 series labelled by eye, five of the seven sets before the detector had
  seen them. It failed all five, and the numbers say by how much. `docs/specs/binge.md` has the method.

## 2. Why

- **No button beats a wrong one.** A missing Skip intro costs ten seconds; a wrong one costs the first scene.
- **Two witnesses, because each lies in its own way.** A theme plays on under the story, so sound ends late. A frame drawn
  round the whole programme, or two people seated alike, makes pictures agree when nothing does.
- **A sealed test can be used once.** After looking at what it got wrong and changing the rules, that set is practice.
  The rules scored 97% on the shows they were tuned on and 68% on the next fourteen.
- **Mutation: break a rule and see which test notices.** Twenty-nine of fifty-two rules could be broken without one
  failing, all ten of the credits' among them; each now has a test made from the reason the rule exists.
- **The player already has the web stream.** Asking the server for it again would double somebody's traffic, so the
  player writes down what it holds.
- **Using the app found what tests had not**: a next episode nothing could play, a small show with no episodes at all,
  and no button ever on a web stream.

## 3. New concepts

- **Audio fingerprint: one bit per pair of pitch bands, up or down (Haitsma and Kalker)** — `crates/segments/src/sound.rs`.
- **A bit that also says how sure it is (a mask)** — `crates/segments/src/sound.rs:28`.
- **Difference hash of a picture; Hamming distance by `count_ones`** — `crates/segments/src/look.rs`.
- **Finding a common stretch: one diagonal at a time, best run by running sum (Kadane, and X-drop from BLAST)** —
  `crates/segments/src/compare.rs:105`.
- **Votes among neighbours, half of them needed** — `crates/segments/src/season.rs:322`.
- **Borrowing a worn copy's answer from the clean ones** — `crates/segments/src/season.rs:180`.
- **Process priority: a child that yields to the player (`creation_flags`)** — `crates/segments/src/read.rs:71`.
- **An asynchronous command to a C library** — `crates/player/src/ffi.rs:232`.
- **A file read while it is still being written** — `crates/player/src/player.rs:400`.
- **SQLite: a transaction that will write must say so at its start (`BEGIN IMMEDIATE`)** —
  `crates/persistence/src/db.rs:175`.
- **A trait so that rules can be tested without FFmpeg** — `crates/binge/src/evidence.rs:23`.
- **A cache with a budget, the least recently used out** — `crates/binge/src/shelf.rs:77`.
- **A pure function that follows the film (state in, state and step out)** — `src/features/player/skips.ts:56`.
- **A store that outlives a screen but not the app** — `src/features/player/evening.ts`.
- **Waiting longer each time (backoff)** — `crates/player/src/patience.rs`.
- **A sealed test set** — `fixtures/intros/labels.tsv`, `tools/eval/src/intros.rs`.

## 4. The five questions

1. Two copies of one theme are compressed differently and one is quieter. Why do their prints still agree, when almost
   no number in the two files is the same?
2. The theme goes on playing for ten seconds under the first scene. How does the detector know that the titles were
   already over?
3. The rules scored 97% on 53 series and 68% on the next 14. What does the second number tell you that the first cannot,
   and what may you no longer do with those 14?
4. The next episode is made ready two minutes before the credits, but on a stream only if all of this one is already
   here. What would go wrong without that second condition?
5. The first episode of a season never gets a Skip intro button. Why not, and what would you have to add for it to get
   one?
