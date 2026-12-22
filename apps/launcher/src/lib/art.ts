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

/**
 * Keeps the first of each title. The same game from two stores, or its demo,
 * shows the same art, which looks like a mistake in a wall of covers.
 */
export function onePerTitle<T extends { title: string }>(games: T[]): T[] {
  const titles = new Set<string>();
  return games.filter(({ title }) => {
    const key = title
      .toLowerCase()
      .replace(/[^\p{L}\p{N}]+/gu, " ")
      .trim()
      .replace(/ (demo|playtest)$/, "");
    if (titles.has(key)) return false;
    titles.add(key);
    return true;
  });
}
