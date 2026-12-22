-- Badges, XP and goals (section 8.14). Sessions with cheats earn no XP.
ALTER TABLE play_sessions ADD COLUMN has_cheats INTEGER NOT NULL DEFAULT 0;

-- The first time each badge tier was reached, so its date stays put.
CREATE TABLE earned_badges (
    profile_id TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    badge TEXT NOT NULL,
    tier INTEGER NOT NULL,
    earned_at INTEGER NOT NULL,
    PRIMARY KEY (profile_id, badge, tier)
);

CREATE TABLE goals (
    id INTEGER PRIMARY KEY NOT NULL,
    profile_id TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('beat_games', 'play_hours', 'play_new_games')),
    target INTEGER NOT NULL,
    starts_at INTEGER NOT NULL,
    ends_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX goals_profile ON goals (profile_id, ends_at);

-- Minutes played with others, from the Depot, kept for when it is away.
CREATE TABLE together_minutes (
    profile_id TEXT PRIMARY KEY NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    minutes INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
