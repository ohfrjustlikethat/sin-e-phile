-- 0040 — Two-way sync's own records (Phase 20, 20.4; docs/specs/sync.md, ADR-0059). For one service, Trakt, now;
-- `service` keeps room for another without a migration.

-- What has been synced, item by item, both ways: a watch (by when it started), a rating, a watchlist entry, a title in
-- the collection. A link is what lets a sync tell "removed here" (the link stays, the row has gone) from "never synced",
-- and what stops a write going twice (rules 2, 3 and 6). `remote_id` is the service's own id where it has one (a
-- history entry's); `remote_at` is the time the service gave it.
CREATE TABLE sync_links (
    profile_id    INTEGER NOT NULL REFERENCES profiles(id)    ON DELETE CASCADE,
    service       TEXT    NOT NULL,
    kind          TEXT    NOT NULL CHECK (kind IN ('watch', 'rating', 'watchlist', 'collection')),
    media_item_id INTEGER NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
    local_at      TEXT    NOT NULL DEFAULT '',
    remote_id     TEXT    NOT NULL DEFAULT '',
    remote_at     TEXT,
    synced_at     TEXT    NOT NULL,
    PRIMARY KEY (profile_id, service, kind, media_item_id, local_at)
);

-- Writes waiting for the service (rule 7): kept until it accepts them; `attempts` and `last_error` say why one waits.
CREATE TABLE sync_queue (
    id            INTEGER PRIMARY KEY,
    profile_id    INTEGER NOT NULL REFERENCES profiles(id)    ON DELETE CASCADE,
    service       TEXT    NOT NULL,
    op            TEXT    NOT NULL CHECK (op IN ('add_watch', 'remove_watch', 'rate', 'unrate', 'save', 'unsave',
                                                 'collect', 'uncollect')),
    media_item_id INTEGER NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
    at            TEXT    NOT NULL,
    value         INTEGER,
    remote_id     TEXT,
    attempts      INTEGER NOT NULL DEFAULT 0,
    last_error    TEXT,
    queued_at     TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    UNIQUE (profile_id, service, op, media_item_id, at)
);

-- A rating both sides changed since the last sync (rule 4): the newer was kept; the other is here, offered back.
CREATE TABLE sync_conflicts (
    id            INTEGER PRIMARY KEY,
    profile_id    INTEGER NOT NULL REFERENCES profiles(id)    ON DELETE CASCADE,
    service       TEXT    NOT NULL,
    kind          TEXT    NOT NULL,
    media_item_id INTEGER NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
    kept          TEXT    NOT NULL,
    other         TEXT    NOT NULL,
    other_at      TEXT    NOT NULL,
    other_side    TEXT    NOT NULL CHECK (other_side IN ('here', 'service')),
    found_at      TEXT    NOT NULL,
    resolved      INTEGER NOT NULL DEFAULT 0 CHECK (resolved IN (0, 1))
);

-- What the service had that the catalogue could not place (rule 5): kept, and tried again after a catalogue refresh.
CREATE TABLE sync_unmatched (
    profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    service    TEXT    NOT NULL,
    kind       TEXT    NOT NULL,
    remote_key TEXT    NOT NULL,
    title      TEXT    NOT NULL,
    year       INTEGER,
    payload    TEXT    NOT NULL,
    seen_at    TEXT    NOT NULL,
    PRIMARY KEY (profile_id, service, kind, remote_key)
);

-- Each profile's sync: the service's last activity times as last seen, when it last ran, what it moved, its error.
CREATE TABLE sync_state (
    profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    service    TEXT    NOT NULL,
    activities TEXT,
    synced_at  TEXT,
    moved      TEXT,
    last_error TEXT,
    PRIMARY KEY (profile_id, service)
);
