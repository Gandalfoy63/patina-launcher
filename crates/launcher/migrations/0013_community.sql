-- Steam news and website per game, kept a few hours so a game page does
-- not call Steam on every visit.
CREATE TABLE community_cache (
    game_id TEXT PRIMARY KEY NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    website TEXT,
    -- JSON of patina_metadata::steam_news::NewsItem.
    news TEXT NOT NULL,
    fetched_at INTEGER NOT NULL
);
