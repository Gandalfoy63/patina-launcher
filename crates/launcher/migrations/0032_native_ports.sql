-- Native ports Patina installed for a game (patina_core::ports). The port
-- is also a game source (store 'manual', external id 'port:<id>'), so Play
-- and the copy picker treat it like any installed copy.
CREATE TABLE native_ports (
    port_id TEXT NOT NULL,
    game_id TEXT NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    version TEXT NOT NULL,
    install_dir TEXT NOT NULL,
    program_path TEXT NOT NULL,
    installed_at INTEGER NOT NULL,
    PRIMARY KEY (port_id, game_id)
);
