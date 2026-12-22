import type { GameSummary } from "@patina/bindings/GameSummary";
import { Link } from "react-router";
import { type Translate, useI18n } from "../i18n/I18nProvider";
import { useBigPicture } from "../lib/bigPicture";
import { formatPlaytime, formatRelativeTime } from "../lib/format";
import { Cover } from "./Cover";

export function GameCard({ game }: { game: GameSummary }) {
  const { locale, t } = useI18n();
  const isBigPicture = useBigPicture().data?.is_on ?? false;
  if (isBigPicture) {
    // Covers only, like a console: the name and playtime show in a small
    // block over the cover's bottom while the card is hovered or focused.
    return (
      <Link
        to={`/game/${game.id}`}
        aria-label={`${game.title}, ${cardCaption(game, locale, t)}`}
        className="group relative block rounded-md outline-none focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 focus-visible:ring-offset-canvas"
      >
        <Cover game={game} />
        <div
          aria-hidden
          className="pointer-events-none absolute inset-x-0 bottom-0 rounded-b-md bg-scrim px-3 py-2 opacity-0 transition-opacity duration-[var(--duration-fast)] ease-standard group-hover:opacity-100 group-focus-visible:opacity-100 motion-reduce:transition-none"
        >
          <p className="truncate font-semibold text-fg text-sm">{game.title}</p>
          <p className="truncate text-fg-muted text-xs tabular-nums">
            {cardCaption(game, locale, t)}
          </p>
        </div>
      </Link>
    );
  }
  return (
    <Link
      to={`/game/${game.id}`}
      className="group block rounded-md outline-none focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 focus-visible:ring-offset-canvas"
    >
      <Cover
        game={game}
        className="transition-colors duration-[var(--duration-fast)] ease-standard group-hover:border-border-strong"
      />
      <div className="mt-2 min-w-0">
        <p className="truncate text-fg">{game.title}</p>
        <p className="truncate text-fg-subtle text-xs tabular-nums">
          {cardCaption(game, locale, t)}
        </p>
      </div>
    </Link>
  );
}

function cardCaption(game: GameSummary, locale: string, t: Translate): string {
  if (!game.is_installed) return t("game-not-installed");
  if (game.playtime_minutes > 0) return formatPlaytime(locale, game.playtime_minutes);
  if (game.last_played !== null) return formatRelativeTime(locale, game.last_played);
  return t("game-never-played");
}
