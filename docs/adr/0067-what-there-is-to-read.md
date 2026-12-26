# 0067 — What there is to read is Wikidata's list, and a person's reading is one taste with their films

- **Status:** Accepted 2026-12-27 (ADR-0040: decided and recorded, not waited on).
- **Date:** 2026-12-27
- **Phase:** 26

## Context

Reading needs what films had from IMDb's files: a list of what exists that the app may hold on the PC, search by name and
by meaning, and recommend from. `SPEC.md` named "AniList and MangaDex-style schemas". Read before building:

- **AniList's terms** forbid gathering its data in bulk and using it as a catalogue. It answers 30 questions a minute.
- **MangaDex and its like** are where the chapters are. Listing from them would bring a content source in by the back door
  (§2.1).
- **Wikidata's facts are in the public domain**, may be asked for in bulk, and know which film was made from which book.
  **Wikipedia's** openings tell what most of the works are about, under a licence that asks for its name.

And §15 asks for one thing above the others: no migration, which would show that Phase 3's tables were right.

## Decision

1. **The catalogue of works is Wikidata's**: every manga, webtoon, light novel and comic with an English article, and
   every book a film or show was made from. 18,408 of them, listed in about 15 seconds, on each PC and never shipped.
   Relisted weekly; a quarter of those known is asked about again each time.
2. **What a work is about comes from Wikipedia**, named as it is for films, with the publishing history left out: embedded
   whole, every manga is near every other for having run in a magazine.
3. **No migration.** A work is a `media_items` row of a kind Phase 3 had already named, a volume or chapter is an `episodes`
   row, how far somebody read is a `playback_positions` row and a finished part a `watch_events` row. What kind of thing it is
   and whom it was written for are keywords. The films' vectors stay as they are; the works' are a file of their own.
4. **One space, one taste.** A work is embedded by the films' model, so the two are near in both directions. Two things
   push within that ranking and make no list of their own: that the screen made one from the other, and who loves both.
   Stars and finished parts count as a film's do.
5. **MyAnimeList's list comes in as its file** (`crates/imports/src/reading.rs`), read here as far as it was read there, by
   the same rules as AniList's (`crates/works/src/elsewhere.rs`). How far either says somebody is is kept as a number too:
   "to chapter 120" is true of the chapters an add-on offers, which are no parts of the work until one is opened.
6. **AniList is asked only for what somebody has in front of them**: their own list, when they sign in with access they
   made; and once a week, for a work they love or whose page is open, what its readers recommend.
7. **What is on the PC needs no catalogue.** A file nobody's list has is a work of its own, by its own names, and becomes
   one with the catalogue's when it is learnt of later. Nobody is asked about it.

## Options not taken

- **AniList's manga by year**, as Phase 4 did for anime: it would be larger and know more names. Its terms say no. The
  existing sweep of anime for episode numbers (ADR-0031) sits badly with the same terms and is on the author's list.
- **A table for what was made from what**: clearer, and a migration. It is a kept value of 14,507 pairs instead.
- **Covers from the catalogue**: none may be shown without a licence for each. A work's cover is the first page of the
  person's own file, or the typographic card (§9.4).

## Consequences

- A work with no English article is unknown until a file of it is on the PC or it is on the person's AniList.
- Romance, erotica and very recent series are thin: what an encyclopaedia writes about decides what is suggested.
- Titles about hatred are in the encyclopaedia too. They are never suggested, and are found by whoever looks for them.
- The first listing takes some 25 minutes in the background, most of it reading the articles and embedding them.
