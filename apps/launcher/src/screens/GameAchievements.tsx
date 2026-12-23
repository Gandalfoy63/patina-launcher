import type { Achievement } from "@patina/bindings/Achievement";
import type { AchievementList } from "@patina/bindings/AchievementList";
import type { Milestone } from "@patina/bindings/Milestone";
import type { MilestoneKind } from "@patina/bindings/MilestoneKind";
import { Badge, Button, Checkbox, cx, Progress, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  CircleAlert,
  Clock,
  Flag,
  Hourglass,
  KeyRound,
  Lock,
  type LucideIcon,
  Play,
  RefreshCw,
  Trophy,
} from "lucide-react";
import { Link } from "react-router";
import { describeError, QueryError } from "../components/ErrorMessage";
import { useBecameTrue } from "../components/gameMotion";
import { useI18n } from "../i18n/I18nProvider";
import { formatDate } from "../lib/format";
import { api, fileUrl } from "../lib/ipc";
import { keys } from "../lib/queries";

const METADATA_SETTINGS_PATH = "/settings?tab=metadata";
/** Steam lists change rarely; the backend keeps them six hours. */
const ACHIEVEMENTS_STALE_MS = 10 * 60 * 1000;

const MILESTONE_ICONS: Record<MilestoneKind, LucideIcon> = {
  first_launch: Play,
  one_hour: Clock,
  ten_hours: Hourglass,
  beaten: Flag,
};

/** Patina milestones, then the Steam or RetroAchievements list when there is one. */
export function GameAchievements({ gameId }: { gameId: string }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const overview = useQuery({
    queryKey: keys.gameAchievements(gameId),
    queryFn: () => api.getAchievements(gameId, false),
    staleTime: ACHIEVEMENTS_STALE_MS,
  });
  const refresh = useMutation({
    mutationFn: () => api.getAchievements(gameId, true),
    onSuccess: (data) => client.setQueryData(keys.gameAchievements(gameId), data),
  });

  if (overview.isPending) return <Skeleton className="h-48 w-full" />;
  if (overview.isLoadingError) {
    return <QueryError error={overview.error} onRetry={() => void overview.refetch()} />;
  }
  const { milestones, list, needs_key, fetch_error } = overview.data;

  return (
    <div className="flex flex-col gap-6">
      <ul
        className="grid grid-cols-2 gap-2 lg:grid-cols-4"
        aria-label={t("achievements-milestones")}
      >
        {milestones.map((milestone) => (
          <MilestoneTile key={milestone.kind} milestone={milestone} />
        ))}
      </ul>
      {needs_key && (
        <p className="flex flex-wrap items-center gap-2 text-fg-muted">
          <KeyRound size={16} aria-hidden />
          {t(
            needs_key === "retroachievements"
              ? "achievements-need-retro-key"
              : "achievements-need-steam-key",
          )}
          <Link
            to={METADATA_SETTINGS_PATH}
            className="text-accent underline-offset-2 hover:underline"
          >
            {t("action-open-metadata-settings")}
          </Link>
        </p>
      )}
      {fetch_error && (
        <p role="status" className="flex items-center gap-2 text-warning">
          <CircleAlert size={16} aria-hidden />
          {list ? t("achievements-stale") : describeError(t, fetch_error)}
        </p>
      )}
      {list && (
        <StoreList
          gameId={gameId}
          list={list}
          isRefreshing={refresh.isPending}
          onRefresh={() => refresh.mutate()}
        />
      )}
      {refresh.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, refresh.error)}
        </p>
      )}
    </div>
  );
}

function MilestoneTile({ milestone }: { milestone: Milestone }) {
  const { locale, t } = useI18n();
  const Icon = MILESTONE_ICONS[milestone.kind];
  const hasJustReached = useBecameTrue(milestone.is_reached);
  return (
    <li
      className={cx(
        "flex items-center gap-3 rounded-md border p-3 transition-colors duration-(--duration-slow) ease-standard",
        hasJustReached && "milestone-reached",
        milestone.is_reached ? "border-success bg-surface" : "border-border text-fg-muted",
      )}
    >
      <Icon size={20} aria-hidden className={milestone.is_reached ? "text-success" : undefined} />
      <div className="flex min-w-0 flex-col">
        <span className={milestone.is_reached ? "text-fg" : undefined}>
          {t(`milestone-${milestone.kind}`)}
        </span>
        <span className="text-xs tabular-nums">
          {milestone.is_reached
            ? milestone.reached_at !== null
              ? formatDate(locale, milestone.reached_at)
              : t("milestone-reached")
            : t("milestone-not-yet")}
        </span>
      </div>
    </li>
  );
}

function StoreList({
  gameId,
  list,
  isRefreshing,
  onRefresh,
}: {
  gameId: string;
  list: AchievementList;
  isRefreshing: boolean;
  onRefresh: () => void;
}) {
  const { t } = useI18n();
  const unlocked = list.achievements.filter((achievement) => achievement.unlocked_at !== null);
  const total = list.achievements.length;
  const isRetro = list.source === "retroachievements";
  const points = unlocked.reduce((sum, achievement) => sum + Number(achievement.points ?? 0), 0);
  return (
    <section aria-labelledby="store-achievements-heading" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h3
          id="store-achievements-heading"
          className="flex items-center gap-2 font-semibold text-fg tabular-nums"
        >
          <Trophy size={16} aria-hidden />
          <span key={unlocked.length} className="fade-in">
            {isRetro
              ? t("achievements-retro-count", { unlocked: unlocked.length, total, points })
              : t("achievements-steam-count", { unlocked: unlocked.length, total })}
          </span>
        </h3>
        <Button
          variant="ghost"
          size="sm"
          icon={RefreshCw}
          isLoading={isRefreshing}
          onClick={onRefresh}
        >
          {t("action-refresh")}
        </Button>
      </div>
      <Progress
        value={total === 0 ? 0 : unlocked.length / total}
        label={t("achievements-progress")}
      />
      {!list.is_tracked && <p className="text-fg-muted">{t("achievements-self-reported-hint")}</p>}
      <ul className="flex flex-col gap-2">
        {list.achievements.map((achievement) => (
          <AchievementRow
            key={achievement.api_name}
            gameId={gameId}
            achievement={achievement}
            canTick={!list.is_tracked}
          />
        ))}
      </ul>
    </section>
  );
}

function AchievementRow({
  gameId,
  achievement,
  canTick,
}: {
  gameId: string;
  achievement: Achievement;
  canTick: boolean;
}) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const tick = useMutation({
    mutationFn: (isUnlocked: boolean) =>
      api.setSelfReportedAchievement(gameId, achievement.api_name, isUnlocked),
    onSettled: () => client.invalidateQueries({ queryKey: keys.gameAchievements(gameId) }),
  });
  const isUnlocked = achievement.unlocked_at !== null;
  const hasJustUnlocked = useBecameTrue(isUnlocked);
  const isSecret = achievement.is_hidden && !isUnlocked;
  const lockedIcon = fileUrl(achievement.icon_locked_path);
  const icon = isUnlocked ? fileUrl(achievement.icon_path) : lockedIcon;
  const title = isSecret ? t("achievements-hidden") : achievement.title;
  return (
    <li
      className={cx(
        "flex items-center gap-3 rounded-md border border-border bg-surface p-3",
        hasJustUnlocked && "achievement-unlocked",
      )}
    >
      <span className="relative size-10 shrink-0 overflow-hidden rounded-sm">
        {/* The locked picture stays under the one that seats over it. */}
        {hasJustUnlocked && lockedIcon && (
          <img src={lockedIcon} alt="" className="absolute inset-0 size-10" draggable={false} />
        )}
        <span
          key={isUnlocked ? "unlocked" : "locked"}
          className="achievement-picture relative block size-10"
        >
          {icon ? (
            <img
              src={icon}
              alt=""
              // While it seats it starts outside its slot, where a lazy image would not load.
              loading={hasJustUnlocked ? "eager" : "lazy"}
              className="size-10"
              draggable={false}
            />
          ) : (
            <span className="flex size-10 items-center justify-center bg-surface-hover">
              {isUnlocked ? <Trophy size={16} aria-hidden /> : <Lock size={16} aria-hidden />}
            </span>
          )}
        </span>
      </span>
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <span
          className={cx(
            "transition-colors duration-(--duration-slow) ease-standard",
            isUnlocked ? "text-fg" : "text-fg-muted",
          )}
        >
          {title}
        </span>
        {!isSecret && achievement.description && (
          <span className="text-fg-muted text-xs">{achievement.description}</span>
        )}
        <span className="flex flex-wrap items-center gap-2 text-fg-muted text-xs tabular-nums">
          {isUnlocked && achievement.unlocked_at !== null && achievement.unlocked_at > 0 && (
            <span>
              {t("achievements-unlocked-on", { date: formatDate(locale, achievement.unlocked_at) })}
            </span>
          )}
          {achievement.percent !== null && (
            <span>{t("achievements-percent", { percent: achievement.percent.toFixed(1) })}</span>
          )}
          {achievement.points !== null && (
            <span>{t("achievements-points", { points: Number(achievement.points) })}</span>
          )}
          {achievement.is_hardcore && <Badge>{t("achievements-hardcore")}</Badge>}
          {achievement.is_self_reported && <Badge>{t("achievements-self-reported")}</Badge>}
        </span>
        {tick.isError && (
          <span role="alert" className="text-danger text-xs">
            {describeError(t, tick.error)}
          </span>
        )}
      </div>
      {canTick && (
        <Checkbox
          label={t("achievements-earned")}
          checked={isUnlocked}
          disabled={tick.isPending}
          onChange={(checked) => tick.mutate(checked)}
        />
      )}
    </li>
  );
}
