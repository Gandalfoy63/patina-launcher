-- Games uninstalled into a compressed local archive, restored without a
-- download (section 8.16).
CREATE TABLE game_archives (
    game_id TEXT PRIMARY KEY NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    archive_path TEXT NOT NULL,
    -- Where the game folder was, and goes back to.
    original_path TEXT NOT NULL,
    -- Relative links inside the game, as JSON [[link, target], ...]: tar
    -- links are refused on restore, so they are kept here.
    links TEXT NOT NULL DEFAULT '[]',
    size_bytes INTEGER NOT NULL,
    archived_bytes INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);
