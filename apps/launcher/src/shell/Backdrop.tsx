import type { GameSummary } from "@patina/bindings/GameSummary";
import { cx } from "@patina/ui";
import { useEffect, useMemo, useState } from "react";
import { useMatch } from "react-router";
import { fileUrl } from "../lib/ipc";
import { useGames } from "../lib/queries";
import { SoftArt } from "./SoftArt";

function art(game: GameSummary | undefined): string | null {
  return fileUrl(game?.hero_path ?? game?.header_path ?? game?.cover_path);
}

/** A little longer than the cross-fade, then the old art is let go. */
const SWAP_MS = 450;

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

  // One art dissolves into the next, once the next has loaded: never a cut or a blank.
  const [shown, setShown] = useState<string | null>(null);
  const [previous, setPrevious] = useState<string | null>(null);
  const show = (next: string) => {
    setPrevious(shown === next ? null : shown);
    setShown(next);
  };
  // Back to art that is still fading out: it is loaded already and says nothing.
  if (source && source !== shown && source === previous) show(source);
  useEffect(() => {
    if (!previous) return;
    const timer = window.setTimeout(() => setPrevious(null), SWAP_MS);
    return () => window.clearTimeout(timer);
  }, [previous]);

  if (!source) return null;
  const layers = [...new Set([previous, shown, source])].filter((layer) => layer !== null);
  return (
    <div
      aria-hidden
      data-still-images
      className="pointer-events-none fixed inset-0 -z-10 overflow-hidden will-change-transform"
    >
      {layers.map((layer) => (
        <SoftArt
          key={layer}
          src={layer}
          onReady={(picture) => {
            if (layer !== source || layer === shown) return;
            // Cached art can be ready before its first style is computed, and
            // would then skip the fade: computing it here gives it a start.
            void getComputedStyle(picture).opacity;
            show(layer);
          }}
          className={cx(
            "absolute inset-0 h-full w-full scale-110 object-cover transition-opacity will-change-[opacity] duration-400 ease-standard",
            layer === shown ? "opacity-60" : "opacity-0",
          )}
        />
      ))}
      <div className="absolute inset-0 bg-gradient-to-b from-canvas/30 via-canvas/65 to-canvas/95" />
    </div>
  );
}
