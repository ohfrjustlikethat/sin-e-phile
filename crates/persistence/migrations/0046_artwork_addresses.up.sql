-- Appendix F, I82: where TMDB keeps a title's poster or backdrop, learnt once and kept, so a profile with its own key
-- does not ask TMDB's find again for every title in every session. url NULL: TMDB has none (asked again in a week).
CREATE TABLE artwork_addresses (
    media_item_id INTEGER NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
    art           TEXT    NOT NULL CHECK (art IN ('poster', 'backdrop')),
    url           TEXT,
    fetched_at    TEXT    NOT NULL,
    PRIMARY KEY (media_item_id, art)
) WITHOUT ROWID;
