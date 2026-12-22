import type { Multiplayer } from "@patina/bindings/Multiplayer";
import type { PlayMode } from "@patina/bindings/PlayMode";

/** In the order the filters list them; matches `PlayMode` in `shared/crates/core`. */
export const PLAY_MODES: PlayMode[] = [
  "local",
  "local_four",
  "split_screen",
  "online",
  "online_coop",
  "lan",
  "crossplay",
];

const FOUR_PLAYERS = 4;

export function isPlayMode(value: string | null): value is PlayMode {
  return (PLAY_MODES as string[]).includes(value ?? "");
}

/** Two or more people on one machine. */
export function isLocalParty(modes: Multiplayer | null): boolean {
  if (!modes) return false;
  return (
    modes.local_coop ||
    modes.local_versus ||
    modes.split_screen ||
    (modes.max_local_players ?? 0) > 1
  );
}

/** Mirrors `PlayMode::matches`, for the Library, which filters on the page. */
export function hasPlayMode(modes: Multiplayer | null, mode: PlayMode): boolean {
  if (!modes) return false;
  switch (mode) {
    case "local":
      return isLocalParty(modes);
    case "local_four":
      return (modes.max_local_players ?? 0) >= FOUR_PLAYERS;
    case "split_screen":
      return modes.split_screen;
    case "online":
      return modes.online;
    case "online_coop":
      return modes.online_coop;
    case "lan":
      return modes.lan;
    case "crossplay":
      return modes.crossplay;
  }
}
