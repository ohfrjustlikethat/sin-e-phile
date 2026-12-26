-- Appendix F, I36: typo tolerance by spelling correction. The search index's own words, each with how many titles
-- (or other names, or people) use it, read through FTS5's vocabulary table: nothing is stored twice. A word nobody
-- uses, or one far rarer than a word an edit away, is corrected to it (`sinephile_search_engine::spell`).
CREATE VIRTUAL TABLE search_vocab USING fts5vocab(search_index, row);
