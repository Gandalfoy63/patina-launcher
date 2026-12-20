import type { GameSummary } from "@patina/bindings/GameSummary";
import { Skeleton } from "@patina/ui";
import { Link } from "react-router";
import { useT } from "../i18n/I18nProvider";
import { GameCard } from "./GameCard";

const ROW_CARD_WIDTH = "w-40";
const SKELETON_COUNT = 6;

type GameRowProps = { title: string; games: GameSummary[]; seeAllHref?: string };

/** A titled horizontal row of covers, scrolled by wheel, keyboard and controller. */
export function GameRow({ title, games, seeAllHref }: GameRowProps) {
  const t = useT();
  if (games.length === 0) return null;
  return (
    <section aria-label={title} className="min-w-0">
      <div className="mb-3 flex items-baseline justify-between gap-4">
        <h2 className="font-semibold text-fg text-lg">{title}</h2>
        {seeAllHref && (
          <Link
            to={seeAllHref}
            className="rounded-sm text-fg-muted text-sm hover:text-fg focus-visible:outline-2 focus-visible:outline-focus"
          >
            {t("action-see-all")}
          </Link>
        )}
      </div>
      <ul className="-mx-1 flex gap-4 overflow-x-auto px-1 pb-2 [scrollbar-width:thin]">
        {games.map((game) => (
          <li key={game.id} className={`${ROW_CARD_WIDTH} shrink-0`}>
            <GameCard game={game} />
          </li>
        ))}
      </ul>
    </section>
  );
}

export function GameRowSkeleton() {
  return (
    <div className="min-w-0">
      <Skeleton className="mb-3 h-6 w-48" />
      <div className="flex gap-4 overflow-hidden">
        {Array.from({ length: SKELETON_COUNT }, (_, index) => (
          // Placeholders have no identity; the index is stable.
          // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
          <div key={index} className={`${ROW_CARD_WIDTH} shrink-0`}>
            <Skeleton className="aspect-[2/3] w-full" />
            <Skeleton className="mt-2 h-4 w-3/4" />
          </div>
        ))}
      </div>
    </div>
  );
}
