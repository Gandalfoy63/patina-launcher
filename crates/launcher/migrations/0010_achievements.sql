-- Achievement lists fetched from a store, one per game and source, kept
-- so the game page shows them offline. `list` is JSON.
CREATE TABLE achievement_lists (
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    source TEXT NOT NULL CHECK (source IN ('steam', 'retroachievements')),
    -- The store's id for the game: a Steam app id, a RetroAchievements game id.
    external_id TEXT NOT NULL,
    fetched_at INTEGER NOT NULL,
    list TEXT NOT NULL,
    PRIMARY KEY (game_id, source)
);

-- Achievements a profile ticked by hand on a copy whose store does not
-- track them. Labelled self-reported, never counted for leaderboards.
CREATE TABLE self_reported_achievements (
    profile_id TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    source TEXT NOT NULL,
    api_name TEXT NOT NULL,
    unlocked_at INTEGER NOT NULL,
    PRIMARY KEY (profile_id, game_id, source, api_name)
);
