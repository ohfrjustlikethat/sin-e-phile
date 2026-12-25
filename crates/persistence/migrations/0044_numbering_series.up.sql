-- Appendix F, I30 (D85): a numbering may name the series it numbers the episode under, when that is not the
-- episode's own: TMDB's Twin Peaks season 3 is IMDb's separate 2017 series. NULL is the episode's own series.
ALTER TABLE episode_numbering ADD COLUMN series_id INTEGER REFERENCES media_items(id) ON DELETE CASCADE;
