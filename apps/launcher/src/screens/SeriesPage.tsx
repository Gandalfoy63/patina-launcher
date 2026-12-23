import type { GameSummary } from "@patina/bindings/GameSummary";
import { Badge, Button, EmptyState, Skeleton } from "@patina/ui";
import { useQuery } from "@tanstack/react-query";
import { CircleCheck, Download, ExternalLink, Library } from "lucide-react";
import { useMemo } from "react";
import { useParams } from "react-router";
import { PlatformIcon } from "../components/BrandIcon";
import { QueryError } from "../components/ErrorMessage";
import { GameCard, useCardLook } from "../components/GameCard";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { platformLabel } from "../lib/labels";
import { keys, useGames } from "../lib/queries";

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

/** Titles compared without case, punctuation or spacing. */
function titleKey(title: string): string {
  return title.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "");
}

/** The series' games IGDB knows that are not in the library. */
function ElsewhereInSeries({ name, owned }: { name: string; owned: GameSummary[] }) {
  const { t } = useI18n();
  const catalog = useQuery({
    queryKey: keys.seriesGames(name),
    queryFn: () => api.getSeriesGames(name),
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  });
  const ownedKeys = useMemo(() => new Set(owned.map((game) => titleKey(game.title))), [owned]);
  if (catalog.isPending) return <Skeleton className="h-24 max-w-3xl" />;
  if (catalog.isLoadingError) {
    return <QueryError error={catalog.error} onRetry={() => void catalog.refetch()} />;
  }
  if (catalog.data.status === "not_configured") {
    return <p className="max-w-xl text-fg-muted text-sm">{t("series-store-not-configured")}</p>;
  }
  if (catalog.data.status === "unavailable") {
    return <p className="max-w-xl text-fg-muted text-sm">{t("series-store-unavailable")}</p>;
  }
  const missing = catalog.data.games.filter((game) => !ownedKeys.has(titleKey(game.title)));
  if (missing.length === 0) return null;
  return (
    <section aria-labelledby="series-elsewhere" className="flex max-w-3xl flex-col gap-3">
      <h2 id="series-elsewhere" className="font-semibold text-fg">
        {t("series-store-title")}
      </h2>
      <p className="text-fg-muted text-sm">{t("series-store-source")}</p>
      <ol className="flex flex-col gap-2">
        {missing.map((game) => (
          <li
            key={game.igdb_id}
            className="flex flex-wrap items-center gap-3 rounded-md border border-border px-3 py-2"
          >
            <span className="font-semibold text-fg">{game.title}</span>
            {game.release_year !== null && (
              <span className="text-fg-subtle text-sm tabular-nums">{game.release_year}</span>
            )}
            <span className="flex flex-wrap items-center gap-2 text-fg-muted text-sm">
              {game.platforms.map((platform) => (
                <span key={platform} className="flex items-center gap-1">
                  <PlatformIcon platform={platform} size={14} />
                  {platformLabel(t, platform)}
                </span>
              ))}
            </span>
            {game.page_url && (
              <Button
                variant="ghost"
                size="sm"
                icon={ExternalLink}
                className="ml-auto"
                onClick={() => game.page_url && void api.openLink(game.page_url)}
              >
                {t("series-store-open")}
              </Button>
            )}
          </li>
        ))}
      </ol>
    </section>
  );
}

/** Every game of a series in the library, oldest first, across platforms. */
export function SeriesPage() {
  const { t } = useI18n();
  const { name = "" } = useParams();
  const games = useGames();
  const look = useCardLook();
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
        {games.isPending && <Skeleton className="h-5 w-48" />}
        {games.data !== undefined && members.length > 0 && (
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
            <div key={index} className="flex flex-col gap-2">
              <Skeleton className="aspect-[2/3]" />
              <Skeleton className="mt-2 h-4 w-3/4" />
              <Skeleton className="h-6 w-1/2" />
            </div>
          ))}
        </div>
      )}
      {games.isLoadingError && (
        <QueryError error={games.error} onRetry={() => void games.refetch()} />
      )}
      {games.data !== undefined && members.length === 0 && (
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
              <GameCard game={game} look={look} />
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
      {name && games.data !== undefined && <ElsewhereInSeries name={name} owned={members} />}
    </div>
  );
}
