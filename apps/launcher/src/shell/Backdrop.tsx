import type { GameSummary } from "@patina/bindings/GameSummary";
import { useMemo } from "react";
import { useMatch } from "react-router";
import { fileUrl } from "../lib/ipc";
import { useGames } from "../lib/queries";

function art(game: GameSummary | undefined): string | null {
  return fileUrl(game?.hero_path ?? game?.header_path ?? game?.cover_path);
}

/**
 * The ambient background: the open game's art, or the last played game's,
 * blurred and dimmed behind the whole app, under a scrim so text stays readable.
 * Game art with a scrim is the one place a gradient is allowed.
 */
export function Backdrop() {
  const games = useGames();
  const gameMatch = useMatch("/game/:gameId");
  const openGameId = gameMatch?.params.gameId;

  const source = useMemo(() => {
    const all = games.data ?? [];
    const open = all.find((game) => game.id === openGameId);
    if (open && art(open)) return art(open);
    const lastPlayed = all
      .filter((game) => game.last_played !== null && (game.hero_path ?? game.header_path))
      .sort((left, right) => (right.last_played ?? 0) - (left.last_played ?? 0))[0];
    return art(lastPlayed);
  }, [games.data, openGameId]);

  if (!source) return null;
  return (
    <div aria-hidden className="pointer-events-none fixed inset-0 -z-10 overflow-hidden">
      <img
        key={source}
        src={source}
        alt=""
        draggable={false}
        className="absolute inset-0 h-full w-full scale-110 object-cover opacity-60 blur-2xl"
      />
      <div className="absolute inset-0 bg-gradient-to-b from-canvas/30 via-canvas/65 to-canvas/95" />
    </div>
  );
}
