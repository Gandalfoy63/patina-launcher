-- A summary of each logged play session (section 8.14). `timeline` is the
-- JSON array of the frame rate over the session, for the game page chart.
CREATE TABLE performance_reports (
    id INTEGER PRIMARY KEY NOT NULL,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    profile_id TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    started_at INTEGER NOT NULL,
    duration_seconds INTEGER NOT NULL,
    frame_count INTEGER NOT NULL,
    average_fps REAL NOT NULL,
    low_fps REAL NOT NULL,
    stutter_count INTEGER NOT NULL,
    max_cpu_temp REAL,
    max_gpu_temp REAL,
    max_ram_gb REAL,
    timeline TEXT NOT NULL,
    device TEXT NOT NULL,
    cpu TEXT NOT NULL,
    gpu TEXT NOT NULL,
    emulator_id TEXT,
    settings_preset TEXT,
    shared_at INTEGER
);

CREATE INDEX performance_reports_game ON performance_reports (game_id, profile_id, started_at);
