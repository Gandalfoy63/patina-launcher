-- A Depot build installed beside the game's main copy (section 8.14,
-- multiple versions). Its manifest id is `<game id>#<build id>`, so it is
-- its own source, never updated.
ALTER TABLE downloads ADD COLUMN is_extra_version INTEGER NOT NULL DEFAULT 0;
