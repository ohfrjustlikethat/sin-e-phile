DROP INDEX IF EXISTS idx_people_name;
CREATE INDEX idx_people_name ON people (name);
