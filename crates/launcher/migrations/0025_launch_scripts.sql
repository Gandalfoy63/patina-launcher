-- Programs run before a game starts and after it stops (section 8.14).
-- Local only: they are set on this computer and are never exported,
-- backed up, shared or taken from the Depot.
CREATE TABLE launch_scripts (
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    phase TEXT NOT NULL CHECK (phase IN ('before', 'after')),
    program TEXT NOT NULL,
    -- JSON array of strings, passed as is with no shell.
    arguments TEXT NOT NULL DEFAULT '[]',
    PRIMARY KEY (game_id, phase)
);
