-- Clips saved from the replay buffer, kept on this device.
CREATE TABLE clips (
    id INTEGER PRIMARY KEY NOT NULL,
    profile_id TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    path TEXT NOT NULL UNIQUE,
    trigger TEXT NOT NULL CHECK (trigger IN ('hotkey', 'achievement', 'overlay')),
    size_bytes INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX clips_by_game ON clips (game_id, profile_id, created_at);
