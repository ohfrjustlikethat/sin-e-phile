-- 0039 — What this install's sources offered for a title, and when (Phase 20, 20.2; docs/specs/smart-views.md).
--
-- Written each time a title's page plans its streams (every source is asked then anyway), and by a daily check of
-- titles on any list. A title's, not a profile's: the sources are the install's. `became_available_at` is set when a
-- check finds streams after one that found none (or after none at all, for a listed title), and cleared when a check
-- finds none again: the lists' "Newly available".
CREATE TABLE title_availability (
    media_item_id       INTEGER PRIMARY KEY REFERENCES media_items(id) ON DELETE CASCADE,
    streams             INTEGER NOT NULL CHECK (streams >= 0),
    checked_at          TEXT    NOT NULL,
    became_available_at TEXT
);
CREATE INDEX idx_title_availability_checked ON title_availability (checked_at);
