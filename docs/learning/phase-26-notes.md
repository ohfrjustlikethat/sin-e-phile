# Phase 26 — learning notes

## 1. What we built

- **An engine that opens books** (26.0, `crates/reading`): comic archives, folders of pictures, PDF, EPUB, MOBI and
  AZW3, each a stranger's file, told apart by what is in it and not by its name.
- **A catalogue of what there is to read** (26.1): 18,408 manga, webtoons, comics, light novels and books films were made
  from, from Wikidata and Wikipedia, on each PC.
- **The library** (26.2): files of books found, named and shelved as volumes and chapters of a work.
- **The reader** (26.3): one page, two, a strip, Guided View, set words; by mouse, keyboard and pad.
- **Reading everywhere else** (26.4): its own page, search, Home, a film's page, the stats, a profile's archive.
- **One taste** (26.5): what to read from what was watched, and the other way.
- **Lists elsewhere** (26.6): AniList in step both ways, MyAnimeList's file read in.
- **Chapters from the person's own add-ons** (26.7).

## 2. Why

- **Why a design from Phase 3 paid off.** Phase 3 kept a film, an episode and a manga chapter in one table with a `kind`,
  before there was any manga. So a volume is a row where an episode is one, how far somebody read is kept where how far they
  watched is, and the watchlist, stars, tags, history and archive all worked for books the day the first one was found.
  **No migration was written in the whole phase**, and that was the test of the design (E3).
- **Why the lists come from an encyclopaedia.** AniList's terms forbid using it as a catalogue, and a site with the chapters
  is a content source. Facts in Wikidata belong to nobody.
- **Archive formats.** A zip has a list of its files at the end, so one page can be read without the others. RAR and 7z may
  pack all files as one stream (*solid*), so page 40 needs pages 1 to 39 first: those are unpacked in order, in the
  background. A zip cut short has lost its list, and is read from the front as far as it goes.
- **Pictures and memory in a long scroll.** A page of 1,600 × 2,400 is 0.8 MB as a file and 15 MB as pixels. Sixty of them
  would be 900 MB, so only those near the screen are in the page, each at the size it is shown; the place of every other
  one is worked out from its size alone.
- **Recommending across kinds.** The films' model turns any text into a point; a manga's story and a film's are points in
  one space, so "near" means the same between them. What was in the way was not the model but the text: every manga's
  article says which magazine it ran in, and with that left in, all manga were near each other. Only the story is embedded.
- **Everything in a book is untrusted.** An EPUB is a small web site. Its words are written again from a short list of
  allowed elements, so there is nothing to forget to remove.

## 3. New concepts

- **Magic bytes: a file says what it is in its first few** — `crates/reading/src/archive.rs`, `book.rs`.
- **A decompression bomb, and reading with a limit (`Read::take`)** — `crates/reading/src/archive.rs:21`.
- **Solid archives, and a condition variable to wait for one file of one** — `crates/reading/src/archive.rs:238`.
- **An allowlist against a blocklist, for markup** — `crates/reading/src/clean.rs:242`.
- **A Palm database: records, headers and offsets by hand** — `crates/reading/src/mobi.rs:155`.
- **Calling Windows Runtime APIs (WinRT) from Rust, for PDF** — `crates/reading/src/pdf.rs:30`.
- **XY-cut: dividing a page along its empty lines, again and again** — `crates/reading/src/panels.rs:61`.
- **Natural order: page 10 after page 9** — `crates/reading/src/pages.rs:39`.
- **A URI scheme of the app's own, so that pictures skip the bridge** — `src-tauri/src/lib.rs:418`.
- **SPARQL, a query language for facts as triples** — `crates/metadata-api/src/works.rs`.
- **Brute-force nearest neighbours, and when that is enough (18,000 points, a few milliseconds)** — `crates/vector-index/src/flat.rs:153`.
- **MRR: one over the place of the right answer, averaged** — `tools/eval/src/reading.rs`.
- **Settling two lists: a pure function over three states (here, there, last time)** —
  `crates/sync/src/anilist/settle.rs:143`.
- **CSS columns as pages, and keeping a place as a number of characters** — `src/features/reading/reader/places.ts:15`.
- **`Range.getClientRects`: where a letter is on the screen** — `src/features/reading/reader/places.ts:115`.
- **`useImperativeHandle`: a parent telling a child to do something** — `src/features/reading/reader/Words.tsx`.

## 4. The five questions

1. How far somebody read a book is kept in a table called `playback_positions`. What do its two numbers mean for a comic,
   and for a novel? Why not a page number for the novel?
2. Two comics of the same size, one a CBZ and one a solid CBR. You open each at page 90. What is different, and what does
   the reader do so that you do not wait?
3. Name two things that would go wrong if the app passed an EPUB's own HTML to its window.
4. A manga and a film can be "near" each other. Near in what, and what did we have to leave out of the text first?
5. Your list on AniList says chapter 40, this PC says 25. What does each say after a sync, and what if you marked it
   unread here on purpose?
