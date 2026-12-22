import type { GameSummary } from "@patina/bindings/GameSummary";
import { Badge, EmptyState, Skeleton } from "@patina/ui";
import { CircleCheck, Download, Library } from "lucide-react";
import { useMemo } from "react";
import { useParams } from "react-router";
import { PlatformIcon } from "../components/BrandIcon";
import { QueryError } from "../components/ErrorMessage";
import { GameCard } from "../components/GameCard";
import { useI18n } from "../i18n/I18nProvider";
import { platformLabel } from "../lib/labels";
import { useGames } from "../lib/queries";

const SKELETON_CARDS = 6;

/** Whether the game is ready, owned, or can be fetched from the Depot. */
function Standing({ game }: { game: GameSummary }) {
  const { t } = useI18n();
  if (game.is_installed) {
    return (
      <Badge tone="success" icon={CircleCheck}>
        {t("series-installed")}
      </Badge>
    );
  }
  if (game.stores.includes("depot")) {
    return (
      <Badge tone="info" icon={Download}>
        {t("series-on-depot")}
      </Badge>
    );
  }
  return <Badge icon={Library}>{t("series-owned")}</Badge>;
}

/** Every game of a series in the library, oldest first, across platforms. */
export function SeriesPage() {
  const { t } = useI18n();
  const { name = "" } = useParams();
  const games = useGames();
  const members = useMemo(
    () =>
      (games.data ?? [])
        .filter((game) => game.series.some((series) => series === name))
        .sort(
          (left, right) =>
            (left.release_year ?? Number.MAX_SAFE_INTEGER) -
              (right.release_year ?? Number.MAX_SAFE_INTEGER) ||
            left.sort_title.localeCompare(right.sort_title),
        ),
    [games.data, name],
  );
  const platforms = [...new Set(members.map((game) => game.platform))];

  return (
    <div className="flex flex-col gap-6 px-8 py-6">
      <header className="flex flex-col gap-2">
        <h1 className="font-semibold text-fg text-xl">{name}</h1>
        {games.isSuccess && members.length > 0 && (
          <p className="flex flex-wrap items-center gap-3 text-fg-muted text-sm">
            <span className="tabular-nums">{t("series-count", { count: members.length })}</span>
            {platforms.map((platform) => (
              <span key={platform} className="flex items-center gap-1">
                <PlatformIcon platform={platform} size={14} />
                {platformLabel(t, platform)}
              </span>
            ))}
          </p>
        )}
      </header>
      {games.isPending && (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(176px,1fr))] gap-4">
          {Array.from({ length: SKELETON_CARDS }, (_, index) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: placeholders have no identity
            <Skeleton key={index} className="aspect-[2/3]" />
          ))}
        </div>
      )}
      {games.isError && <QueryError error={games.error} onRetry={() => void games.refetch()} />}
      {games.isSuccess && members.length === 0 && (
        <EmptyState
          icon={Library}
          title={t("series-empty-title")}
          description={t("series-empty-description")}
        />
      )}
      {members.length > 0 && (
        <ol className="grid grid-cols-[repeat(auto-fill,minmax(176px,1fr))] gap-4">
          {members.map((game) => (
            <li key={game.id} className="flex flex-col gap-2">
              <GameCard game={game} />
              <div className="flex flex-wrap items-center gap-2">
                <Standing game={game} />
                {game.release_year !== null && (
                  <span className="text-fg-subtle text-sm tabular-nums">{game.release_year}</span>
                )}
              </div>
            </li>
          ))}
        </ol>
      )}
    </div>
  );
}
