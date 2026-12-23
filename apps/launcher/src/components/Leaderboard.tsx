import type { Leaderboard as Board } from "@patina/bindings/Leaderboard";
import type { LeaderboardMetric } from "@patina/bindings/LeaderboardMetric";
import type { LeaderboardPeriod } from "@patina/bindings/LeaderboardPeriod";
import { cx, Select, Skeleton } from "@patina/ui";
import { useQuery } from "@tanstack/react-query";
import { Trophy } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router";
import { useI18n } from "../i18n/I18nProvider";
import { formatPlaytime } from "../lib/format";
import { QueryError } from "./ErrorMessage";

const METRICS: LeaderboardMetric[] = ["playtime", "achievements", "retro_points"];
const PERIODS: LeaderboardPeriod[] = ["week", "month", "all"];
const SKELETON_ROWS = 3;
/** Ranks with a trophy: first, second, third. */
const PODIUM = 3;

/** A ranked board with metric and period pickers; `load` reads it from the Depot. */
export function Leaderboard({
  queryKey,
  load,
}: {
  queryKey: readonly unknown[];
  load: (metric: LeaderboardMetric, period: LeaderboardPeriod) => Promise<Board>;
}) {
  const { locale, t } = useI18n();
  const [metric, setMetric] = useState<LeaderboardMetric>("playtime");
  const [period, setPeriod] = useState<LeaderboardPeriod>("week");
  const board = useQuery({
    queryKey: [...queryKey, metric, period],
    queryFn: () => load(metric, period),
  });
  const format = (value: number) =>
    metric === "playtime" ? formatPlaytime(locale, value) : value.toLocaleString(locale);
  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap gap-2">
        <Select
          aria-label={t("leaderboard-metric")}
          value={metric}
          onChange={(value) => setMetric(value as LeaderboardMetric)}
          options={METRICS.map((id) => ({ value: id, label: t(`leaderboard-metric-${id}`) }))}
        />
        <Select
          aria-label={t("leaderboard-period")}
          value={period}
          onChange={(value) => setPeriod(value as LeaderboardPeriod)}
          options={PERIODS.map((id) => ({ value: id, label: t(`leaderboard-period-${id}`) }))}
        />
      </div>
      {board.isPending && (
        <div className="flex flex-col gap-1" aria-busy="true">
          {Array.from({ length: SKELETON_ROWS }, (_, index) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
            <Skeleton key={index} className="h-9" />
          ))}
        </div>
      )}
      {board.isLoadingError && (
        <QueryError error={board.error} onRetry={() => void board.refetch()} />
      )}
      {board.data && board.data.entries.length === 0 && (
        <p className="fade-in text-fg-muted">{t("leaderboard-empty")}</p>
      )}
      {board.data && board.data.entries.length > 0 && (
        // Keyed by the board shown, so another metric or period deals its rows
        // again; a refetch of the same board keeps them still.
        <ol
          key={`${metric}-${period}`}
          className="list-in flex flex-col gap-1"
          aria-label={t("leaderboard-title")}
        >
          {board.data.entries.map((entry) => (
            <li
              key={entry.person.id}
              className="flex items-center gap-3 rounded-md px-3 py-2 hover:bg-surface-hover"
            >
              <span
                className={cx(
                  "flex w-8 items-center gap-1 tabular-nums",
                  entry.rank <= PODIUM ? "font-semibold text-fg" : "text-fg-muted",
                )}
              >
                {entry.rank <= PODIUM && <Trophy aria-hidden size={14} className="text-accent" />}
                {entry.rank}
              </span>
              <Link
                to={`/people/${entry.person.id}`}
                className="min-w-0 flex-1 truncate rounded-sm text-fg outline-none hover:underline focus-visible:ring-2 focus-visible:ring-focus"
              >
                {entry.person.display_name}
              </Link>
              <span className="text-fg-muted tabular-nums">{format(Number(entry.value))}</span>
            </li>
          ))}
        </ol>
      )}
      <p className="text-fg-subtle text-sm">{t("leaderboard-help")}</p>
    </div>
  );
}
