-- Display mode, HDR and power profile per game (section 8.16).
CREATE TABLE game_system_settings (
    game_id TEXT PRIMARY KEY NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    -- All three set, or none: the game keeps the current mode.
    width INTEGER,
    height INTEGER,
    refresh_hz INTEGER,
    -- NULL leaves HDR alone, 0 turns it off, 1 on.
    hdr INTEGER,
    performance_power INTEGER NOT NULL DEFAULT 0
);
