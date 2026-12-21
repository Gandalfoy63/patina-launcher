-- Store front lists include DLC, soundtracks, demos and hardware; Discover shows games only.
ALTER TABLE catalog_games ADD COLUMN is_game INTEGER NOT NULL DEFAULT 1;
