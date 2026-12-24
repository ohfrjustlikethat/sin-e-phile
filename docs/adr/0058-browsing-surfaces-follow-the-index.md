# 0058 — The browsing surfaces follow the Index interpretation

- **Status:** Accepted 2026-12-24. Decided by the author, choosing between the two interpretations of Phase 19's
  mockups (19.2, ADR-0023: mockups before code).
- **Date:** 2026-12-24
- **Phase:** 19
- **Amends:** nothing in `SPEC.md`; settles Appendix F's taste calls I76, I77 and I78 (⚑) as the appendix asks.

## Context

19.2 drew Home, Films and a title page twice, with real catalogue data, each without artwork first
(`docs/design/mockups/phase-19/`): **A · Marquee** (a full-width billboard that is the focused card, the masthead over
it, landscape stills, Films browsed as rails by axis, a full-bleed title page) and **B · Index** (a solid masthead, a
feature band with the type on the left and the picture on the right, numbered sections of captioned posters, Films as
one filterable index, today's two-column title page with a facts column). Recommended: B, because most installs have no
artwork and B reads fully without it.

## Decision

- **B · Index** for Home, Films, TV Shows and the title page.
  - Home: Continue watching first, then the discovery engine's rails, as **numbered sections** whose posters carry
    their title and year printed underneath; the **feature band** at the top is ADR-0042's billboard: type on the left
    (title in the display face, director and year, one line of why, Play and More), and on the right the focused film's
    picture with artwork, the designed plate without it; it follows focus.
  - Films and TV Shows: one **index** per kind: filters (genre, decade, country, language, director, movement,
    collections, awards, lists), sorting, a letter strip and pages; every rail's "See all" opens it with its filter set.
  - The title page: two columns, the poster (or its card) heading a facts column that is always there (I73).
- **I76 tinted cards: yes.** A typographic card takes a flat tone by kind (film, series, anime).
- **I77 true black: no.** **I78 hide Live: no**: Live stays, with a designed empty page until Phase 25.

## Consequences

- The masthead stays solid and does not lie over content; the billboard's cross-fade (E9) happens inside the band's
  plate, not across the page.
- Captions under posters cost height per rail; Home shows fewer rails above the fold than A would, which E1's 20 rails
  and the virtualised list absorb.
- I77 and I78 are closed as declined by the author, not carried.
