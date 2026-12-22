-- The mod.io game a library game's mods come from, matched by name or
-- picked by the person.
CREATE TABLE mod_game_links (
    game_id TEXT PRIMARY KEY NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    modio_game_id INTEGER NOT NULL,
    modio_game_name TEXT NOT NULL
);
