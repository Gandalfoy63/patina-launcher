-- Metadata edits: the edited value is written into games, the value it
-- replaced is kept here so the edit can be undone, and the row tells
-- metadata refreshes to leave the field alone.
CREATE TABLE game_edits (
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    -- title, tags, cover, hero or logo.
    field TEXT NOT NULL,
    original TEXT,
    edited_at INTEGER NOT NULL,
    PRIMARY KEY (game_id, field)
);

-- Collections belong to a profile. A manual collection lists its games; a
-- smart one keeps Library filters (JSON of collections::SmartFilter).
CREATE TABLE collections (
    id TEXT PRIMARY KEY NOT NULL,
    profile_id TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    filter TEXT,
    created_at INTEGER NOT NULL,
    UNIQUE (profile_id, name)
);

CREATE TABLE collection_games (
    collection_id TEXT NOT NULL REFERENCES collections (id) ON DELETE CASCADE,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    added_at INTEGER NOT NULL,
    PRIMARY KEY (collection_id, game_id)
);

CREATE INDEX collection_games_game ON collection_games (game_id);
