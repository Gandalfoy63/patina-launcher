import type { GameSummary } from "@patina/bindings/GameSummary";
import { cx } from "@patina/ui";
import { useState } from "react";
import { fileUrl } from "../lib/ipc";

/** 2:3 cover art, or the title on a plain tile when there is none. Fills its container width unless given one. */
type CoverProps = {
  game: GameSummary;
  /** Thumbnail size: the fallback shows no title, which would not fit. */
  isThumbnail?: boolean;
  className?: string;
};

export function Cover({ game, isThumbnail = false, className }: CoverProps) {
  const [hasFailed, setHasFailed] = useState(false);
  const source = hasFailed ? null : fileUrl(game.cover_path);
  return (
    <div
      className={cx(
        "relative aspect-[2/3] overflow-hidden rounded-md border border-border bg-surface-raised",
        !game.is_installed && "opacity-60",
        className,
      )}
    >
      {source ? (
        <img
          src={source}
          alt=""
          loading="lazy"
          decoding="async"
          draggable={false}
          onError={() => setHasFailed(true)}
          className="h-full w-full object-cover"
        />
      ) : isThumbnail ? null : (
        <div className="flex h-full items-end p-3">
          <span className="line-clamp-4 font-semibold text-fg-muted text-lg">{game.title}</span>
        </div>
      )}
    </div>
  );
}
