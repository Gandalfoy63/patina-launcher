import type { GameSummary } from "@patina/bindings/GameSummary";

/** Cover art is what the grid shows; a game without it looks broken there. */
export function hasArt(game: GameSummary): boolean {
  return game.cover_path !== null;
}

/** Steam's software genres, as in `patina_recommend::is_software`. */
const SOFTWARE_GENRES = new Set(
  [
    "Utilities",
    "Design & Illustration",
    "Animation & Modeling",
    "Photo Editing",
    "Video Production",
    "Audio Production",
    "Software Training",
    "Web Publishing",
    "Game Development",
    "Accounting",
  ].map((genre) => genre.toLowerCase()),
);

/** An app such as Wallpaper Engine: in the library, never Home's game to resume. */
export function isSoftware(game: GameSummary): boolean {
  return game.genres.some((genre) => SOFTWARE_GENRES.has(genre.trim().toLowerCase()));
}
