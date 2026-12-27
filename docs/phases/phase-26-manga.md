# Phase 26 — Manga and Comics

**Status:** complete · **Depends on:** 3, 5, 17 · **Sessions:** 2–3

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

<!-- closed: written at phase end -->

---

## Outcome

**Complete.** Merged as `60f74bf`.

### Evidence per criterion

**E1** — All listed formats open correctly, including malformed archives, without crashing.

> cargo test -p sinephile-reading --test files (19 tests, 2026-12-27): a_comic_in_every_archive_has_its_pages_in_order (CBZ, CBR, CB7), a_folder_of_pictures_is_a_book, a_pdf_is_drawn_as_wide_as_it_is_shown, a_file_cut_short_shows_what_there_is, one_damaged_page_does_not_cost_the_others, a_bomb_is_not_unpacked, what_cannot_be_opened_says_why; and whatever_is_done_to_a_file_it_is_opened_or_refused, which damages a file of every kind at random and asks only that it is opened or refused, never a crash.

**E2** — Webtoon continuous scroll is smooth at 60 fps on Tier 0.

> docs/eval-results.md, 'A strip on the constrained test configuration' (2026-12-27, release build of c9018fb in its real window under python tools/tier0/launch.py: 4 GB, 2 CPUs, no hardware decode): 48 pictures of 800 by 2,400 scrolled at 3,000 and at 700 px a second for six seconds each: 0 of 2,819 frames over 16.7 ms, worst 14.8 ms, never a frame without the picture in the middle of the screen. node tools/uiaudit/controller.mjs --reading keeps watch: 0 of 359 frames over 25 ms on 19,000 px of sixty pages.

**E3** — No database migration was required — proving the Phase 3 design was right.

> git diff --stat phase-25..HEAD -- crates/persistence/migrations is empty (f164989, 2026-12-27): the last migration is still 0052_live, Phase 25's. A work is a media_items row of a kind migration 0001 allowed, a volume or chapter an episodes row, a page a playback_positions row, a finished part a watch_events row; crates/persistence/tests/repository_surface.rs runs every repository method for them on that schema.

**E4** — Cross-media recommendations work and are demonstrably sensible.

> cargo run --release -p eval -- reading (c1ca581, 2026-12-27): of 3,178 films and shows made from a work, that work is the first of 14,891 for 44.0% and in the first ten for 65.0% (MRR 0.515; 0.461 where the names differ); of 268 manga, their film or show is first for 48.5% (MRR 0.527). Judged by hand over 18 titles named beforehand: 77 of 90 sensible to read, 71 of 90 to watch from works, 54 of 90 to read from films. docs/eval-results.md, Phase 26.

**E5** — Reading progress syncs to AniList.

**Not met; carried to Phase 28.** Only a sign-in is missing, and it is the author's to make (an AniList app of their own and its token). The step is in docs/MANUAL_TESTS.md, Manga, comics and books.

> Built and tested, not yet done with a real account. cargo test -p sinephile-sync --test anilist (16 tests: the_first_sync_adds_both_ways_and_the_second_changes_nothing, the_furthest_place_wins_on_either_side_and_what_ends_is_finished and others) runs it whole against a stand-in; the real server takes every question it asks as well formed (2026-12-27, without a sign-in: the reads answered, the writes refused only with 'Unauthorized.', where a deliberately broken one gets 'Unknown argument').

**E6** — EPUB (fixed and reflowable), MOBI and AZW3 open correctly; a DRM-protected file is refused with a plain message, never decrypted.

> cargo test -p sinephile-reading --test files (f164989, 2026-12-27): a_book_of_words_in_every_kind (EPUB, MOBI 6, AZW3), a_kindle_book_is_the_same_however_it_is_packed (unpacked, PalmDOC, HUFF/CDIC), a_comic_bound_as_a_book_is_a_comic (fixed-layout EPUB), what_is_sold_with_drm_is_refused_and_named (Adobe, Readium, Apple and Kindle protection, before anything else is read; nothing in the crate decrypts). Twenty real files of five Project Gutenberg titles, each as EPUB 2, EPUB 3, AZW3 and MOBI 6, all open with the same chapters at the same places (docs/eval-results.md, Phase 26).

**E7** — Guided View steps through panels on a fixture set with its detection accuracy measured and recorded, and falls back to page view where unsure.

> docs/eval-results.md, Phase 26, Guided View: of 60 pages labelled by hand, the 29 held out from tuning are right on 26 (135 of 144 panels), all 60 on 52 with 1 shown whole; of 60 pages drawn by code, 52 right and 2 whole. cargo test -p sinephile-reading --test panels holds the numbers on fixtures/reading/panels, and a_page_with_no_panels_is_shown_whole the fallback.

**E8** — Every reading surface and mode is usable with an Xbox controller alone.

> node tools/uiaudit/controller.mjs (f164989, 2026-12-27): the whole flow works with only a pad, 51 checks of it in Reading: the shelves, the list of every work, a work's page, one page, two, Guided View, a strip, set words, the options, the contents, a chapter from an add-on. The same by a pad in the real window, in TV mode.

### Debt incurred

- **D109** KEEPING A WHOLE SERIES FROM AN ADD-ON IS NOT OFFERED (Phase 26, ADR-0068). A chapter is fetched to be read, into a cache of 4 GB (crates/downloads/src/chapters.rs), with the next one fetched while it is read; there is no tray of chapters to keep and no setting for the size. Films have both (Phase 24's season in one press). Wants: a keep button on a work's page that writes chapters into a folder of books, and the cache's size beside the streams' in Downloads, Settings.
- **D110** GUIDED VIEW'S KNOWN MISSES (Phase 26 E7, docs/eval-results.md): leaning gutters with a balloon or a screen of dots against them (6 of 60 drawn pages), and newspaper pages whose panels touch (1 of 5 of 1908's right). A small detection model would do better; the open ones were trained on scans whose licence is not known. Shown whole where unsure, so the cost is a wrong step now and then.
- **D111** READING, SMALL THINGS NOT BUILT (Phase 26): finding a word in an open book; opening a book by dropping its file on the window or from Explorer (video files have both); MyAnimeList's manga list can be read in and not written out (AniList takes the same file, and is kept in step); no Wikipedia article, no work, unless a file of it is here or it is on the person's AniList.
- **D112** THE INSTALLED SIZE HAS 2.9 MB LEFT (Phase 26, tools/bundle/check_size.py): 197.1 MB of the 200 MB of ADR-0062, 115.5 of them the player. The exe went from 70.6 MB (Phase 22) to 81.6: code, spread over every crate (cargo-bloat: std 7.0, tokio 5.7, the commands 4.3, tauri 3.3 MB; the readers of books about 1.5), not one thing to take out. The build refuses past 200. Before the release (Phase 27 or 28), in this order: opt-level 2 for what is not measured, or "s" for the shell; an mpv build without the encoders and filters the app never uses; the budget itself is the author's.

### Next phase starts by

Read the author's answers to the report after Phase 26 (SESSION_LOG.md's last entry lists what was asked) and act on them first. Then Phase 27, 27.0: write crates/cast with DLNA discovery (SSDP) and AVTransport control against a renderer made in its own tests; start by measuring what libmpv's FFmpeg can encode, since the installer has 2.9 MB of room (D112). Branch phase/27-connected-playback.
