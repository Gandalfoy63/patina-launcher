-- Games the user set aside with "Not tonight" in the play picker or the
-- backlog roulette, hidden from both until `until`.
CREATE TABLE picker_skips (
    profile_id TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    until INTEGER NOT NULL,
    PRIMARY KEY (profile_id, game_id)
);
