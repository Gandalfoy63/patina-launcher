import type { GameSummary } from "@patina/bindings/GameSummary";

/** Cover art is what the grid shows; a game without it looks broken there. */
export function hasArt(game: GameSummary): boolean {
  return game.cover_path !== null;
}
