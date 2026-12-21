-- A local profile linked to a Depot account. The client key is in the system keyring.
CREATE TABLE depot_links (
    profile_id TEXT PRIMARY KEY NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    url TEXT NOT NULL,
    -- SHA-256 of a self-signed certificate, pinned. NULL for a certificate a CA signed.
    fingerprint TEXT,
    username TEXT NOT NULL,
    display_name TEXT NOT NULL,
    depot_name TEXT NOT NULL,
    linked_at INTEGER NOT NULL,
    synced_at INTEGER
);

-- Games from a Depot: queued, running, finished or failed.
CREATE TABLE downloads (
    id INTEGER PRIMARY KEY NOT NULL,
    profile_id TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    depot_game_id TEXT NOT NULL,
    title TEXT NOT NULL,
    platform TEXT NOT NULL,
    -- queued, downloading, paused, verifying, installing, completed, failed, cancelled.
    status TEXT NOT NULL,
    -- Background downloads wait for the download window and pause while a game runs.
    is_background INTEGER NOT NULL DEFAULT 0,
    position INTEGER NOT NULL,
    library_folder TEXT NOT NULL,
    target_folder TEXT NOT NULL,
    total_bytes INTEGER NOT NULL,
    downloaded_bytes INTEGER NOT NULL DEFAULT 0,
    error TEXT,
    -- The DepotGameDetail the download started from: files, checksums, launch and setup.
    detail TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    finished_at INTEGER
);

CREATE INDEX downloads_queue ON downloads (status, position);

-- Setup steps already run for an installed game, so they run once.
CREATE TABLE setup_runs (
    game_id TEXT PRIMARY KEY NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    ran_at INTEGER NOT NULL
);
