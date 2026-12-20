-- Discover, recommendations, age limits, wishlist and completion (milestone 3).

-- Store games Discover shows, owned or not. Ids are "<store>:<store id>".
CREATE TABLE catalog_games (
    id TEXT PRIMARY KEY NOT NULL,
    title TEXT NOT NULL,
    platforms TEXT NOT NULL DEFAULT '[]',
    genres TEXT NOT NULL DEFAULT '[]',
    tags TEXT NOT NULL DEFAULT '[]',
    description TEXT,
    developer TEXT,
    release_year INTEGER,
    release_date INTEGER,
    is_coming_soon INTEGER NOT NULL DEFAULT 0,
    is_adult INTEGER NOT NULL DEFAULT 0,
    -- Minimum age in years (PEGI, USK or ESRB). NULL is unrated.
    age_rating INTEGER,
    score INTEGER,
    review_count INTEGER,
    store_url TEXT NOT NULL,
    currency TEXT,
    price_cents INTEGER,
    original_price_cents INTEGER,
    discount_percent INTEGER,
    discount_ends_at INTEGER,
    is_free INTEGER NOT NULL DEFAULT 0,
    -- Store front lists it was last seen in, as JSON: ["top_sellers", "specials"].
    lists TEXT NOT NULL DEFAULT '[]',
    steam_app_id TEXT,
    cover_path TEXT,
    hero_path TEXT,
    header_path TEXT,
    -- When the full store page was last read; NULL until then.
    details_at INTEGER,
    seen_at INTEGER NOT NULL
);

CREATE INDEX catalog_games_steam ON catalog_games (steam_app_id);

-- Giveaways from store feeds, live or announced.
CREATE TABLE free_games (
    id TEXT PRIMARY KEY NOT NULL,
    store TEXT NOT NULL,
    title TEXT NOT NULL,
    store_url TEXT NOT NULL,
    cover_path TEXT,
    starts_at INTEGER NOT NULL,
    ends_at INTEGER NOT NULL,
    seen_at INTEGER NOT NULL
);

CREATE TABLE wishlist (
    profile_id TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    catalog_id TEXT NOT NULL REFERENCES catalog_games (id) ON DELETE CASCADE,
    added_at INTEGER NOT NULL,
    PRIMARY KEY (profile_id, catalog_id)
);

CREATE TABLE completion (
    profile_id TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    status TEXT NOT NULL CHECK (status IN ('backlog', 'playing', 'beaten', 'abandoned')),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (profile_id, game_id)
);

-- Weights the user set by hand on the taste page.
CREATE TABLE taste_adjustments (
    profile_id TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('genre', 'tag', 'platform', 'era')),
    value TEXT NOT NULL,
    weight REAL NOT NULL CHECK (weight BETWEEN -1 AND 1),
    PRIMARY KEY (profile_id, kind, value)
);

-- Favourites picked in onboarding or on the taste page: an owned game or a store game.
CREATE TABLE taste_seeds (
    profile_id TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    game_id TEXT REFERENCES games (id) ON DELETE CASCADE,
    catalog_id TEXT REFERENCES catalog_games (id) ON DELETE CASCADE,
    added_at INTEGER NOT NULL,
    CHECK ((game_id IS NULL) <> (catalog_id IS NULL))
);

CREATE UNIQUE INDEX taste_seeds_game ON taste_seeds (profile_id, game_id) WHERE game_id IS NOT NULL;
CREATE UNIQUE INDEX taste_seeds_catalog ON taste_seeds (profile_id, catalog_id) WHERE catalog_id IS NOT NULL;

ALTER TABLE games ADD COLUMN age_rating INTEGER;
ALTER TABLE games ADD COLUMN release_date INTEGER;

-- Argon2 hash of a PIN that guards switching into this profile from a child profile.
ALTER TABLE profiles ADD COLUMN pin_hash TEXT;
