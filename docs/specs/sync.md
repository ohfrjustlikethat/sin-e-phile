# Sync — the rules two-way sync obeys (Phase 20)

Written before the code (ADR-0059). Each rule has a test named beside it; a rule without one is not built.
Applies to Trakt (two-way) and to every file import (one-way in, through the same merge).

## 1. What syncs

| Thing | Here | Trakt | Direction |
|---|---|---|---|
| Watches | `watch_events` (one row a watch, dated) | history (one item a watch, `watched_at`, an id) | both |
| Ratings | half stars, 1–10 halves; shows by season (ADR-0056) | 1–10; movies, shows, seasons, episodes | both, 1:1 (10 halves = 10) |
| Watchlist | the profile's Watchlist list | watchlist | both |
| Collection | files in the library | collection | out only: what is on this PC is this PC's to say |
| Playback place | positions | playback progress (from scrobble pauses) | in only, never over a newer local place |

Other lists, notes, tags and priorities stay here: Trakt's lists are limited by account (420) and carry none of them.

## 2. The rules

1. **The first sync is a union.** Nothing is removed on either side; everything one side has that the other lacks is
   added to it. *(test: `the_first_sync_adds_both_ways_and_removes_nothing`)*
2. **Watches are never merged away.** Two watches are the same watch when they are of the same title and within 10
   minutes of each other (Trakt rounds; a scrobble and a manual mark of one sitting); otherwise both are kept. A watch
   pulled from Trakt keeps Trakt's history id, so it is never pushed back. *(test: `a_watch_seen_twice_is_one_watch_and_two_sittings_are_two`)*
3. **A removal travels only if it is newer than everything the other side did to that item.** Removing a watch, a
   rating or a watchlist entry here writes a tombstone (what, when); at the next sync it is sent if Trakt's item is
   older than the tombstone, and dropped (with a line in the log) if Trakt changed it since. The same holds for
   removals found on Trakt, by its last-activity times. *(test: `a_removal_loses_to_a_newer_change_on_the_other_side`)*
4. **Ratings: the newer wins, and the loser is kept.** When both sides changed a rating since the last sync, the one
   rated later wins; a tie goes to this PC. The losing value is written to the sync log as a conflict, with "use this
   instead", so nothing is lost silently. *(test: `both_sides_rated_the_newer_wins_and_the_older_is_offered`)*
5. **What cannot be matched is kept, not dropped.** A Trakt item with no IMDb id, or one not in the catalogue, goes to
   "not matched yet" with its title and year, and is tried again after each catalogue refresh. *(test: `an_unmatched_item_waits_and_is_matched_after_a_refresh`)*
6. **Every write is idempotent.** A push carries the item's ids and its time; a write that succeeded is marked with
   what Trakt returned before the next one is sent, so a crash or a retry never sends it twice. Sending the same sync
   twice changes nothing. *(test: `a_sync_run_twice_changes_nothing`)*
7. **A failure never loses a change.** Writes wait in a queue in the database until Trakt accepts them; a 429 waits
   `Retry-After`, a 5xx waits and backs off, a 420 stops that kind of write and says why, a refused token signs the
   profile out and keeps the queue. *(test: `a_failed_push_stays_queued_and_goes_later`)*
8. **Sync never blocks the app.** It runs in the background with a time limit on every request; the app opens, plays
   and rates with Trakt unreachable. *(test: `the_app_answers_while_trakt_hangs`)*
9. **Scrobbling reports, Trakt decides.** Start, pause and stop are sent with the exact progress; what Trakt answers
   (`scrobble`: counted as watched; `pause`: kept the place) is recorded. A stop that Trakt counted becomes a watch
   here only if the app's own rule also counts it (the credits, or 90%), so the two can never disagree silently: a
   disagreement is logged. *(test: `a_stop_past_the_threshold_is_a_watch_and_one_before_it_is_a_place`)*

## 3. Incremental sync

`GET /sync/last_activities` gives the time each kind last changed on Trakt. A kind is pulled only when its time moved
since the last sync (stored per profile); then pushes go from the queue. Paging follows Trakt's headers; GETs stay
under 500 per 5 minutes and writes at one a second.

## 4. What the person sees

Settings, Sync: signed in as whom, the last sync and what it moved (watches, ratings, watchlist, each in and out), the
queue's length, conflicts with their choice, the not-matched list, and the last error in words. A sync never shows a
dialog on its own.

## 5. Files out and back (Phase 20, 20.3; E2)

Written before the code. **E2: a Letterboxd export, imported into a fresh profile and exported again, gives the same
files.** "All data" is everything Letterboxd's format can hold of what the app keeps; what it cannot hold is listed, and
the export's summary says so in words, never silently.

| File | Rows | Kept |
|---|---|---|
| `watched.csv` | one per watched title | Date: the first watch's day; Name; Year |
| `diary.csv` | one per watch | Date and Watched Date: its day; Rewatch: `Yes` from the second; Tags: the title's tags, comma-parted (Letterboxd keeps tags on diary entries) |
| `ratings.csv` | one per rated title | Date: when rated; Rating: 0.5 to 5 (half stars, one to one) |
| `watchlist.csv` | one per title on the Watchlist | Date: when it was saved |
| `lists/<name>.csv` | one per named list, Letterboxd's list format | the list's name and description; each title's Position and its note as Description |

Rows sort by date, then name, then year, so two exports of the same history are the same bytes. The Letterboxd URI is
left empty (the app has none to give, and the reader matches by name and year).

**What Letterboxd's format cannot hold**, and so does not travel: the Watchlist's own order, priority and notes; a
named list entry's priority; tags on a title never watched; a show's season ratings (Letterboxd rates films); the time
of day of a watch or rating (Letterboxd keeps the day). Importing reads back everything in the table above: the dated
watches, ratings with their day, the Watchlist with its day, tags, and named lists in their order with their notes.

**MyAnimeList's XML** goes out the same way for anime, with each status mapped: watched to *Completed*, on the
Watchlist to *Plan to Watch*, part watched to *Watching*; the score is the rating in half stars, which is already out of ten, and
AniList imports the same file.

**Its manga come in** (Phase 26, `crates/imports/src/reading.rs`), from the `.xml.gz` MyAnimeList hands out or the XML in
it. Each is found by its names among the works there are to read; where a manga and a light novel share one, by its number
of volumes, or it is listed as not placed. It is read here as far as it was there, on the day it was finished where the
list gives one, by the rules of section 6. *(test: `a_reading_list_is_read_here_as_far_and_twice_adds_nothing`)*

## 6. What is read, with AniList (Phase 26, E5)

`crates/sync/src/anilist/`. What to do about one work is a pure function, `settle::settle`, over a table of cases;
`run::sync` asks, places and tells; `api::Client` is the only thing that speaks to AniList.

**Signing in.** With the person's own AniList app, made under Settings, Developer there (its redirect address must be
`https://anilist.co/api/v2/oauth/pin`). The app opens the page, AniList shows a token, and it is pasted. AniList is
asked whose it is before it is kept, wrapped for this Windows account as every sign-in is. It lasts a year.
*(test: `a_token_is_found_in_what_was_pasted`)*

**When.** On opening, every hour, twenty seconds after something is read, and by the button.

**How.** The person's whole list is one question (500 to a page), so there is no queue: what did not reach AniList is
still different the next time, and goes then. *(test: `a_write_that_did_not_go_goes_the_next_time`)* One call every
2.2 seconds, under its limit of 30 a minute; a pause it asks for of up to a minute is kept, a longer one ends the sync.

| Rule | |
|---|---|
| Place | The furthest wins, in chapters and in volumes, each by itself. Nothing is ever lowered on AniList from here, nor here from there. |
| The end | A work is finished here when as many chapters or volumes are read as there are. What AniList calls finished, or being reread, is never told otherwise. |
| Chapters an add-on offers | They are no parts of the work until one is opened, so how far the list says is kept as a number and is true of them too. Marking the work unread puts it away until the list says more. |
| Ratings | One to one: half stars are AniList's hundred in twenties. The newer stands; two that both changed since the last sync are settled the same way and the other is offered in Settings. |
| Waiting to be read | The Watchlist here is Planning there. Taken off one, it leaves the other. |
| Taken off there | It stays off until more of it is read here. |
| Reading done privately | Is not kept here, so it cannot go. |

*(tests: `the_furthest_place_wins_on_either_side_and_what_ends_is_finished`,
`what_a_list_says_was_read_is_read_of_what_is_offered`,
`both_rated_it_the_newer_stands_and_the_other_is_offered`, `what_is_taken_off_one_list_leaves_the_other`,
`volumes_that_each_begin_again_at_one_are_counted_by_volume`,
`the_first_sync_adds_both_ways_and_the_second_changes_nothing`)*

**Which work a line is.** By AniList's number, which Wikidata gives for most manga and light novels; else by its names,
where one work alone fits and nothing of its maker disagrees; else it is made here from AniList's own words for it,
because it is on this person's list. Adult works stay on the list there and are not brought here.
*(tests: `a_line_finds_the_work_the_catalogue_has_by_its_name`, `pornography_stays_on_the_list_there`)*
A work here that AniList cannot be matched to is looked for by name, at most twenty to a sync, and again after thirty
days; until then Settings lists it. *(test: `one_without_a_number_is_looked_for_once_by_its_name`)*

**Somebody at chapter 162 with no file of it.** One part is made for where they are, so that the work's page, the
taste model and Watch stats know; it says "You have read to chapter 162", and does not call the work read.
*(tests: `somebody_far_into_a_thing_they_do_not_have_here_is_known_to_be_there`, `WorkScreen.test.tsx`)*

**What AniList allows.** Its terms forbid collecting its catalogue. Only the person's own list is asked for, and works
they have here.
