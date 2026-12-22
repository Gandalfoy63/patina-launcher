-- A game's own controller combos, in place of the ones in settings.
-- `combos` is the JSON of `patina_core::controller::HotkeyCombos`.
CREATE TABLE game_controller_combos (
    game_id TEXT PRIMARY KEY NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    combos TEXT NOT NULL
);
