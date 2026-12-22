-- The quick menu's choices per game (section 8.16), kept for its next launch.
-- NULL leaves each alone.
ALTER TABLE game_system_settings ADD COLUMN power_limit_watts INTEGER;
ALTER TABLE game_system_settings ADD COLUMN fps_limit INTEGER;
-- MangoHud's look: hidden, fps_only, compact, detailed or full.
ALTER TABLE game_system_settings ADD COLUMN hud_preset TEXT;
-- The emulator's internal resolution multiplier.
ALTER TABLE game_system_settings ADD COLUMN resolution_scale INTEGER;
