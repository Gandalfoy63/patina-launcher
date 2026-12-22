-- Shared emulator settings a person turned on for a game (section 8.14).
-- `variant` is the JSON of the variant picked for this computer, kept so a
-- game starts with its settings while the Depot is away.
CREATE TABLE game_emulator_settings (
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    emulator_id TEXT NOT NULL,
    config_id INTEGER NOT NULL,
    title TEXT NOT NULL,
    variant TEXT NOT NULL,
    applied_at INTEGER NOT NULL,
    PRIMARY KEY (game_id, emulator_id)
);
