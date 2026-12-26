-- 0052: Phase 25, Live Channels (ADR-0065, ADR-0066). Every row here came from a playlist a person supplied: none ships.

-- A playlist (by address or as a file) or a service signed in to, shared by the profiles of this PC as the library is.
-- `address` is the playlist's address, the file's path or the service's server, when it gives nothing away. One with a
-- name and a password in it is `secret` instead, wrapped for this Windows account (`secrets.rs`), with the sign-in.
CREATE TABLE live_sources (
    id            INTEGER PRIMARY KEY,
    kind          TEXT    NOT NULL CHECK (kind IN ('address', 'file', 'account')),
    name          TEXT    NOT NULL,
    address       TEXT,
    secret        BLOB,
    -- The guide's own address when the person gave one, or that wrapped when it has a sign-in in it; the ones a list
    -- names for itself are kept with `plays`.
    guide         TEXT,
    guide_secret  BLOB,
    -- Where every channel plays from, wrapped as one: a service puts the sign-in in each address.
    plays         BLOB,
    -- How many streams the service lets one account have at once, and when the subscription ends (seconds since 1970).
    at_once       INTEGER,
    ends          INTEGER,
    -- When the list and the guide were last read, and what went wrong if the last try failed.
    read_at       INTEGER,
    guide_read_at INTEGER,
    -- When the last programme of its guide ends.
    guide_until   INTEGER,
    trouble       TEXT,
    guide_trouble TEXT,
    added_at      TEXT    NOT NULL DEFAULT (datetime('now'))
);

-- A channel. `known_by` is its name as the list writes it, with its guide id: what it is recognised by at the next
-- reading, so a favourite stays a favourite when the service moves it. `gone` is one the list no longer has, kept only
-- because somebody chose it.
CREATE TABLE live_channels (
    id        INTEGER PRIMARY KEY,
    source_id INTEGER NOT NULL REFERENCES live_sources(id) ON DELETE CASCADE,
    known_by  TEXT    NOT NULL,
    place     INTEGER NOT NULL,
    number    INTEGER,
    name      TEXT    NOT NULL,
    -- 4K, FHD, HD or SD, when its name says.
    picture   TEXT,
    category  TEXT,
    country   TEXT,
    language  TEXT,
    logo      TEXT,
    -- The id the list gives it in a guide, and the one it was found under.
    given_id  TEXT,
    guide_id  TEXT,
    -- How many days of what it showed can still be asked for.
    kept_days INTEGER NOT NULL DEFAULT 0,
    gone      INTEGER NOT NULL DEFAULT 0,
    -- When it last failed to answer (seconds since 1970), and what it said.
    dead_at   INTEGER,
    dead_why  TEXT,
    UNIQUE (source_id, known_by)
);
CREATE INDEX idx_live_channels_place ON live_channels (source_id, place);
CREATE INDEX idx_live_channels_guide ON live_channels (source_id, guide_id);

-- What the guide says is on, for channels somebody here has, for the days around now. Seconds since 1970.
CREATE TABLE live_programmes (
    source_id     INTEGER NOT NULL REFERENCES live_sources(id) ON DELETE CASCADE,
    guide_id      TEXT    NOT NULL,
    start         INTEGER NOT NULL,
    stop          INTEGER NOT NULL,
    title         TEXT    NOT NULL,
    subtitle      TEXT,
    about         TEXT,
    category      TEXT,
    year          INTEGER,
    season        INTEGER,
    episode       INTEGER,
    new           INTEGER NOT NULL DEFAULT 0,
    -- The catalogue's title it is, when it is one.
    media_item_id INTEGER REFERENCES media_items(id) ON DELETE SET NULL,
    PRIMARY KEY (source_id, guide_id, start)
) WITHOUT ROWID;
CREATE INDEX idx_live_programmes_item ON live_programmes (media_item_id, start) WHERE media_item_id IS NOT NULL;

-- Chosen, and lately watched: each profile's own.
CREATE TABLE live_favourites (
    profile_id INTEGER NOT NULL REFERENCES profiles(id)      ON DELETE CASCADE,
    channel_id INTEGER NOT NULL REFERENCES live_channels(id) ON DELETE CASCADE,
    place      INTEGER NOT NULL,
    PRIMARY KEY (profile_id, channel_id)
) WITHOUT ROWID;
CREATE TABLE live_recents (
    profile_id INTEGER NOT NULL REFERENCES profiles(id)      ON DELETE CASCADE,
    channel_id INTEGER NOT NULL REFERENCES live_channels(id) ON DELETE CASCADE,
    watched_at INTEGER NOT NULL,
    PRIMARY KEY (profile_id, channel_id)
) WITHOUT ROWID;

-- A recording: asked for, being made, or made. It keeps the channel's name and the programme's, because both outlive
-- the playlist and the guide they came from.
CREATE TABLE live_recordings (
    id            INTEGER PRIMARY KEY,
    channel_id    INTEGER REFERENCES live_channels(id) ON DELETE SET NULL,
    channel       TEXT    NOT NULL,
    title         TEXT    NOT NULL,
    subtitle      TEXT,
    category      TEXT,
    year          INTEGER,
    season        INTEGER,
    episode       INTEGER,
    media_item_id INTEGER REFERENCES media_items(id) ON DELETE SET NULL,
    -- What is recorded, with the room left on both sides.
    start         INTEGER NOT NULL,
    stop          INTEGER NOT NULL,
    state         TEXT    NOT NULL DEFAULT 'waiting'
                  CHECK (state IN ('waiting', 'recording', 'done', 'short', 'missed', 'failed')),
    why           TEXT,
    -- The files made, one a line: a channel that breaks off goes on in a second.
    files         TEXT    NOT NULL DEFAULT '',
    bytes         INTEGER NOT NULL DEFAULT 0,
    added_at      TEXT    NOT NULL DEFAULT (datetime('now')),
    CHECK (stop > start)
);
CREATE INDEX idx_live_recordings_state ON live_recordings (state, start);
