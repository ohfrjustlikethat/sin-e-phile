-- Phase 22: the Films and TV index's read, from the browsable titles alone (238,421 of 3.3 million rows, episodes
-- included). Covering, so the titles' read never touches the table; partial, so it holds only what browse reads.
-- Its WHERE must match BrowseRepository's BROWSABLE exactly (the vote floor is BROWSE_VOTES), which reads with
-- INDEXED BY: a mismatch fails loudly rather than scanning. Measured: titles 1,822 to 241 ms, makers 2,814 to 1,056.
CREATE INDEX idx_media_items_browsable
    ON media_items (id, kind, release_year, rating_votes, rating, primary_title)
    WHERE kind IN ('film', 'anime_film', 'series', 'anime_series') AND is_adult = 0 AND rating_votes >= 100;
