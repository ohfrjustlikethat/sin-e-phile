-- 0054: a title can be deleted without reading a table as long as the catalogue.
--
-- Deleting a title asks every table that points at one whether it points at this one, and two that grow with the
-- catalogue had no index for it: 551,582 episode numbers, and 989,600 neighbours. 146 ms a title on the development data,
-- 0.2 with these; a folder of 1,000 chapters taken out of the library kept everybody else from writing for two minutes.
CREATE INDEX idx_item_neighbours_neighbour ON item_neighbours (neighbour_id);
-- Hardly any number has one, so only those that do are held.
CREATE INDEX idx_episode_numbering_series ON episode_numbering (series_id) WHERE series_id IS NOT NULL;
