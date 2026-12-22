-- Mods installed for a game (patina-mods). Each one is unpacked into
-- mods/<game id>/staged/<mod id> and shown to the game through an overlay
-- when Patina starts it; the game folder is never changed.
CREATE TABLE mods (
    id INTEGER PRIMARY KEY,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    version TEXT,
    source TEXT NOT NULL CHECK (source IN ('file', 'modio', 'nexus')),
    source_mod_id TEXT,
    source_file_id TEXT,
    -- Folder of the game the mod's files go below, such as Data.
    subfolder TEXT,
    -- JSON array of the mod's files, relative, with / separators.
    files TEXT NOT NULL DEFAULT '[]',
    size_bytes INTEGER NOT NULL DEFAULT 0,
    installed_at INTEGER NOT NULL
);

CREATE INDEX mods_by_game ON mods (game_id);

-- Mod setups of a game; one is active at a time.
CREATE TABLE mod_profiles (
    id INTEGER PRIMARY KEY,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    UNIQUE (game_id, name)
);

CREATE UNIQUE INDEX one_active_mod_profile ON mod_profiles (game_id) WHERE is_active = 1;

-- Which mods a profile uses, in load order: a higher position wins.
CREATE TABLE mod_profile_entries (
    profile_id INTEGER NOT NULL REFERENCES mod_profiles (id) ON DELETE CASCADE,
    mod_id INTEGER NOT NULL REFERENCES mods (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    is_enabled INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (profile_id, mod_id)
);
