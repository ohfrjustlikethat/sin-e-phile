-- 0041 — Following a show (Phase 20, Appendix F, I47): said by the person, beside what the app already treats as
-- followed (a show on this PC, on the watchlist, or with an episode watched). A followed show's new episodes are
-- fetched with the catalogue's, its next airing is asked of AniList when it has an AniList id, and both show on the
-- Upcoming page.
CREATE TABLE followed_shows (
    profile_id  INTEGER NOT NULL REFERENCES profiles(id)    ON DELETE CASCADE,
    series_id   INTEGER NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
    followed_at TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    PRIMARY KEY (profile_id, series_id)
);
