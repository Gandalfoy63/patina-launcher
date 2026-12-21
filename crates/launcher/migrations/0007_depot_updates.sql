-- A newer Depot build of an installed game, found at the last sync.
CREATE TABLE depot_updates (
    profile_id TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    depot_game_id TEXT NOT NULL,
    build_id TEXT NOT NULL,
    from_version TEXT,
    to_version TEXT,
    size_bytes INTEGER NOT NULL,
    found_at INTEGER NOT NULL,
    PRIMARY KEY (profile_id, depot_game_id)
);

-- An update replaces an installed game's folder and keeps the player's own files.
ALTER TABLE downloads ADD COLUMN is_update INTEGER NOT NULL DEFAULT 0;
