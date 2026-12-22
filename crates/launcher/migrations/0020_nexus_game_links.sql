-- The Nexus Mods game (its domain, as in nxm:// links) a library game's
-- mods come from, matched by name or picked by the person.
CREATE TABLE nexus_game_links (
    game_id TEXT PRIMARY KEY NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    domain TEXT NOT NULL,
    name TEXT NOT NULL
);

CREATE INDEX nexus_game_links_by_domain ON nexus_game_links (domain);
