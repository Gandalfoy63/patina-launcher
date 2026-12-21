-- Imported theme files: only the colour tokens they set, already checked.
CREATE TABLE themes (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    -- JSON object of token name (without --color-) to colour value.
    tokens TEXT NOT NULL,
    imported_at INTEGER NOT NULL
);
