-- The notification center. `payload` is a tagged JSON value the UI turns
-- into words, so notifications follow the language setting.
CREATE TABLE notifications (
    id INTEGER PRIMARY KEY NOT NULL,
    profile_id TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    payload TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    read_at INTEGER
);

CREATE INDEX notifications_by_profile ON notifications (profile_id, id DESC);
