import type { GameSummary } from "@patina/bindings/GameSummary";
import { isMotionReduced } from "@patina/ui";
import { useQuery } from "@tanstack/react-query";
import { useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { hasArt, isSoftware, onePerTitle } from "../lib/art";
import { api, fileUrl } from "../lib/ipc";
import { keys, useBootstrap } from "../lib/queries";
import { LaunchScene } from "./LaunchScene";
import { type LaunchTrigger, markLaunchScenePlayed, shouldPlay } from "./played";

const COVER_COUNT = 36;
/** Covers for the box, the most recently played games first. */
function pickCovers(games: GameSummary[]): string[] {
  const played = games
    .filter((game) => hasArt(game) && !isSoftware(game))
    .sort((a, b) => (b.last_played ?? 0) - (a.last_played ?? 0));
  const urls = onePerTitle(played).flatMap((game) => fileUrl(game.cover_path) ?? []);
  return [...new Set(urls)].slice(0, COVER_COUNT);
}

const isDocumentVisible = () => document.visibilityState === "visible";
function onVisibilityChange(listener: () => void) {
  document.addEventListener("visibilitychange", listener);
  return () => document.removeEventListener("visibilitychange", listener);
}

/** The launch scene on demand, for the developer options. */
export function LaunchPreview({ onDone }: { onDone: () => void }) {
  const games = useQuery({ queryKey: keys.games, queryFn: api.listGames });
  const covers = useMemo(() => pickCovers(games.data ?? []), [games.data]);
  return <LaunchScene mode="launch" covers={covers} onDone={onDone} />;
}

/** Plays the launch scene over the app: once at start, and each time Big Picture opens. */
export function LaunchOverlay({ trigger }: { trigger: LaunchTrigger }) {
  const [isPlaying, setIsPlaying] = useState(() => shouldPlay(trigger));
  const settings = useBootstrap().data?.settings;
  // The setting as well as the document: at start the document does not have it yet.
  const isReduced = (settings?.reduce_motion ?? false) || isMotionReduced();
  const isShown = isPlaying && !isReduced;
  const isVisible = useSyncExternalStore(onVisibilityChange, isDocumentVisible);
  const games = useQuery({ queryKey: keys.games, queryFn: api.listGames, enabled: isShown });
  const covers = useMemo(() => pickCovers(games.data ?? []), [games.data]);

  const finish = () => {
    markLaunchScenePlayed();
    setIsPlaying(false);
  };
  // Turning reduced motion off later must not play a scene that was due earlier.
  useEffect(() => {
    if (!isPlaying || !isReduced) return;
    markLaunchScenePlayed();
    setIsPlaying(false);
  }, [isPlaying, isReduced]);

  if (!isShown) return null;
  return (
    <LaunchScene
      mode="launch"
      covers={covers}
      // Started in the tray, the scene waits for the window to show.
      isWaiting={!isVisible}
      onDone={finish}
    />
  );
}
