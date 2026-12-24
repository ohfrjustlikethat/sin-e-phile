-- 0036 — Playable now (SPEC.md Appendix F, I41).
--
-- The catalogue's films that the built-in Internet Archive source serves whole, most watched there first: a rail on
-- Home, so a fresh install can play something at once, and the "can stream" mark on their tiles (I43). Refreshed
-- weekly from the Archive's own feature-film collection; every row carries the refresh it came from.
CREATE TABLE playable_now (
    media_item_id INTEGER PRIMARY KEY REFERENCES media_items(id) ON DELETE CASCADE,
    rank          INTEGER NOT NULL,
    fetched_at    TEXT    NOT NULL
);
CREATE INDEX playable_now_rank ON playable_now(rank);
