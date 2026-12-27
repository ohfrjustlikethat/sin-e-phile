# Phase 26 — Manga and Comics

**Status:** in_progress · **Depends on:** 3, 5, 17 · **Sessions:** 2–3

> The single file a session reads to know what it is doing. Generated from
> `SPEC.md` §15 by `tools/phasedoc/generate.py`. Working file, not a document.

## Goal

The unified taste model extends to reading, using the generic data model built in Phase 3 — with no schema migration.

## Deliverables

A sixth navigation destination, **Reading**. Format support: CBZ, CBR, CB7, PDF, folders of images, **EPUB** (fixed-layout comics in the comic reader; reflowable books and light novels in a typographic reader with font, size, margins, line height, night and sepia themes, and chapter navigation), and **MOBI and AZW3**, DRM-free only — DRM is never removed or circumvented (ADR-0044). A reader UI with single page, double page, and webtoon continuous-scroll modes; **Guided View**, panel by panel with a smooth zoom to each, panels detected automatically and falling back to page view where detection is unsure; right-to-left support for manga; zoom and pan; page-fit modes; and a genuinely good keyboard and mouse experience. **The controller reads as well as it browses** (ADR-0044): A turns or steps, LB/RB move by page, the triggers by chapter, the right stick zooms and pans, the left stick scrolls a webtoon, B returns to the shelf, Menu opens the reader's options; the bar is Webtoon, Marvel Unlimited and ComiXology. Progress tracking per chapter and per volume. Local library scanning and matching for comics and manga files, reusing the Phase 12 machinery with a reading-specific parser. Metadata from Wikidata and Wikipedia (ADR-0067: AniList's terms forbid holding its catalogue, and a chapter site's is a source by the back door); AniList reading-list sync with the person's own access, and MyAnimeList's reading list from its exported file. Online sources via the same `SourceBackend` protocol, which gains a `chapter` kind: a source says once which parts of a work it has, and answers for one with its pages or a file (ADR-0068). None is shipped, named or suggested. The reader is just another consumer of the resolver. The taste model, recommender, and semantic search extended to reading with no architectural change, delivering genuine cross-media recommendations ("you loved this manga; here's the anime, and here's a live-action film with the same preoccupations").

## Exit criteria

- [x] **E1** All listed formats open correctly, including malformed archives, without crashing.
- [x] **E2** Webtoon continuous scroll is smooth at 60 fps on Tier 0.
- [x] **E3** No database migration was required — proving the Phase 3 design was right.
- [x] **E4** Cross-media recommendations work and are demonstrably sensible.
- [ ] **E5** Reading progress syncs to AniList. — *carried to Phase 28*
- [x] **E6** EPUB (fixed and reflowable), MOBI and AZW3 open correctly; a DRM-protected file is refused with a plain message, never decrypted.
- [x] **E7** Guided View steps through panels on a fixture set with its detection accuracy measured and recorded, and falls back to page view where unsure.
- [x] **E8** Every reading surface and mode is usable with an Xbox controller alone.

## Subtasks

- [x] **26.0** crates/reading: the book engine. CBZ, CBR, CB7, folders, PDF, EPUB, MOBI and AZW3, each opened, listed, drawn at a size and said why when it cannot be; a page's panels found.
- [x] **26.1** The catalogue of works: manga, webtoons, comics, light novels and the books the screen was made from, from Wikidata and Wikipedia, kept current; their meaning.
- [x] **26.2** The library: files of books found, named and shelved by work and part; covers from the files themselves.
- [x] **26.3** The reader: one page, two, a strip, Guided View and set words; by mouse, keyboard and pad.
- [x] **26.4** The Reading screen, a work's page, and reading in search, on Home, on a film's page, in the stats and in a profile's archive.
- [x] **26.5** What to read from what was watched, and what to watch from what was read, measured on what was really made of what.
- [x] **26.6** Reading progress to AniList and back, through the person's own access.
- [x] **26.7** Works from the person's own add-ons: a chapter asked for as an episode is.
- [x] **26.8** The audits: every format malformed on purpose, a strip at 60 frames, every screen by pad alone, every rule seen to fail; judged in the real window.
- [x] **26.9** docs/specs/reading.md, the learning note, SETUP and the documents, regression check, close.

## Learning note

Why the generic data model in Phase 3 paid off here; archive formats; image decoding and memory in a long scroll; cross-domain recommendation.

---

<!-- subtask log: appended during the phase -->

## Work log
- **26.0** crates/reading: the book engine. CBZ, CBR, CB7, folders, PDF, EPUB, MOBI and AZW3, each opened,  · `ba04595`
- **26.1** The catalogue of works: manga, webtoons, comics, light novels and the books the screen was made  · `362842c`
- **26.2** The library: files of books found, named and shelved by work and part; covers from the files the · `87d4cd4`
- **26.3** The reader: one page, two, a strip, Guided View and set words; by mouse, keyboard and pad. · `bf12b41`
- **26.4** The Reading screen, a work's page, and reading in search, on Home, on a film's page, in the stat · `c39fee7`
- **26.5** What to read from what was watched, and what to watch from what was read, measured on what was r · `c1ca581`
- **26.6** Reading progress to AniList and back, through the person's own access. · `4337d1f`
- **26.7** Works from the person's own add-ons: a chapter asked for as an episode is. · `9030f7b`
- **26.8** The audits: every format malformed on purpose, a strip at 60 frames, every screen by pad alone,  · `12d82a6`
- **26.9** docs/specs/reading.md, the learning note, SETUP and the documents, regression check, close. · `12d82a6`
