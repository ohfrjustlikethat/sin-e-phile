# Phase 19 mockups — two interpretations (19.2, ADR-0023)

Open **`index.html`** in a browser. Each interpretation has a bar at the top: the screen (Home, Films, Title page),
**With artwork**, and the three taste calls (I76 tinted cards, I77 true black, I78 hide Live). The state is in the
address, so a state can be linked.

| | Leads with | Films | Title page |
|---|---|---|---|
| **A · Marquee** | a full-width billboard that is the focused card; the masthead over it | rails by axis (genre, decade, country…), each with "See all" | full-bleed hero, facts beside the synopsis |
| **B · Index** | a feature band (type left, picture right); numbered sections with captions | one filterable, sortable, paged index with a letter strip | today's two columns, facts column always full |

**What is real**: catalogue facts read from the development catalogue (titles, years, runtimes, IMDb ratings,
credits, genres, Wikidata countries, synopses), `data.js`. **What is not**: a profile's state (what is half-watched,
the reasons a pick gives). **Artwork**: only the public-domain stills of `../assets` (Phase 2, Internet Archive), so
with artwork on, only public-domain films have pictures; the billboards focus one so the backdrop shown is its own.

Both keep what is already decided: tokens, faces, the focus ring (shown on one element per screen), the masthead with a
labelled Search button and Surprise me beside it, Downloads and Settings visible at 1024 × 640 (E5).

## Status

**Chosen 2026-12-24: B · Index, with I76 tinted cards** (I77 and I78 declined). ADR-0058.
