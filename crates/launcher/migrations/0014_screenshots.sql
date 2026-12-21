-- SHA-256 of screenshots on this device, so each file is hashed once and
-- matched with the copies on the Depot.
CREATE TABLE screenshot_hashes (
    path TEXT PRIMARY KEY NOT NULL,
    size_bytes INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    checksum TEXT NOT NULL
);
