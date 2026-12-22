import type { Multiplayer } from "@patina/bindings/Multiplayer";

export const PLAY_MODES = ["local", "split_screen", "online", "online_coop", "lan"] as const;
export type PlayMode = (typeof PLAY_MODES)[number];

export function isPlayMode(value: string | null): value is PlayMode {
  return (PLAY_MODES as readonly string[]).includes(value ?? "");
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

export function hasPlayMode(modes: Multiplayer | null, mode: PlayMode): boolean {
  if (!modes) return false;
  switch (mode) {
    case "local":
      return isLocalParty(modes);
    case "split_screen":
      return modes.split_screen;
    case "online":
      return modes.online;
    case "online_coop":
      return modes.online_coop;
    case "lan":
      return modes.lan;
  }
}
