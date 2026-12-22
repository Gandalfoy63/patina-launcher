import type { GameDetail } from "@patina/bindings/GameDetail";
import { Badge } from "@patina/ui";
import { Globe, Monitor, Network, Sofa, Users } from "lucide-react";
import { Link } from "react-router";
import { useI18n } from "../i18n/I18nProvider";

/** How a game is played together, its series and its other releases. */
export function GamePlayTogether({ game }: { game: GameDetail }) {
  const { t } = useI18n();
  const modes = game.summary.multiplayer;
  const { series } = game.summary;
  if (!modes && series.length === 0 && game.related.length === 0) return null;

  const badges = modes
    ? [
        modes.local_coop && { key: "local_coop", icon: Sofa },
        modes.local_versus && { key: "local_versus", icon: Sofa },
        modes.split_screen && { key: "split_screen", icon: Monitor },
        modes.online_coop && { key: "online_coop", icon: Globe },
        modes.online && !modes.online_coop && { key: "online", icon: Globe },
        modes.lan && { key: "lan", icon: Network },
        modes.crossplay && { key: "crossplay", icon: Users },
      ].filter((badge) => badge !== false)
    : [];

  return (
    <section aria-labelledby="play-together-heading" className="flex flex-col gap-4">
      <h2 id="play-together-heading" className="font-semibold text-fg text-lg">
        {t("section-multiplayer")}
      </h2>
      {modes && (
        <div className="flex flex-col gap-2">
          {badges.length === 0 ? (
            <p className="text-fg-muted">{t("play-mode-solo")}</p>
          ) : (
            <ul className="flex flex-wrap gap-2" aria-label={t("play-modes")}>
              {badges.map(({ key, icon }) => (
                <li key={key}>
                  <Badge icon={icon}>{t(`play-badge-${key}`)}</Badge>
                </li>
              ))}
            </ul>
          )}
          {(modes.max_local_players !== null || modes.max_online_players !== null) && (
            <p className="text-fg-muted text-sm tabular-nums">
              {[
                modes.max_local_players !== null &&
                  t("play-local-players", { count: modes.max_local_players }),
                modes.max_online_players !== null &&
                  t("play-online-players", { count: modes.max_online_players }),
              ]
                .filter(Boolean)
                .join(" · ")}
            </p>
          )}
        </div>
      )}
      {series.length > 0 && (
        <div className="flex flex-col gap-2">
          <h3 className="font-semibold text-fg text-sm">{t("game-series")}</h3>
          <ul className="flex flex-wrap gap-x-4 gap-y-1">
            {series.map((name) => (
              <li key={name}>
                <Link
                  to={`/library?series=${encodeURIComponent(name)}`}
                  className="text-accent hover:underline"
                >
                  {name}
                </Link>
              </li>
            ))}
          </ul>
        </div>
      )}
      {game.related.length > 0 && (
        <div className="flex flex-col gap-2">
          <h3 className="font-semibold text-fg text-sm">{t("game-other-releases")}</h3>
          <ul className="flex flex-col gap-1">
            {game.related.map(({ game: other, library_id }) => (
              <li key={`${other.kind}:${other.title}`} className="flex items-center gap-2">
                <Badge>{t(`related-${other.kind}`)}</Badge>
                {library_id ? (
                  <Link to={`/game/${library_id}`} className="text-accent hover:underline">
                    {other.title}
                  </Link>
                ) : (
                  <span className="text-fg-muted">{other.title}</span>
                )}
                {library_id && <span className="text-fg-subtle text-sm">{t("related-owned")}</span>}
              </li>
            ))}
          </ul>
        </div>
      )}
    </section>
  );
}
