-- ROMs, hash identification and metadata sources (milestone 2).

ALTER TABLE game_sources ADD COLUMN file_format TEXT;
-- A disc serial (SLUS-20312) or a Switch title id.
ALTER TABLE game_sources ADD COLUMN serial TEXT;
-- The No-Intro or Redump name when the file's hash is in an imported DAT.
ALTER TABLE game_sources ADD COLUMN verified_name TEXT;

-- Adult or erotic content, from store descriptors or IGDB themes.
ALTER TABLE games ADD COLUMN is_adult INTEGER NOT NULL DEFAULT 0;
-- When outside metadata sources were last asked about this game.
ALTER TABLE games ADD COLUMN metadata_checked_at INTEGER;

-- Hashes are slow for disc images: keep them until the file changes.
CREATE TABLE file_hashes (
    path TEXT PRIMARY KEY NOT NULL,
    size INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    crc32 TEXT NOT NULL,
    sha1 TEXT NOT NULL,
    -- NES ROMs without their iNES header, as No-Intro lists them.
    headerless_sha1 TEXT,
    hashed_at INTEGER NOT NULL
);

CREATE TABLE dat_files (
    id INTEGER PRIMARY KEY NOT NULL,
    file_name TEXT NOT NULL UNIQUE,
    system TEXT NOT NULL,
    entry_count INTEGER NOT NULL,
    imported_at INTEGER NOT NULL
);

CREATE TABLE dat_entries (
    dat_id INTEGER NOT NULL REFERENCES dat_files (id) ON DELETE CASCADE,
    game TEXT NOT NULL,
    file_name TEXT NOT NULL,
    size INTEGER,
    crc32 TEXT,
    sha1 TEXT,
    serial TEXT
);

CREATE INDEX dat_entries_sha1 ON dat_entries (sha1);
CREATE INDEX dat_entries_serial ON dat_entries (serial);
