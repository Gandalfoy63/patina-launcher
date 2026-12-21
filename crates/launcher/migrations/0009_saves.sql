-- Save snapshots kept on this computer, newest first per game. The archive
-- is saves/<game_id>/<id>.zip in the data folder.
CREATE TABLE save_snapshots (
    id TEXT PRIMARY KEY NOT NULL,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    saved_at INTEGER NOT NULL,
    device_name TEXT NOT NULL,
    playtime_minutes INTEGER NOT NULL,
    file_count INTEGER NOT NULL,
    size_bytes INTEGER NOT NULL,
    checksum TEXT NOT NULL,
    -- Why it was made: session, manual, before_restore, from_depot.
    reason TEXT NOT NULL,
    -- Set once the Depot has it.
    depot_snapshot_id TEXT
);

CREATE INDEX save_snapshots_by_game ON save_snapshots (game_id, created_at);
