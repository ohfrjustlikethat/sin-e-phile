-- 0049 (Phase 22, 22.3): the votes index carries each title's rating, kind and year, so the reads that walk it and
-- check those (the acclaimed films Home's discovery rails draw on, onboarding's decades, the launch warm-up) never read
-- the table. acclaimed() took 1.9 s of a cold launch's Home (2.2 s on the scratch copy), checking 50,000 rows' pages one
-- by one; through this index, 2.9 ms. Built in about a second on 3.3 million titles; the file did not grow.
DROP INDEX IF EXISTS idx_media_items_votes;
CREATE INDEX idx_media_items_votes
    ON media_items (rating_votes DESC, rating, kind, release_year)
    WHERE rating_votes IS NOT NULL AND is_adult = 0;
