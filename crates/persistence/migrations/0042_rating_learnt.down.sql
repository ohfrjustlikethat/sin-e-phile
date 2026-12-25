DROP VIEW title_ratings;
CREATE VIEW title_ratings AS
    SELECT r.profile_id, r.media_item_id, CAST(r.halves AS REAL) AS halves, r.rated_at
    FROM ratings r
    WHERE NOT EXISTS (SELECT 1 FROM season_ratings s
                      WHERE s.profile_id = r.profile_id AND s.series_id = r.media_item_id)
    UNION ALL
    SELECT profile_id, series_id, AVG(halves), MAX(rated_at)
    FROM season_ratings
    GROUP BY profile_id, series_id;
ALTER TABLE ratings DROP COLUMN learnt_at;
