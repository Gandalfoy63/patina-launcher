import type { Platform } from "@patina/bindings/Platform";
import type { Store } from "@patina/bindings/Store";
import {
  FolderOpen,
  Gamepad2,
  type LucideIcon,
  Monitor,
  Puzzle,
  Server,
  ShoppingBag,
} from "lucide-react";
import {
  type SimpleIcon,
  siBattledotnet,
  siEa,
  siEpicgames,
  siGogdotcom,
  siItchdotio,
  siPlaystation,
  siProtondb,
  siSega,
  siSteam,
  siUbisoft,
  siWine,
} from "simple-icons";

// Brand marks from Simple Icons (CC0). Brands that asked Simple Icons to remove
// their logo (Nintendo, Microsoft Xbox, Amazon) get a plain icon instead.
type Mark = SimpleIcon | LucideIcon;

const STORE_MARKS: Record<Store, Mark> = {
  steam: siSteam,
  gog: siGogdotcom,
  epic: siEpicgames,
  itch: siItchdotio,
  ea: siEa,
  ubisoft: siUbisoft,
  battlenet: siBattledotnet,
  xbox: Gamepad2,
  amazon: ShoppingBag,
  manual: FolderOpen,
  depot: Server,
  plugin: Puzzle,
};

// The numbered PlayStation logos are wordmarks that shrink to a line at icon
// size, so every PlayStation uses the symbol; the name is always shown beside it.
const PLATFORM_MARKS: Partial<Record<Platform, Mark>> = {
  pc: Monitor,
  ps1: siPlaystation,
  ps2: siPlaystation,
  ps3: siPlaystation,
  ps4: siPlaystation,
  ps5: siPlaystation,
  psp: siPlaystation,
  genesis: siSega,
  saturn: siSega,
  dreamcast: siSega,
};

export const RUNNER_MARKS = { wine: siWine, protondb: siProtondb } as const;

function isSimpleIcon(mark: Mark): mark is SimpleIcon {
  return typeof mark === "object" && "path" in mark;
}

type MarkProps = { mark: Mark; size?: number; className?: string };

/** Draws a brand mark in the current text colour, so it follows the tokens. */
export function BrandMark({ mark, size = 16, className }: MarkProps) {
  if (!isSimpleIcon(mark)) {
    const Icon = mark;
    return <Icon aria-hidden size={size} className={className} />;
  }
  return (
    <svg
      aria-hidden
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="currentColor"
      className={className}
    >
      <path d={mark.path} />
    </svg>
  );
}

export function StoreIcon({
  store,
  size,
  className,
}: {
  store: Store;
  size?: number;
  className?: string;
}) {
  return <BrandMark mark={STORE_MARKS[store]} size={size} className={className} />;
}

export function PlatformIcon({
  platform,
  size,
  className,
}: {
  platform: Platform;
  size?: number;
  className?: string;
}) {
  return (
    <BrandMark mark={PLATFORM_MARKS[platform] ?? Gamepad2} size={size} className={className} />
  );
}
