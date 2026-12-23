-- Browsing the whole store: answers of the store's lists, kept for a short
-- while so pages load at once and still open without a connection.
CREATE TABLE store_batches (
    -- A hash of what was asked, the same for every profile.
    query_key TEXT NOT NULL,
    -- The first row of the batch in the store's list.
    start INTEGER NOT NULL,
    -- Games as JSON; null where the store listed something else.
    games TEXT NOT NULL,
    -- The Steam app ids of `games`, as a JSON array.
    app_ids TEXT NOT NULL,
    total INTEGER NOT NULL,
    -- Where the next batch starts. NULL at the end of the list.
    next_start INTEGER,
    -- PEGI and USK ratings were read too, for profiles with an age limit.
    has_ratings INTEGER NOT NULL DEFAULT 0,
    saved_at INTEGER NOT NULL,
    PRIMARY KEY (query_key, start)
);

CREATE INDEX store_batches_saved ON store_batches (saved_at);

-- Steam tag ids, most used first, as a JSON array.
ALTER TABLE catalog_games ADD COLUMN store_tags TEXT NOT NULL DEFAULT '[]';
