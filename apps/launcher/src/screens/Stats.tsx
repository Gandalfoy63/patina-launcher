import type { LibraryStats } from "@patina/bindings/LibraryStats";
import { buttonClasses, EmptyState, Skeleton } from "@patina/ui";
import { useQuery } from "@tanstack/react-query";
import {
  Ban,
  BarChart3,
  CalendarRange,
  CircleCheck,
  Flame,
  Gamepad2,
  Hourglass,
  Inbox,
  type LucideIcon,
  Play,
  Trophy,
} from "lucide-react";
import { Link } from "react-router";
import { PlatformIcon } from "../components/BrandIcon";
import { MonthlyChart, RankedBars } from "../components/Charts";
import { QueryError } from "../components/ErrorMessage";
import { MyProgression } from "../components/Progression";
import { useI18n } from "../i18n/I18nProvider";
import { formatPlaytime } from "../lib/format";
import { api, fileUrl } from "../lib/ipc";
import { platformLabel } from "../lib/labels";
import { keys } from "../lib/queries";

const SKELETON_TILES = 4;

export function Stats() {
  const { t } = useI18n();
  const stats = useQuery({ queryKey: keys.stats, queryFn: api.getLibraryStats });

  return (
    <div className="flex flex-col gap-6 p-8">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <h1 className="font-semibold text-2xl text-fg">{t("stats-title")}</h1>
        <Link to="/recap" className={buttonClasses("secondary")}>
          <CalendarRange aria-hidden size={16} />
          {t("action-open-recap")}
        </Link>
      </div>
      {stats.isPending ? (
        <div className="flex flex-col gap-6" aria-busy="true">
          {/* The heights of the tiles and of the monthly chart they stand for. */}
          <div className="grid grid-cols-2 gap-4 lg:grid-cols-4">
            {Array.from({ length: SKELETON_TILES }, (_, index) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
              <Skeleton key={index} className="h-23.5" />
            ))}
          </div>
          <Skeleton className="h-65.5" />
        </div>
      ) : stats.isError ? (
        <QueryError error={stats.error} onRetry={() => void stats.refetch()} />
      ) : stats.data.game_count === 0 ? (
        <EmptyState
          className="mt-16"
          icon={BarChart3}
          title={t("stats-empty-title")}
          description={t("stats-empty-description")}
        />
      ) : (
        <StatsView stats={stats.data} />
      )}
      {stats.data && stats.data.game_count > 0 && <MyProgression />}
    </div>
  );
}

/** Sections of the page itself, not one block, so each rises in on its own. */
function StatsView({ stats }: { stats: LibraryStats }) {
  const { locale, t } = useI18n();
  const { completion } = stats;
  return (
    <>
      <div className="grid grid-cols-2 gap-4 lg:grid-cols-4">
        <StatTile
          icon={Hourglass}
          label={t("stats-total-playtime")}
          value={formatPlaytime(locale, stats.total_minutes)}
        />
        <StatTile
          icon={Gamepad2}
          label={t("stats-games-played")}
          value={t("stats-of-total", { count: stats.played_count, total: stats.game_count })}
        />
        <StatTile
          icon={Flame}
          label={t("stats-current-streak")}
          value={t("days", { count: stats.current_streak_days })}
        />
        <StatTile
          icon={Trophy}
          label={t("stats-longest-streak")}
          value={t("days", { count: stats.longest_streak_days })}
        />
      </div>

      <MonthlyChart
        title={t("stats-history")}
        months={stats.history}
        emptyText={t("stats-history-empty")}
      />

      <div className="grid gap-6 xl:grid-cols-3">
        <RankedBars
          title={t("stats-top-games")}
          emptyText={t("stats-none-played")}
          rows={stats.top_games.map((game) => ({
            key: game.game_id,
            label: game.title,
            value: game.minutes,
            display: formatPlaytime(locale, game.minutes),
            icon: <Thumbnail path={game.cover_path} />,
          }))}
        />
        <RankedBars
          title={t("stats-platforms")}
          emptyText={t("stats-none-played")}
          rows={stats.by_platform
            .filter((entry) => entry.minutes > 0)
            .map((entry) => ({
              key: entry.platform,
              label: platformLabel(t, entry.platform),
              value: entry.minutes,
              display: formatPlaytime(locale, entry.minutes),
              icon: <PlatformIcon platform={entry.platform} size={14} />,
            }))}
        />
        <RankedBars
          title={t("stats-genres")}
          emptyText={t("stats-no-genres")}
          rows={stats.by_genre.map((entry) => ({
            key: entry.genre,
            label: entry.genre,
            value: entry.minutes,
            display: formatPlaytime(locale, entry.minutes),
          }))}
        />
      </div>

      <section aria-labelledby="completion-heading" className="flex flex-col gap-3">
        <div className="flex items-baseline justify-between gap-4">
          <h2 id="completion-heading" className="font-semibold text-fg text-lg">
            {t("stats-completion")}
          </h2>
          <Link
            to="/library"
            className="rounded-sm text-fg-muted text-sm hover:text-fg focus-visible:outline-2 focus-visible:outline-focus"
          >
            {t("stats-completion-help")}
          </Link>
        </div>
        <div className="grid grid-cols-2 gap-4 lg:grid-cols-4">
          <StatTile
            icon={Inbox}
            label={t("completion-backlog")}
            value={String(completion.backlog)}
          />
          <StatTile
            icon={Play}
            label={t("completion-playing")}
            value={String(completion.playing)}
          />
          <StatTile
            icon={CircleCheck}
            label={t("completion-beaten")}
            value={String(completion.beaten)}
          />
          <StatTile
            icon={Ban}
            label={t("completion-abandoned")}
            value={String(completion.abandoned)}
          />
        </div>
      </section>
    </>
  );
}

function StatTile({
  icon: Icon,
  label,
  value,
}: {
  icon: LucideIcon;
  label: string;
  value: string;
}) {
  return (
    <div className="flex flex-col gap-1 rounded-lg border border-border bg-surface/85 p-4">
      <span className="flex items-center gap-2 text-fg-muted text-sm">
        <Icon aria-hidden size={16} />
        {label}
      </span>
      {/* Keyed by the value: one that changes while the page is open fades over. */}
      <span key={value} className="fade-in font-semibold text-2xl text-fg tabular-nums">
        {value}
      </span>
    </div>
  );
}

function Thumbnail({ path }: { path: string | null }) {
  const source = fileUrl(path);
  return (
    <span className="block aspect-[2/3] w-5 shrink-0 overflow-hidden rounded-sm bg-surface-raised">
      {source && <img src={source} alt="" loading="lazy" className="h-full w-full object-cover" />}
    </span>
  );
}
