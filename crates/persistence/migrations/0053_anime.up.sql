-- 0053: what is anime comes from Wikidata (ADR-0072).

-- The seasons of an anime as AniList lists them, each a title of its own there, where the catalogue has one show. The
-- show's own number (`external_ids`) is its first season's; which one is airing is asked of all of them. Wikidata joins
-- them, by number, and the whole list is replaced each time it is asked for.
CREATE TABLE anime_entries (
    anilist_id INTEGER PRIMARY KEY,
    series_id  INTEGER NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
    mal_id     INTEGER,
    -- Which season, where it says; two halves of one share a number.
    part       INTEGER
);
CREATE INDEX idx_anime_entries_series ON anime_entries (series_id);
