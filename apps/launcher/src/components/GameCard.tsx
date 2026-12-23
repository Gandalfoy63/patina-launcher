import type { GameSummary } from "@patina/bindings/GameSummary";
import { Clock, ShieldCheck, User, Users } from "lucide-react";
import { memo, useMemo } from "react";
import { Link } from "react-router";
import { type Translate, useI18n } from "../i18n/I18nProvider";
import { useBigPicture } from "../lib/bigPicture";
import { formatPlaytime, formatRelativeTime } from "../lib/format";
import { useBootstrap, usePrefetchGame } from "../lib/queries";
import { Cover } from "./Cover";

export type CardLook = {
  isBigPicture: boolean;
  /** What a Big Picture card says about its game. */
  showsPlaytime: boolean;
  showsAge: boolean;
  showsPlayers: boolean;
};

/** Read once by the list and passed to its cards, so a card only renders for its own game. */
export function useCardLook(): CardLook {
  const isBigPicture = useBigPicture().data?.is_on ?? false;
  const settings = useBootstrap().data?.settings;
  const showsPlaytime = settings?.big_picture_card_playtime !== false;
  const showsAge = settings?.big_picture_card_age !== false;
  const showsPlayers = settings?.big_picture_card_players !== false;
  return useMemo(
    () => ({ isBigPicture, showsPlaytime, showsAge, showsPlayers }),
    [isBigPicture, showsPlaytime, showsAge, showsPlayers],
  );
}

type GameCardProps = {
  game: GameSummary;
  look: CardLook;
  /** In a virtualized grid: the cover loads with its row. */
  isEager?: boolean;
};

export const GameCard = memo(function GameCard({ game, look, isEager }: GameCardProps) {
  const { locale, t } = useI18n();
  const prefetch = usePrefetchGame();
  const read = () => prefetch(game);
  if (look.isBigPicture) {
    // Covers only, like a console: a small pill on the cover's bottom shows
    // what Settings, Big Picture chose, while the card is hovered or focused.
    const facts = [
      look.showsPlaytime && {
        key: "time",
        icon: Clock,
        text: cardCaption(game, locale, t),
      },
      look.showsAge &&
        game.age_rating !== null && {
          key: "age",
          icon: ShieldCheck,
          text: t("card-age", { age: game.age_rating }),
        },
      look.showsPlayers &&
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
        onPointerEnter={read}
        onFocus={read}
        className="group relative block rounded-md outline-none focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 focus-visible:ring-offset-canvas"
      >
        <Cover
          game={game}
          isEager={isEager}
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
                  <Icon aria-hidden size="0.75rem" className="text-fg-muted" />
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
      onPointerEnter={read}
      onFocus={read}
      className="group block rounded-md outline-none focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 focus-visible:ring-offset-canvas"
    >
      <Cover
        game={game}
        isEager={isEager}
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
});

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
