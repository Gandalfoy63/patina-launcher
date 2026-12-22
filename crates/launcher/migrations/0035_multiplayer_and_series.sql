-- How a game is played together, the series it belongs to and its other
-- releases (patina_core::multiplayer), as JSON. NULL multiplayer means no
-- source said. Clearing metadata_checked_at fetches them for games already
-- in the library; the refresh only fills empty fields.
ALTER TABLE games ADD COLUMN multiplayer TEXT;
ALTER TABLE games ADD COLUMN series TEXT NOT NULL DEFAULT '[]';
ALTER TABLE games ADD COLUMN related TEXT NOT NULL DEFAULT '[]';
UPDATE games SET metadata_checked_at = NULL;
