# 0072 — What is anime comes from Wikidata, and AniList is asked about what is opened

- **Status:** Accepted 2026-12-27. The author was asked whether to go on copying AniList's list, and left it to this
  (*"your call on all of it"*, 2026-12-27).
- **Date:** 2026-12-27
- **Phase:** 27 (amends Phase 4's ingestion; ADR-0030 layer 2, ADR-0031)

## Context

Phase 4 read AniList's whole anime list, year by year, on every install, and matched it to IMDb's titles by name. Three
things were wrong with it:

- **AniList's terms** forbid collecting its data in bulk (ADR-0067 already refused to do it for manga).
- **Names are not numbers.** Matched by name, *Bohemian Rhapsody* (660,000 votes) was an anime series, for a drawn music
  video of that name; so was *La Strada*. *Hunter x Hunter* (2011) was not anime, being ambiguous. And a title took AniList's shape: 1,062
  films, 88 of them with 1,000 votes and more, were filed as series, *Angel's Egg* and *The Animatrix* among them.
- **It ran once.** An anime that came out after the first run was never one. And the show's number was its first season's,
  which had ended, so of 5,967 series one had a date for its next episode.

## Decision

1. **Wikidata says what is anime** (`crates/metadata-api/src/anime.rs`): everything with an IMDb id that is of a class of
   anime or has a number at AniList, with its numbers, its seasons' numbers, its language and its names. Its facts are in
   the public domain. Five questions, asked for once a week, in the background. A title is found by its IMDb id alone.
2. **A film or a series is what IMDb says it is.** The first list puts right what was filed otherwise, by reading IMDb's file
   again (`repair::anime_shapes`), forgets every number AniList's list gave, and that a title is anime when Wikidata has not
   got it and IMDb does not call it animation.
3. **AniList lists seasons apart, and all of a show's are kept** (`anime_entries`, migration 0053). The show's own number is
   its first season's.
4. **AniList is asked about what a person opened or follows, and nothing else**: when the next episode airs, over all of a
   show's seasons, fifty to a question; and, for a drawn title nothing is known of, whether it knows it, by name, when its
   page is opened. It is believed only when the name and the year are the same and both are a series or both a film.

## Options not taken

- **Asking AniList's permission** for the sweep: it is what the terms suggest, but it would tie every install to an
  arrangement of the author's, and the names would still match wrongly.
- **An openly licensed table of anime numbers** made by others: more complete for new shows, but a file on somebody's
  repository, made partly from the same sites.
- **Only what is opened, with no list**: search, the shelves and the recommendations need to know what is anime before
  anybody opens it.

## Measured (2026-12-27, a copy of the author's catalogue)

| | AniList's list, by name | Wikidata's, by number |
|---|---|---|
| Time | 785 s | 23 s the first time, 13 s after |
| Anime in the catalogue | 7,445 | 8,167 (6,245 of the list, 1,922 kept as drawn) |
| Hand-checked mappings (E5) | 64 of 67 | 67 of 67, after three rows were judged again and three added (below) |
| Films filed as series | 1,062 | 0 |

Three rows of `fixtures/anime/e5-hand-checked.tsv` changed, each because the question did. *Tokyo Ghoul* and *Initial D* were
to be refused, since two titles had the name: by number there is nothing to refuse, and each is mapped, rightly. *Attack on
Titan Season 2* was to be IMDb's nearly empty record of that name; it is the second season of the show, which holds it now.
Three were added, of what names had matched wrongly: *Bohemian Rhapsody*, *La Strada* and *Overlord*.

## Consequences

- An anime Wikidata has no number for (119 of those with 1,000 votes) has no dates or recommendations from AniList until
  its page is opened. A few new shows are on AniList weeks before Wikidata has them.
- The next episode's date is known for every show somebody opens or follows, in whichever season it is.
- An installed copy puts itself right at its first check after the update, once, in about half a minute.
