-- 0042 — When this app learnt of a rating (Phase 20). A rating imported or synced keeps the day it was given
-- (`rated_at`: a Letterboxd round trip and Trakt both need it) and records when it arrived here (`learnt_at`: the
-- import's or the sync's own clock). What the taste model, liked titles and the discovery engine read (`title_ratings`)
-- dates a rating by the later of the two, so an imported history starts fresh and fades from the import on, as it did
-- when the model's half-lives were tuned (Phase 15), rather than arriving years faded (`eval taste` 39.03% that way,
-- 40.71% this way; docs/eval-results.md).
ALTER TABLE ratings ADD COLUMN learnt_at TEXT;

DROP VIEW title_ratings;
CREATE VIEW title_ratings AS
    SELECT r.profile_id, r.media_item_id, CAST(r.halves AS REAL) AS halves,
           MAX(r.rated_at, COALESCE(r.learnt_at, r.rated_at)) AS rated_at
    FROM ratings r
    WHERE NOT EXISTS (SELECT 1 FROM season_ratings s
                      WHERE s.profile_id = r.profile_id AND s.series_id = r.media_item_id)
    UNION ALL
    SELECT profile_id, series_id, AVG(halves), MAX(rated_at)
    FROM season_ratings
    GROUP BY profile_id, series_id;
