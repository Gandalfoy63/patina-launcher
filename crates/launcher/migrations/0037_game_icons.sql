-- The small square icon a store or SteamGridDB has for a game, shown in the
-- library's game list. Metadata is checked again once to find icons.
ALTER TABLE games ADD COLUMN icon_path TEXT;
UPDATE games SET metadata_checked_at = NULL;
