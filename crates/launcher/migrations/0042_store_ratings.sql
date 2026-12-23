-- Every rating board was asked about the game, not only the American one.
-- Until then nobody knows whether an age limit lets it through.
ALTER TABLE catalog_games ADD COLUMN has_ratings INTEGER NOT NULL DEFAULT 0;
-- The year a game first came out, where the store gives one: `release_year`
-- is when it came to Steam, often many years later.
ALTER TABLE catalog_games ADD COLUMN original_year INTEGER;
