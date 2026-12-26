# Who is on screen (Phase 23, ADR-0064)

Pausing a film on Tier 2 names the actors in the frame, each with the part they play. Why these models, these sources
and these limits: ADR-0064. The numbers: docs/eval-results.md, Phase 23.

## 1. Before the pause (`gather.rs`, `gallery.rs`, `src-tauri/src/commands/faces.rs`)

When a film with a catalogue title starts and the models are here, its billed cast is looked up in the background: IMDb
id to Wikidata's item to its portrait on Commons, and TMDB's photos as well with the profile's key. Each photo becomes
128 numbers and is dropped. A photo with a second face half as large as the first is not used: whose it is, is unclear.
The numbers are kept per title (`data/cache/cast-faces/<id>.json`), at most 400 titles, looked up again after 60 days.

## 2. At the pause (`on_screen.rs`)

The still the pause screen already took, at most the eight largest faces, within 400 ms or not at all:

1. YuNet finds faces and five points on each (`detect.rs`).
2. Each is turned and scaled so the points sit where the recogniser expects them (`align.rs`).
3. SFace gives its 128 numbers (`Faces::embed`).
4. `matching::identify` says a name when the likeness to one of that person's photos is **at least 0.45**, is **0.05
   ahead** of every other cast member's, and the face is at least 28 pixels wide. A person is named once.

The answer is the person and the face cut from this frame, left to right. A late answer, after Resume, is dropped.

## 3. What is shown

"On screen" above the cast list, face, name, part; A or a click opens their films inside the pause screen. When nobody
is named there is no heading and no message: the cast list is the panel, as it is on every other tier. Settings,
Playback has the download and its removal, and says what is asked of whom; below Tier 2 there is neither the setting nor
a hint of it in Settings' search.

## 4. Known limits

About one captioned person in three is named: a portrait may not exist, or be from another decade. What would lift it
most is comparing with the film's own faces once a few are surely named; recorded in the known debt.
