-- The person opted this game in to the overlay drawn inside it (Windows).
-- Never used for a game with anti-cheat.
ALTER TABLE launch_options ADD COLUMN overlay_injection INTEGER NOT NULL DEFAULT 0;
