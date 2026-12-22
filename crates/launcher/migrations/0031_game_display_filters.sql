-- Games where the platform's display filter is switched off (section 8.16).
-- A game with no row follows its platform.
CREATE TABLE game_display_filters (
    game_id TEXT PRIMARY KEY NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    is_enabled INTEGER NOT NULL
);
