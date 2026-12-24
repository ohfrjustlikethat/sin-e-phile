-- 0037 — A release's extras (SPEC.md Appendix F, I15).
--
-- Featurettes, interviews and deleted scenes found beside a film or a show: never searched for as titles (Phase 16),
-- each kept here with the title it came with, and offered under "Extras" on that title's page. Replaced for a folder
-- at each of its scans; like local_files.path, a path is this machine's.
CREATE TABLE local_extras (
    path          TEXT    PRIMARY KEY,
    folder_id     INTEGER NOT NULL REFERENCES library_folders(id) ON DELETE CASCADE,
    media_item_id INTEGER NOT NULL REFERENCES media_items(id)     ON DELETE CASCADE,
    label         TEXT    NOT NULL
);
CREATE INDEX local_extras_title ON local_extras(media_item_id);
