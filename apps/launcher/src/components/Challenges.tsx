import type { Challenge } from "@patina/bindings/Challenge";
import type { ChallengeGoal } from "@patina/bindings/ChallengeGoal";
import { arriveList, glideList, Skeleton } from "@patina/ui";
import { useQuery } from "@tanstack/react-query";
import { Flag, Trophy } from "lucide-react";
import { Link } from "react-router";
import { type Translate, useI18n } from "../i18n/I18nProvider";
import { formatDate, formatDateTime, formatPlaytime } from "../lib/format";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import { QueryError } from "./ErrorMessage";
import "./social.css";

/** Results shown per challenge; the rest are in the count. */
const SHOWN_RESULTS = 5;

const useChallenges = () => useQuery({ queryKey: keys.challenges, queryFn: api.getChallenges });

function describeGoal(t: Translate, goal: ChallengeGoal): string {
  switch (goal.kind) {
    case "beat_game":
      return t("challenge-goal-beat", { title: goal.game.title });
    case "most_playtime":
      return goal.game
        ? t("challenge-goal-playtime-game", { title: goal.game.title })
        : t("challenge-goal-playtime");
    case "unlock_achievement":
      return t("challenge-goal-unlock", { achievement: goal.title, title: goal.game.title });
  }
}

/** The challenges the Depot's owner set, running first. Nothing shows without one. */
export function ChallengeList() {
  const { t } = useI18n();
  const challenges = useChallenges();
  const shown = challenges.data ?? [];
  if (challenges.isPending) return <Skeleton className="h-32" />;
  if (challenges.isLoadingError) {
    return <QueryError error={challenges.error} onRetry={() => void challenges.refetch()} />;
  }
  if (shown.length === 0) return null;
  return (
    <section aria-labelledby="challenges-heading" className="flex flex-col gap-4">
      <h2 id="challenges-heading" className="font-semibold text-fg text-lg">
        {t("challenges-title")}
      </h2>
      <ul ref={arriveList} className="flex flex-col gap-3" aria-label={t("challenges-title")}>
        {shown.map((challenge) => (
          <ChallengeCard key={challenge.id} challenge={challenge} />
        ))}
      </ul>
    </section>
  );
}

function ChallengeCard({ challenge }: { challenge: Challenge }) {
  const { locale, t } = useI18n();
  const now = Date.now() / 1000;
  const isOver = challenge.ends_at <= now;
  const hasStarted = challenge.starts_at <= now;
  const isPlaytime = challenge.goal.kind === "most_playtime";
  const when = isOver
    ? t("challenge-ended", { date: formatDate(locale, challenge.ends_at) })
    : hasStarted
      ? t("challenge-ends", { date: formatDateTime(locale, challenge.ends_at) })
      : t("challenge-starts", { date: formatDateTime(locale, challenge.starts_at) });
  return (
    <li className="flex flex-col gap-3 rounded-lg border border-border p-4">
      <div className="flex items-start gap-3">
        <Flag aria-hidden size={18} className="mt-0.5 shrink-0 text-accent" />
        <div className="min-w-0 flex-1">
          <p className="font-semibold text-fg">{challenge.title}</p>
          <p className="text-fg-muted text-sm">{describeGoal(t, challenge.goal)}</p>
          <p className="text-fg-subtle text-sm">{when}</p>
        </div>
      </div>
      {challenge.results.length === 0 ? (
        <p className="text-fg-muted text-sm">
          {hasStarted ? t("challenge-no-results") : t("challenge-not-started")}
        </p>
      ) : (
        <ol ref={glideList} className="flex flex-col gap-1" aria-label={t("challenge-results")}>
          {challenge.results.slice(0, SHOWN_RESULTS).map((entry) => (
            <li key={entry.person.id} className="flex items-center gap-3 text-sm">
              <span className="flex w-8 items-center gap-1 text-fg tabular-nums">
                {entry.rank === 1 && <Trophy aria-hidden size={14} className="text-accent" />}
                {entry.rank}
              </span>
              <Link
                to={`/people/${entry.person.id}`}
                className="min-w-0 flex-1 truncate rounded-sm text-fg outline-none hover:underline focus-visible:ring-2 focus-visible:ring-focus"
              >
                {entry.person.display_name}
              </Link>
              <span className="text-fg-muted tabular-nums">
                {isPlaytime
                  ? formatPlaytime(locale, Number(entry.value))
                  : formatDateTime(locale, Number(entry.value))}
              </span>
            </li>
          ))}
        </ol>
      )}
      {challenge.results.length > SHOWN_RESULTS && (
        <p className="text-fg-subtle text-sm">
          {t("challenge-more", { count: challenge.results.length - SHOWN_RESULTS })}
        </p>
      )}
    </li>
  );
}
