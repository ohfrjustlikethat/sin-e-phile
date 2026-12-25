-- 0048: where a download's torrent keeps its files (Appendix F, I84). Two episodes of one season pack are one torrent,
-- which has one folder: the second episode takes the first's, so both are fetched together and neither moves the
-- other; clearing one deletes its own file, not the folder the other still uses. NULL: not added yet, or a download
-- made before this (its folder is named after its title).
ALTER TABLE downloads ADD COLUMN folder TEXT;
