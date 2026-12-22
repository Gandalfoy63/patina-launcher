-- ROM patches attached to a game (section 8.16). The patch file is copied
-- into Patina's data; the ROM is never changed. `base_crc32` is the ROM's
-- CRC-32 when the patch was attached, and `base_size` with `base_modified`
-- spare recomputing it at each launch.
CREATE TABLE rom_patches (
    id INTEGER PRIMARY KEY NOT NULL,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    format TEXT NOT NULL CHECK (format IN ('ips', 'bps', 'ups', 'xdelta')),
    patch_blake3 TEXT NOT NULL,
    base_crc32 INTEGER NOT NULL,
    base_size INTEGER NOT NULL,
    base_modified INTEGER NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 0,
    added_at INTEGER NOT NULL,
    UNIQUE (game_id, patch_blake3)
);
