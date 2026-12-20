-- Thumbs up, thumbs down and "Not interested" on Discover cards and game pages.
-- Keys are catalog ids ("steam:620") or "game:<id>" for owned games.
CREATE TABLE taste_feedback (
    profile_id TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    item_key TEXT NOT NULL,
    verdict TEXT NOT NULL CHECK (verdict IN ('up', 'down', 'not_interested')),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (profile_id, item_key)
);
