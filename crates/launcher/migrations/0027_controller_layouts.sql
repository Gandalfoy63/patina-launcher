-- A game's controller remapping (section 8.14). `layout` is the JSON of
-- `patina_core::controller::ControllerLayout`; `shared_from` is the Depot
-- layout it was taken from, if any.
CREATE TABLE game_controller_layouts (
    game_id TEXT PRIMARY KEY NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    layout TEXT NOT NULL,
    shared_from INTEGER,
    is_enabled INTEGER NOT NULL DEFAULT 1,
    updated_at INTEGER NOT NULL
);
