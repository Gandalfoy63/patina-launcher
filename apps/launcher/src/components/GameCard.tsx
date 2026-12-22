import type { GameSummary } from "@patina/bindings/GameSummary";
import { Clock, ShieldCheck, User, Users } from "lucide-react";
import { Link } from "react-router";
import { type Translate, useI18n } from "../i18n/I18nProvider";
import { useBigPicture } from "../lib/bigPicture";
import { formatPlaytime, formatRelativeTime } from "../lib/format";
import { useBootstrap } from "../lib/queries";
import { Cover } from "./Cover";

export function GameCard({ game }: { game: GameSummary }) {
  const { locale, t } = useI18n();
  const isBigPicture = useBigPicture().data?.is_on ?? false;
  const settings = useBootstrap().data?.settings;
  if (isBigPicture) {
    // Covers only, like a console: a small pill on the cover's bottom shows
    // what Settings, Big Picture chose, while the card is hovered or focused.
    const facts = [
      settings?.big_picture_card_playtime !== false && {
        key: "time",
        icon: Clock,
        text: cardCaption(game, locale, t),
      },
      settings?.big_picture_card_age !== false &&
        game.age_rating !== null && {
          key: "age",
          icon: ShieldCheck,
          text: t("card-age", { age: game.age_rating }),
        },
      settings?.big_picture_card_players !== false &&
        game.multiplayer !== null && {
          key: "players",
          icon: isCoop(game) ? Users : User,
          text: isCoop(game) ? t("card-coop") : t("card-solo"),
        },
    ].filter((fact) => fact !== false);
    return (
      <Link
        to={`/game/${game.id}`}
        aria-label={[game.title, ...facts.map((fact) => fact.text)].join(", ")}
        className="group relative block rounded-md outline-none focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 focus-visible:ring-offset-canvas"
      >
        <Cover
          game={game}
          className="transition-opacity duration-(--duration-slow) ease-standard"
        />
        {facts.length > 0 && (
          <div
            aria-hidden
            className="pointer-events-none absolute inset-x-0 bottom-2 flex justify-center opacity-0 transition-opacity duration-[var(--duration-fast)] ease-standard group-hover:opacity-100 group-focus-visible:opacity-100 motion-reduce:transition-none"
          >
            <span className="flex max-w-[calc(100%-1rem)] items-center gap-2 truncate rounded-full bg-scrim px-2.5 py-1 text-fg text-xs tabular-nums">
              {facts.map(({ key, icon: Icon, text }) => (
                <span key={key} className="flex shrink-0 items-center gap-1">
                  <Icon aria-hidden size={12} className="text-fg-muted" />
                  {text}
                </span>
              ))}
            </span>
          </div>
        )}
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
        className="transition-[border-color,opacity] duration-(--duration-base) ease-standard group-hover:border-border-strong"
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

function isCoop(game: GameSummary): boolean {
  const modes = game.multiplayer;
  return modes !== null && (modes.local_coop || modes.online_coop);
}
