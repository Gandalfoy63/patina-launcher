import type { BadgeId } from "@patina/bindings/BadgeId";
import type { BadgeStatus } from "@patina/bindings/BadgeStatus";
import type { EarnedBadge } from "@patina/bindings/EarnedBadge";
import type { GoalKind } from "@patina/bindings/GoalKind";
import type { GoalProgress } from "@patina/bindings/GoalProgress";
import {
  Button,
  cx,
  Dialog,
  EmptyState,
  Field,
  glideList,
  IconButton,
  Input,
  Progress,
  Select,
  Skeleton,
} from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  CircleCheck,
  Flag,
  Gamepad2,
  Hourglass,
  Layers,
  type LucideIcon,
  Plus,
  Trash2,
  Trophy,
  Users,
} from "lucide-react";
import { useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";
import "./home-motion.css";

export const BADGE_ICONS: Record<BadgeId, LucideIcon> = {
  retro_beaten: Gamepad2,
  platforms_played: Layers,
  played_together: Users,
  games_beaten: Trophy,
  hours_played: Hourglass,
};

const GOAL_KINDS: GoalKind[] = ["beat_games", "play_hours", "play_new_games"];
type Period = "year" | "month" | "custom";
const MAX_GOAL_TARGET = 100_000;

function formatDay(locale: string, seconds: number) {
  return new Date(seconds * 1000).toLocaleDateString(locale, { dateStyle: "medium" });
}

/** The level and the XP towards the next one. */
export function LevelBar({
  level,
  xp,
  start,
  next,
}: {
  level: number;
  xp: number;
  start: number;
  next: number;
}) {
  const { t } = useI18n();
  const span = Math.max(next - start, 1);
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-baseline justify-between gap-4">
        <p className="font-semibold text-2xl text-fg tabular-nums">
          {t("progression-level", { level })}
        </p>
        <p className="text-fg-muted text-sm tabular-nums">
          {t("progression-xp", { xp: xp - start, needed: span })}
        </p>
      </div>
      <Progress
        value={(xp - start) / span}
        label={t("progression-to-next", { level: level + 1 })}
      />
    </div>
  );
}

/** Earned badges, each at its highest tier. */
export function BadgeShelf({ badges }: { badges: EarnedBadge[] }) {
  const { t } = useI18n();
  const highest = new Map<BadgeId, number>();
  for (const earned of badges) {
    highest.set(earned.badge, Math.max(highest.get(earned.badge) ?? 0, earned.tier));
  }
  if (highest.size === 0) {
    return <p className="text-fg-muted text-sm">{t("progression-no-badges")}</p>;
  }
  return (
    <ul className="list-in flex flex-wrap gap-3">
      {[...highest].map(([badge, tier]) => {
        const Icon = BADGE_ICONS[badge];
        return (
          <li
            key={badge}
            className="flex items-center gap-2 rounded-md border border-border px-3 py-2 text-fg"
          >
            <Icon aria-hidden size={16} className="text-accent" />
            <span>{t(`badge-${badge}`)}</span>
            <span className="text-fg-muted text-sm">{t("badge-tier", { tier })}</span>
          </li>
        );
      })}
    </ul>
  );
}

/** Goals with their progress, read-only unless `onDelete` is given. */
export function GoalList({
  goals,
  onDelete,
  deletingId,
}: {
  goals: (GoalProgress & { id?: number })[];
  onDelete?: (goalId: number) => void;
  /** The goal being deleted: it steps out while the answer is on its way. */
  deletingId?: number;
}) {
  const { locale, t } = useI18n();
  return (
    <ul
      ref={glideList}
      className="list-in flex flex-col divide-y divide-border rounded-md border border-border"
    >
      {goals.map((goal) => {
        const isDone = goal.progress >= goal.target;
        return (
          <li
            key={goal.id ?? `${goal.kind}-${goal.starts_at}-${goal.target}`}
            data-leaving={(goal.id !== undefined && goal.id === deletingId) || undefined}
            className="goal-row flex flex-col gap-2 p-3"
          >
            <div className="flex flex-wrap items-center gap-2">
              {isDone ? (
                <CircleCheck aria-hidden size={16} className="land-in text-success" />
              ) : (
                <Flag aria-hidden size={16} className="text-fg-subtle" />
              )}
              <p className="min-w-0 flex-1 text-fg">
                {t(`goal-${goal.kind}`, { target: goal.target })}
              </p>
              <span className="text-fg-muted text-sm tabular-nums">
                {t("goal-progress", {
                  progress: Math.min(goal.progress, goal.target),
                  target: goal.target,
                })}
              </span>
              {onDelete && goal.id !== undefined && (
                <IconButton
                  icon={Trash2}
                  size="sm"
                  label={t("goal-delete")}
                  onClick={() => goal.id !== undefined && onDelete(goal.id)}
                />
              )}
            </div>
            <Progress
              value={goal.progress / goal.target}
              label={t(`goal-${goal.kind}`, { target: goal.target })}
            />
            <p className="text-fg-subtle text-xs">
              {t("goal-dates", {
                start: formatDay(locale, goal.starts_at),
                end: formatDay(locale, goal.ends_at),
              })}
            </p>
          </li>
        );
      })}
    </ul>
  );
}

function BadgeCard({ status }: { status: BadgeStatus }) {
  const { t } = useI18n();
  const Icon = BADGE_ICONS[status.badge];
  const nextTarget = status.tiers[status.tier];
  const previousTarget = status.tier > 0 ? (status.tiers[status.tier - 1] ?? 0) : 0;
  return (
    <li
      className={cx(
        "flex flex-col gap-2 rounded-md border p-3",
        status.tier > 0 ? "border-accent" : "border-border",
      )}
    >
      <div className="flex items-center gap-2">
        <Icon
          aria-hidden
          size={18}
          className={status.tier > 0 ? "text-accent" : "text-fg-subtle"}
        />
        <p className="min-w-0 flex-1 font-semibold text-fg">{t(`badge-${status.badge}`)}</p>
        {status.tier > 0 && (
          <span className="text-fg-muted text-sm">{t("badge-tier", { tier: status.tier })}</span>
        )}
      </div>
      <p className="text-fg-muted text-sm">
        {nextTarget === undefined
          ? t("badge-complete")
          : t(`badge-${status.badge}-next`, { target: nextTarget })}
      </p>
      {nextTarget !== undefined && (
        <Progress
          value={(status.value - previousTarget) / Math.max(nextTarget - previousTarget, 1)}
          label={t(`badge-${status.badge}-next`, { target: nextTarget })}
        />
      )}
    </li>
  );
}

/** This profile's level, badges and goals, on the Stats page. */
export function MyProgression() {
  const { t } = useI18n();
  const client = useQueryClient();
  const [isAdding, setIsAdding] = useState(false);
  const progression = useQuery({ queryKey: keys.progression, queryFn: api.getProgression });
  const remove = useMutation({
    mutationFn: api.deleteGoal,
    onSuccess: () => client.invalidateQueries({ queryKey: keys.progression }),
  });
  if (progression.isPending) return <Skeleton className="h-48" />;
  if (progression.isLoadingError) {
    return <QueryError error={progression.error} onRetry={() => void progression.refetch()} />;
  }
  const data = progression.data;
  return (
    <section
      aria-labelledby="progression-heading"
      // It takes its skeleton's place late, so it does not wait its turn on the page again.
      className="flex flex-col gap-6 [--motion-index:0]"
    >
      <h2 id="progression-heading" className="font-semibold text-fg text-lg">
        {t("progression-title")}
      </h2>
      <LevelBar
        level={data.level}
        xp={data.xp}
        start={data.level_start_xp}
        next={data.next_level_xp}
      />
      <p className="text-fg-muted text-sm tabular-nums">
        {t("progression-today", { xp: data.today_play_xp, cap: data.daily_play_xp })}
      </p>
      <ul className="list-in grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
        {data.badges.map((status) => (
          <BadgeCard key={status.badge} status={status} />
        ))}
      </ul>
      <div className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="font-semibold text-fg">{t("goals-title")}</h3>
          <Button icon={Plus} onClick={() => setIsAdding(true)}>
            {t("goal-add")}
          </Button>
        </div>
        {data.goals.length === 0 ? (
          <EmptyState
            className="fade-in"
            icon={Flag}
            title={t("goals-empty")}
            description={t("goals-empty-hint")}
          />
        ) : (
          <GoalList
            goals={data.goals}
            onDelete={(goalId) => remove.mutate(goalId)}
            deletingId={remove.isPending ? remove.variables : undefined}
          />
        )}
        {remove.isError && (
          <p role="alert" className="reveal-in text-danger">
            {describeError(t, remove.error)}
          </p>
        )}
      </div>
      <Dialog
        isOpen={isAdding}
        title={t("goal-add")}
        closeLabel={t("action-close")}
        onClose={() => setIsAdding(false)}
      >
        {isAdding && <GoalForm onClose={() => setIsAdding(false)} />}
      </Dialog>
    </section>
  );
}

function periodBounds(period: Period, from: string, to: string): [number, number] | null {
  const now = new Date();
  const seconds = (date: Date) => Math.floor(date.getTime() / 1000);
  if (period === "year") {
    return [
      seconds(new Date(now.getFullYear(), 0, 1)),
      seconds(new Date(now.getFullYear() + 1, 0, 1)) - 1,
    ];
  }
  if (period === "month") {
    return [
      seconds(new Date(now.getFullYear(), now.getMonth(), 1)),
      seconds(new Date(now.getFullYear(), now.getMonth() + 1, 1)) - 1,
    ];
  }
  if (!from || !to) return null;
  const start = new Date(`${from}T00:00:00`);
  const end = new Date(`${to}T23:59:59`);
  return start < end ? [seconds(start), seconds(end)] : null;
}

function GoalForm({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const [kind, setKind] = useState<GoalKind>("beat_games");
  const [target, setTarget] = useState("12");
  const [period, setPeriod] = useState<Period>("year");
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const bounds = periodBounds(period, from, to);
  const count = Number(target);
  const isValid =
    bounds !== null && Number.isInteger(count) && count >= 1 && count <= MAX_GOAL_TARGET;
  const add = useMutation({
    mutationFn: () => {
      if (!bounds) throw new Error("no dates");
      return api.addGoal({ kind, target: count, starts_at: bounds[0], ends_at: bounds[1] });
    },
    onSuccess: async () => {
      await client.invalidateQueries({ queryKey: keys.progression });
      onClose();
    },
  });
  return (
    <form
      className="flex flex-col gap-4"
      onSubmit={(event) => {
        event.preventDefault();
        if (isValid) add.mutate();
      }}
    >
      <Field label={t("goal-kind")}>
        {(id) => (
          <Select
            id={id}
            value={kind}
            onChange={(value) => setKind(value as GoalKind)}
            options={GOAL_KINDS.map((value) => ({ value, label: t(`goal-kind-${value}`) }))}
            data-autofocus
          />
        )}
      </Field>
      <Field label={t("goal-target")}>
        {(id) => (
          <Input
            id={id}
            type="number"
            min={1}
            max={MAX_GOAL_TARGET}
            value={target}
            onChange={(event) => setTarget(event.target.value)}
          />
        )}
      </Field>
      <Field label={t("goal-period")}>
        {(id) => (
          <Select
            id={id}
            value={period}
            onChange={(value) => setPeriod(value as Period)}
            options={(["year", "month", "custom"] as const).map((value) => ({
              value,
              label: t(`goal-period-${value}`),
            }))}
          />
        )}
      </Field>
      {period === "custom" && (
        <div className="fade-in grid grid-cols-2 gap-3">
          <Field label={t("goal-from")}>
            {(id) => (
              <Input
                id={id}
                type="date"
                value={from}
                onChange={(event) => setFrom(event.target.value)}
              />
            )}
          </Field>
          <Field label={t("goal-to")}>
            {(id) => (
              <Input
                id={id}
                type="date"
                value={to}
                onChange={(event) => setTo(event.target.value)}
              />
            )}
          </Field>
        </div>
      )}
      {add.isError && (
        <p role="alert" className="reveal-in text-danger">
          {describeError(t, add.error)}
        </p>
      )}
      <div className="flex justify-end">
        <Button type="submit" icon={Plus} isLoading={add.isPending} disabled={!isValid}>
          {t("goal-add")}
        </Button>
      </div>
    </form>
  );
}
