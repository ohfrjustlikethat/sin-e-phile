# Smart views and availability (Phase 20, 20.2)

Written before the code. A smart view is a filter and an order over one list (the Watchlist or a named list), never a
copy: it changes nothing on the list. Each view says in a line why each title is in it.

## 1. What the app knows about availability

`title_availability` (one row a title, for this install's sources, not per profile):

- **streams**: how many copies the sources offered the last time they were asked, and **checked_at**.
- **became_available_at**: set when a check finds streams for a title whose previous check found none; cleared when a
  check finds none again. A title's first answer never sets it: nothing says it was missing before, and the first daily
  check would otherwise call a whole watchlist "new".

It is written in two places: every time a title's page plans its streams (`sinephile_playback::plan_as`, which
already asks every source), and by a **daily check of listed titles**: at launch, in the background, at most 12
titles that are on any profile's lists and were not asked in 7 days, oldest first, one at a time with a second between
(the sources' own limits hold). The check asks the same sources a title's page asks, and only them; it can be turned
off in Settings, Sources ("Check my lists for new sources daily"), and says when it last ran.

## 2. The views

| View | A title is in it when | Order | Its line |
|---|---|---|---|
| **Available now** | it plays without a search: a file on this PC, a finished download, Playable now, or the sources offered streams in the last 7 days | on this PC first, then priority, then the list's order | "On this PC" / "Downloaded" / "Free to stream" / "3 sources, checked Tuesday" |
| **Hard to find** | the sources were asked (within 30 days) and offered nothing, and it is not on this PC | priority, then the oldest check first | "No source had it on 12 December" |
| **Short enough for tonight** | a film whose runtime fits before tonight ends (a setting, 23:30 by default): runtime ≤ minutes left; after that hour, or with under an hour left, 100 minutes or less. Shows by an episode's runtime | priority, then the longest that fits | "94 min · done by 22:40" |
| **Leaving soon** | where determinable: a title whose streamed copy is next out of the stream cache (ADR-0057's 20 GB, least recently watched first). No source says a title is leaving it; none is guessed at | the next to go first | "First out of the stream cache" |
| **Matches your mood** | the person picks one of Phase 18's six moods; a title is in it when its meaning is close to the mood's sentence (cosine at least the mood shelf's own pool cut, measured), and within the mood's length limit | closeness | "Close to Tense, under 100 minutes" |
| **Newly available** | became_available_at in the last 14 days | newest first | "Found on 23 December" |

A view with nothing in it says why ("Nothing on this list fits before 23:30"), never a blank page. Titles with no
runtime are left out of Short enough for tonight and say so in a count ("3 without a runtime").

**Newly available is surfaced**: on Home, as a rail "Now available from your lists" when it has anything (first after
Continue watching), and on the Watchlist page as a count on its view.

## 3. E4: "sensible on a real watchlist", judged by these rules

`eval views` runs every view over two real watchlists, on a copy of the data: the 50 titles of `eval import`'s
Letterboxd export (real MovieLens ratings, the watchlist half), and the author's own Watchlist read from a copy of their
database (never the original). It prints each view with each title's line and the facts behind it. A view is
**sensible** when, for every title in it, its definition above holds by those facts (checked by the harness, a
title that fails it is a failure), **and** no title that meets the definition is missing (the harness checks the
complement too), **and** for Matches your mood, the first five for each of the six moods are judged by hand against
the mood's name and recorded in `docs/eval-results.md` with the judgement; at most one in five may be off.
