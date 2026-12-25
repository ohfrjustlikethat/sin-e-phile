-- 0050 (Phase 22, 22.3): the people's name index compares as LIKE does, without case, so a director filter's prefix
-- lookup ("directed by Alfred Hitchcock", typed in any case) walks it: 115 ms scanning 2.7 million names, 0.1 ms now.
-- Only those lookups read people by name, so it replaces the case-sensitive index rather than sitting beside it.
DROP INDEX IF EXISTS idx_people_name;
CREATE INDEX idx_people_name ON people (name COLLATE NOCASE);
