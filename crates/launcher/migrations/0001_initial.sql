-- Launcher library database. Times are Unix seconds.

CREATE TABLE profiles (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    -- Highest age rating this profile may see (PEGI age: 3, 7, 12, 16, 18). NULL is no limit.
    age_limit INTEGER,
    is_child INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);

CREATE TABLE library_folders (
    id INTEGER PRIMARY KEY NOT NULL,
    path TEXT NOT NULL UNIQUE,
    added_at INTEGER NOT NULL
);

CREATE TABLE games (
    id TEXT PRIMARY KEY NOT NULL,
    title TEXT NOT NULL,
    sort_title TEXT NOT NULL,
    platform TEXT NOT NULL,
    -- Normalized title and platform: copies from several stores share one key.
    merge_key TEXT NOT NULL UNIQUE,
    description TEXT,
    developer TEXT,
    publisher TEXT,
    release_year INTEGER,
    genres TEXT NOT NULL DEFAULT '[]',
    tags TEXT NOT NULL DEFAULT '[]',
    cover_path TEXT,
    hero_path TEXT,
    logo_path TEXT,
    header_path TEXT,
    added_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE game_sources (
    id INTEGER PRIMARY KEY NOT NULL,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    store TEXT NOT NULL,
    external_id TEXT NOT NULL,
    is_installed INTEGER NOT NULL,
    install_path TEXT,
    size_bytes INTEGER,
    -- uri, executable or rom.
    launch_kind TEXT,
    launch_target TEXT,
    launch_arguments TEXT NOT NULL DEFAULT '[]',
    launch_working_directory TEXT,
    store_playtime_minutes INTEGER NOT NULL DEFAULT 0,
    store_last_played INTEGER,
    version TEXT,
    seen_at INTEGER NOT NULL,
    UNIQUE (store, external_id)
);

CREATE INDEX game_sources_game ON game_sources (game_id);

CREATE TABLE launch_options (
    game_id TEXT PRIMARY KEY NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    arguments TEXT NOT NULL DEFAULT '[]',
    environment TEXT NOT NULL DEFAULT '{}',
    -- JSON of patina_core::game::Runner, NULL for the default.
    runner TEXT,
    working_directory TEXT,
    emulator_id TEXT,
    preferred_source_id INTEGER REFERENCES game_sources (id) ON DELETE SET NULL
);

CREATE TABLE play_sessions (
    id INTEGER PRIMARY KEY NOT NULL,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    profile_id TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    started_at INTEGER NOT NULL,
    ended_at INTEGER NOT NULL,
    duration_seconds INTEGER NOT NULL
);

CREATE INDEX play_sessions_game ON play_sessions (game_id, profile_id);

CREATE TABLE settings (
    key TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
);

-- Responses from third-party APIs (ProtonDB...), so the launcher stays fast and polite.
CREATE TABLE http_cache (
    url TEXT PRIMARY KEY NOT NULL,
    body TEXT NOT NULL,
    fetched_at INTEGER NOT NULL
);
