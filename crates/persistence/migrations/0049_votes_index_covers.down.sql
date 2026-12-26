DROP INDEX IF EXISTS idx_media_items_votes;
CREATE INDEX idx_media_items_votes
    ON media_items (rating_votes DESC)
    WHERE rating_votes IS NOT NULL AND is_adult = 0;
