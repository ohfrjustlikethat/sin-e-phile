-- 0038 — The watchlist as a tool (SPEC.md Phase 20, 20.1): named lists, an order, priority, notes and tags.
--
-- The Watchlist keeps its table, so every reader of it (Home's rails, discovery, the airing schedule, the archive)
-- keeps working; it gains an order a person can change, a priority (0 none to 3 most) and a note. Named lists are the
-- collections 0004 made for a person's own lists and nothing had used: position and note were already there.
-- Tags belong to a title for a profile, not to one list, so a tag means the same wherever the title appears.

ALTER TABLE watchlist_items ADD COLUMN position INTEGER;
ALTER TABLE watchlist_items ADD COLUMN priority INTEGER NOT NULL DEFAULT 0 CHECK (priority BETWEEN 0 AND 3);
ALTER TABLE watchlist_items ADD COLUMN note TEXT;

-- What was saved before keeps the order it was shown in: newest first.
UPDATE watchlist_items SET position = (
    SELECT COUNT(*) FROM watchlist_items w
    WHERE w.profile_id = watchlist_items.profile_id
      AND (w.added_at > watchlist_items.added_at
           OR (w.added_at = watchlist_items.added_at AND w.media_item_id > watchlist_items.media_item_id))
);

-- Whatever path saves a title (the title page, an import, an archive), it goes to the top, as the newest always has.
-- A trigger, so no writer can forget it and leave a title without a place.
CREATE TRIGGER watchlist_items_placed AFTER INSERT ON watchlist_items
WHEN NEW.position IS NULL
BEGIN
    UPDATE watchlist_items
       SET position = (SELECT COALESCE(MIN(position), 0) - 1 FROM watchlist_items
                        WHERE profile_id = NEW.profile_id AND media_item_id <> NEW.media_item_id)
     WHERE profile_id = NEW.profile_id AND media_item_id = NEW.media_item_id;
END;

CREATE INDEX idx_watchlist_order ON watchlist_items (profile_id, position);

-- A named list is a person's, in the order they make it: a title added goes to the end.
ALTER TABLE collection_items ADD COLUMN priority INTEGER NOT NULL DEFAULT 0 CHECK (priority BETWEEN 0 AND 3);
ALTER TABLE collection_items ADD COLUMN added_at TEXT;

CREATE TRIGGER collection_items_placed AFTER INSERT ON collection_items
WHEN NEW.position IS NULL OR NEW.added_at IS NULL
BEGIN
    UPDATE collection_items
       SET position = COALESCE(NEW.position,
                               (SELECT COALESCE(MAX(position), -1) + 1 FROM collection_items
                                 WHERE collection_id = NEW.collection_id AND media_item_id <> NEW.media_item_id)),
           added_at = COALESCE(NEW.added_at, datetime('now'))
     WHERE collection_id = NEW.collection_id AND media_item_id = NEW.media_item_id;
END;

CREATE INDEX idx_collection_items_order ON collection_items (collection_id, position);

CREATE TABLE title_tags (
    profile_id    INTEGER NOT NULL REFERENCES profiles(id)    ON DELETE CASCADE,
    media_item_id INTEGER NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
    tag           TEXT    NOT NULL COLLATE NOCASE CHECK (length(trim(tag)) BETWEEN 1 AND 40),
    PRIMARY KEY (profile_id, media_item_id, tag)
);
CREATE INDEX idx_title_tags_tag ON title_tags (profile_id, tag);
