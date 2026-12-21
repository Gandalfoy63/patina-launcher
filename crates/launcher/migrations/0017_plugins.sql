-- Plugins installed on this device: WebAssembly components with declared
-- permissions (patina-plugins). A plugin runs only when enabled, with the
-- permissions it declares approved, and with the component it was
-- installed with.
CREATE TABLE plugins (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    version TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('library-source', 'metadata-provider')),
    description TEXT NOT NULL DEFAULT '',
    -- JSON of the permissions plugin.json declares.
    permissions TEXT NOT NULL,
    -- JSON of the permissions the person approved; NULL until then.
    approved_permissions TEXT,
    is_enabled INTEGER NOT NULL DEFAULT 0,
    component_sha256 TEXT NOT NULL,
    installed_at INTEGER NOT NULL,
    -- What went wrong on the last run, for the settings page.
    last_error TEXT
);
