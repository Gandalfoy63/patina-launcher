-- User reviews and players now, from Steam, so Discover can keep poorly
-- received games out of the way. `user_review_count` is the review total;
-- `review_count` stays the store page's recommendation count.
ALTER TABLE catalog_games ADD COLUMN percent_positive INTEGER;
ALTER TABLE catalog_games ADD COLUMN user_review_count INTEGER;
ALTER TABLE catalog_games ADD COLUMN current_players INTEGER;
ALTER TABLE catalog_games ADD COLUMN reception_at INTEGER;
-- Place in Steam's popular upcoming list (0 is first), or NULL when absent.
ALTER TABLE catalog_games ADD COLUMN popular_rank INTEGER;
-- Whether the store page carries Steam's AI-generated content disclosure.
ALTER TABLE catalog_games ADD COLUMN has_ai_content INTEGER NOT NULL DEFAULT 0;
ALTER TABLE catalog_games ADD COLUMN ai_checked_at INTEGER;
