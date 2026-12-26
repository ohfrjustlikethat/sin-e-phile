# Subtitles made on this PC (Phase 23.4, D100; `SPEC.md` section 14, step 5)

When a film has no subtitles inside it, beside it or on OpenSubtitles, a Tier 2 PC can listen to it and write them.
Nothing leaves the PC. It runs only when asked, film by film.

## 1. The model

OpenAI's Whisper, **small, of many languages**, quantised (MIT), on ONNX Runtime: 251,590,062 bytes in four files pinned
by SHA-256 (`crates/whisper/src/film_model.rs`), fetched behind a button that says "252 MB" and kept in
`data/whisper-films/`. The voice key's model is another, smaller and English only (`data/whisper/`).

Chosen over the base size (English, 77 MB) and small in English alone by `eval film-speech` (docs/eval-results.md): small
finds 5 more words in 100 than base, and the many-language one matches the English one while adding fewer that nobody
said, and hears the rest of the world's films.

The decoder is the merged one, which is given back its own keys and values: each word costs one word's work, not the
whole line's again.

## 2. From sound to lines (`crates/whisper`)

1. FFmpeg writes the stream that is playing (`current-tracks/audio/ff-index`) as 16 kHz mono, from the viewer's position.
2. `film::listen` cuts it into windows of up to 30 s, at a silence (`voices::Syllables`, the aligner's own speech
   detector), and skips stretches with no speech in them.
3. `timed::Timed` hears a window and gives phrases with their start and end, by OpenAI's rules for timestamps: they come
   in pairs, never go back, and one is due when together they are likelier than any word.
4. Dropped: a phrase whose words were on average less likely than e^-1.0, and a line said three times running. Over music
   Whisper invents ("Thank you.", loops); these two rules took out the inventions and kept the speech. Silero's voice
   detector was tried first and missed speech after long music, so it is not used.
5. `cues::readable` makes lines of at most two rows of 42 characters, on screen at least a second.

**Language.** English is written as spoken; anything else is put into English, and the interface calls that "the gist, not
every word", because that is what it measures as. The file's language tag is believed when the model knows it. With
none (or `und`), `Timed::expect_any` asks the model over the first six windows of speech and goes with the likeliest so
far, so an opening song or a foreign prologue does not decide the film.

## 3. While it plays (`draft.rs`, `src-tauri/src/commands/made.rs`)

- From ten seconds before the viewer to the end, then the part before. The first lines are shown as soon as they exist,
  then the file is read again at doubling intervals, so a long film is not reloaded hundreds of times.
- The track is taken out and added again each time under the name "Made on this PC": mpv's `sub-reload` loses the title.
- A quarter of the PC's threads, at most six. One film at a time. It goes on when the player closes, and says how it ended.
- Stopped: the draft is deleted. Finished: kept at `data/cache/subtitles/made/<file hash>.en.srt`.

## 4. Afterwards (`crates/subtitles/src/plan.rs`)

Made subtitles are the last choice: used when nothing is found, when the provider fails, or when all there is is a track
for signs. They are not aligned: they were timed by this very sound.

## 5. In the interface

- Player, Subtitles panel: one row that is the button ("Make them on this PC", its size if the model is not here), the
  download's progress, and the film's ("Making subtitles 37%", Stop).
- Settings, Subtitles: fetch or remove the model.
- Below Tier 2 there is nothing, in either place or in Settings' search.
