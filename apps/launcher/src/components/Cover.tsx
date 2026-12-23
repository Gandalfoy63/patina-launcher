import type { GameSummary } from "@patina/bindings/GameSummary";
import { cx } from "@patina/ui";
import { useEffect, useState } from "react";
import { untilDrawable } from "../lib/artMemory";
import { fileUrl } from "../lib/ipc";

/** 2:3 cover art, or the title on a plain tile when there is none. Fills its container width unless given one. */
type CoverProps = {
  game: GameSummary;
  /** Thumbnail size: the fallback shows no title, which would not fit. */
  isThumbnail?: boolean;
  /** For virtualized lists, whose rows only exist near the view: loads at once. */
  isEager?: boolean;
  className?: string;
};

export function Cover({ game, isThumbnail = false, isEager = false, className }: CoverProps) {
  const [hasFailed, setHasFailed] = useState(false);
  const ready = useReadyCover(game.id, fileUrl(game.cover_path));
  const source = hasFailed ? null : ready;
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
          loading={isEager ? "eager" : "lazy"}
          // A thumbnail is quick to decode, and arrives with its row.
          decoding={isThumbnail && isEager ? "sync" : "async"}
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

/** The game's cover, or the one it had until now while a new one (a sharper one, say) is made ready. */
function useReadyCover(gameId: string, wanted: string | null): string | null {
  const [shown, setShown] = useState({ gameId, src: wanted });
  const isSwap = shown.gameId === gameId && shown.src !== null && wanted !== null;
  const isWaiting = isSwap && shown.src !== wanted;
  useEffect(() => {
    if (!isWaiting) {
      setShown((last) =>
        last.gameId === gameId && last.src === wanted ? last : { gameId, src: wanted },
      );
      return;
    }
    let isCurrent = true;
    const image = new Image();
    const show = () => {
      if (isCurrent) setShown({ gameId, src: wanted });
    };
    image.onload = () => void untilDrawable(image).then(show);
    // A cover that cannot be read is dealt with where it is shown.
    image.onerror = show;
    image.src = wanted;
    return () => {
      isCurrent = false;
    };
  }, [isWaiting, gameId, wanted]);
  return isWaiting ? shown.src : wanted;
}
