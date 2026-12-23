-- Larger pictures (Settings, Appearance, Sharper pictures), kept beside the
-- first files so the setting works both ways without a new download. They are
-- used while the setting is on and the picture was not replaced by hand.
ALTER TABLE games ADD COLUMN sharp_cover_path TEXT;
ALTER TABLE games ADD COLUMN sharp_hero_path TEXT;
ALTER TABLE games ADD COLUMN sharp_logo_path TEXT;
ALTER TABLE games ADD COLUMN sharp_icon_path TEXT;
ALTER TABLE games ADD COLUMN sharp_checked_at INTEGER;
ALTER TABLE catalog_games ADD COLUMN sharp_cover_path TEXT;
ALTER TABLE catalog_games ADD COLUMN sharp_checked_at INTEGER;
