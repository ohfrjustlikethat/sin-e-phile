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
| **Leaving soon** | *not offered*: "where determinable", and nothing here determines it. No source the app speaks (the files on this PC, the Internet Archive, Stremio add-ons, its own add-on protocol) says when a title leaves it, and none is guessed. The stream cache's next evictions could say it of a streamed title, which needs each stream mapped to its title: known debt D97 | | |
| **Matches your mood** | the person picks one of Phase 18's six moods; a title is in it when its meaning is as close to the mood's sentence as the nearest tenth of the meaning index, it is within the mood's length limit, and its IMDb genres pass the mood's gate (below) | closeness | "Close to Tense, under 100 minutes" |
| **Newly available** | became_available_at in the last 14 days | newest first | "Found on 23 December" |

**The moods' genre gates** (written 2026-12-25 after the first judgement, on the tuning list, failed three of six moods
by meaning alone: documents say what a film is about, rarely how it feels, as B19 found for search). A title passes when
it has at least one genre of the first set and none of the second:

| Mood | Any of | None of |
|---|---|---|
| Slow and beautiful | Drama, Romance, Documentary, Animation | Comedy, Action, Horror, Thriller |
| Tense, under 100 minutes | Thriller, Crime, Horror, Mystery, War | Comedy, Family, Animation |
| Funny and kind | Comedy, Family, Animation, Romance | Horror, Thriller, Crime, War |
| Strange and dreamlike | Fantasy, Mystery, Sci-Fi | Documentary, Comedy |
| Big and sweeping | Adventure, History, War, Western, Biography | Horror, Comedy |
| Quietly devastating | Drama | Comedy, Action, Fantasy, Animation, Family |

A view with nothing in it says why ("Nothing on this list fits before 23:30"), never a blank page. Titles with no
runtime are left out of Short enough for tonight and say so in a count ("3 without a runtime").

**Newly available is surfaced**: on Home, as a rail "Now available from your lists" when it has anything (first after
Continue watching), and on the Watchlist page as a count on its view.

## 3. E4: "sensible on a real watchlist", judged by these rules

`eval views [--ask] [--from N]` runs every view over a real watchlist on a copy of the data: 50 titles of `eval
import`'s Letterboxd export (MovieLens' most-rated films from rank N+1, every twelfth on the watchlist), imported into a
profile made for it. **The tuning list** is from rank 551 (`--from 550`), on which the moods' cut and gates were set;
**the judged list** is from rank 1151 (`--from 1150`), judged once with the gates as written above. With `--ask`, the default install's sources (the files on this PC and the Internet Archive) are
asked about each title first, as the daily check would. It prints each view with each title's line and the facts behind
it. A view is **sensible** when, for every title in it, its definition above holds by facts read straight from the
database (not through the views' own code; a title that fails it is a failure), **and** no title that meets the
definition is missing (the complement is checked too), **and** for Matches your mood, the first five for each of the six
moods are judged by hand against the mood's name and recorded in `docs/eval-results.md` with the judgement; at most one
in five may be off. The author's own Watchlist held 3 titles on 2026-12-25, too few to judge; the author looks at the
views on their own install in Phase 20's author batch and says whether they are sensible.
