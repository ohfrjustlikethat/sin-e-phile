-- 0051: Phase 24, Binge Intelligence.

-- That one copy of a film or an episode was read for its openings, recap, credits and chapters, by which version of the
-- rules, and beside which other copies: a season with a new episode is worth reading again. `source` names the copy (a
-- file here with its size and time, or a file of a torrent), because two releases of one episode are timed apart.
CREATE TABLE segment_reads (
    source        TEXT    PRIMARY KEY,
    media_item_id INTEGER NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
    -- The file here it is, so that a file taken out of the library takes this with it. NULL for a stream.
    local_file_id INTEGER REFERENCES local_files(id) ON DELETE CASCADE,
    rules         INTEGER NOT NULL,
    beside        TEXT    NOT NULL DEFAULT '',
    read_at       TEXT    NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX idx_segment_reads_item ON segment_reads (media_item_id);
CREATE INDEX idx_segment_reads_file ON segment_reads (local_file_id);

-- What was found in it, in seconds from its start. Credits with something after them say where they end; `to_seconds`
-- is NULL for credits that run to the end, and for a chapter, which is only a mark.
CREATE TABLE segments (
    source       TEXT NOT NULL REFERENCES segment_reads(source) ON DELETE CASCADE,
    kind         TEXT NOT NULL,
    from_seconds REAL NOT NULL,
    to_seconds   REAL,
    PRIMARY KEY (source, kind, from_seconds),
    CHECK (kind IN ('opening', 'recap', 'credits', 'chapter')),
    CHECK (from_seconds >= 0 AND (to_seconds IS NULL OR to_seconds > from_seconds))
);

-- What a person does when offered a skip: how many offers in a row they let pass, and how many in a row they took.
-- Someone who never skips stops being asked, and someone who always does is offered to have it done for them.
CREATE TABLE skip_habits (
    profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    kind       TEXT    NOT NULL,
    passed     INTEGER NOT NULL DEFAULT 0,
    taken      INTEGER NOT NULL DEFAULT 0,
    -- 'ask', 'always' or 'never', once they have said so themselves. NULL: learnt from the two counts.
    chosen     TEXT,
    PRIMARY KEY (profile_id, kind),
    CHECK (kind IN ('opening', 'recap', 'credits')),
    CHECK (chosen IS NULL OR chosen IN ('ask', 'always', 'never'))
);

-- Appendix F, I05: how a person watches one show: the sound and the subtitles they chose, and the shift they gave the
-- subtitles. An empty subtitle language is subtitles off; NULL is never chosen.
CREATE TABLE series_playback (
    profile_id        INTEGER NOT NULL REFERENCES profiles(id)    ON DELETE CASCADE,
    series_id         INTEGER NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
    audio_language    TEXT,
    audio_title       TEXT,
    subtitle_language TEXT,
    subtitle_title    TEXT,
    subtitle_delay_ms INTEGER NOT NULL DEFAULT 0,
    updated_at        TEXT    NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (profile_id, series_id)
);

-- Appendix F, I11: subtitles a person passed over for the next one, for one file, so it does not open with them again.
-- The names are `subtitle_nudges`'.
CREATE TABLE subtitle_rejects (
    file_key     TEXT NOT NULL,
    subtitle_key TEXT NOT NULL,
    PRIMARY KEY (file_key, subtitle_key)
) WITHOUT ROWID;

-- Appendix F, I13: how many of a followed show's next episodes to keep on this PC (0 for none), and the sound and
-- the quality to fetch them in.
ALTER TABLE followed_shows ADD COLUMN keep_next INTEGER NOT NULL DEFAULT 0 CHECK (keep_next BETWEEN 0 AND 10);
ALTER TABLE followed_shows ADD COLUMN keep_audio TEXT;
ALTER TABLE followed_shows ADD COLUMN keep_quality TEXT;
