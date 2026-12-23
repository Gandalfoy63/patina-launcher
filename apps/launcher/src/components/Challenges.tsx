import type { Challenge } from "@patina/bindings/Challenge";
import type { ChallengeGoal } from "@patina/bindings/ChallengeGoal";
import { arriveList, Button, Dialog, Field, glideList, Input, Select, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Flag, Trash2, Trophy } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router";
import { type Translate, useI18n } from "../i18n/I18nProvider";
import { formatDate, formatDateTime, formatPlaytime } from "../lib/format";
import { api } from "../lib/ipc";
import { keys, useGames } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";
import { toPresenceGame } from "./Feed";
import "./social.css";

type GoalKind = ChallengeGoal["kind"];
const GOAL_KINDS: GoalKind[] = ["beat_game", "most_playtime", "unlock_achievement"];
const MAX_TITLE_CHARACTERS = 100;
const SECONDS_PER_DAY = 86_400;
const LENGTH_DAYS = [1, 3, 7, 14, 30, 90] as const;
const DEFAULT_LENGTH_DAYS = 7;
/** Results shown per challenge; the rest are in the count. */
const SHOWN_RESULTS = 5;

export const useChallenges = () =>
  useQuery({ queryKey: keys.challenges, queryFn: api.getChallenges });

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

/** Challenges, running first; `groupId` limits them to one group. */
export function ChallengeList({ groupId }: { groupId?: number }) {
  const { t } = useI18n();
  const challenges = useChallenges();
  const shown = (challenges.data ?? []).filter(
    (challenge) => groupId === undefined || challenge.group_id === groupId,
  );
  if (challenges.isPending) return <Skeleton className="h-32" />;
  if (challenges.isLoadingError) {
    return <QueryError error={challenges.error} onRetry={() => void challenges.refetch()} />;
  }
  if (shown.length === 0) return <p className="fade-in text-fg-muted">{t("challenges-none")}</p>;
  return (
    <ul ref={arriveList} className="flex flex-col gap-3" aria-label={t("challenges-title")}>
      {shown.map((challenge) => (
        <ChallengeCard key={challenge.id} challenge={challenge} showGroup={groupId === undefined} />
      ))}
    </ul>
  );
}

function ChallengeCard({ challenge, showGroup }: { challenge: Challenge; showGroup: boolean }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const remove = useMutation({
    mutationFn: () => api.deleteChallenge(challenge.id),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.challenges }),
  });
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
          <p className="text-fg-subtle text-sm">
            {when}
            {" · "}
            {challenge.group_name && showGroup
              ? challenge.group_name
              : challenge.group_id === null
                ? t("challenge-depot-wide")
                : t("challenge-by", { name: challenge.created_by?.display_name ?? "" })}
          </p>
        </div>
        {challenge.can_delete && (
          <Button
            variant="ghost"
            size="sm"
            icon={Trash2}
            isLoading={remove.isPending}
            onClick={() => remove.mutate()}
          >
            {t("action-remove")}
          </Button>
        )}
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
      {remove.isError && (
        <p role="alert" className="reveal-in text-danger text-sm">
          {describeError(t, remove.error)}
        </p>
      )}
    </li>
  );
}

/** Sets a challenge for a group, starting now. */
export function ChallengeDialog({ groupId, onClose }: { groupId: number; onClose: () => void }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const games = useGames();
  const [title, setTitle] = useState("");
  const [kind, setKind] = useState<GoalKind>("beat_game");
  const [gameId, setGameId] = useState("");
  const [apiName, setApiName] = useState("");
  const [days, setDays] = useState(String(DEFAULT_LENGTH_DAYS));
  const game = games.data?.find((candidate) => candidate.id === gameId);
  const achievements = useQuery({
    queryKey: ["achievements", gameId],
    queryFn: () => api.getAchievements(gameId, false),
    enabled: kind === "unlock_achievement" && gameId !== "",
  });
  const tracked = achievements.data?.list?.is_tracked ? achievements.data.list.achievements : [];
  const achievement = tracked.find((candidate) => candidate.api_name === apiName);
  const goal: ChallengeGoal | null =
    kind === "most_playtime"
      ? { kind, game: game ? toPresenceGame(game) : null }
      : !game
        ? null
        : kind === "beat_game"
          ? { kind, game: toPresenceGame(game) }
          : achievement
            ? {
                kind,
                game: toPresenceGame(game),
                api_name: achievement.api_name,
                title: achievement.title,
              }
            : null;
  const save = useMutation({
    mutationFn: () => {
      if (!goal) throw new Error("missing goal");
      const startsAt = Math.floor(Date.now() / 1000);
      return api.createChallenge(groupId, {
        title,
        goal,
        starts_at: startsAt,
        ends_at: startsAt + Number(days) * SECONDS_PER_DAY,
      });
    },
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: keys.challenges });
      onClose();
    },
  });
  return (
    <Dialog
      isOpen
      title={t("challenges-set-title")}
      closeLabel={t("action-cancel")}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("action-cancel")}
          </Button>
          <Button
            variant="secondary"
            isLoading={save.isPending}
            disabled={title.trim() === "" || !goal}
            onClick={() => save.mutate()}
          >
            {t("action-set-challenge")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <Field label={t("challenge-title")}>
          {(id) => (
            <Input
              id={id}
              value={title}
              maxLength={MAX_TITLE_CHARACTERS}
              onChange={(event) => setTitle(event.target.value)}
            />
          )}
        </Field>
        <Field label={t("challenge-goal")}>
          {(id) => (
            <Select
              id={id}
              value={kind}
              onChange={(value) => setKind(value as GoalKind)}
              options={GOAL_KINDS.map((id) => ({ value: id, label: t(`challenge-kind-${id}`) }))}
            />
          )}
        </Field>
        <Field label={t("challenge-game")}>
          {(id) => (
            <Select
              id={id}
              value={gameId}
              onChange={(value) => {
                setGameId(value);
                setApiName("");
              }}
              options={[
                {
                  value: "",
                  label: kind === "most_playtime" ? t("challenge-any-game") : t("groups-pick-game"),
                },
                ...(games.data ?? []).map((candidate) => ({
                  value: candidate.id,
                  label: candidate.title,
                })),
              ]}
            />
          )}
        </Field>
        {kind === "unlock_achievement" && gameId !== "" && (
          <Field className="reveal-in" label={t("challenge-achievement")}>
            {(id) =>
              achievements.isPending ? (
                <Skeleton className="h-10" />
              ) : tracked.length === 0 ? (
                <p id={id} className="text-fg-muted text-sm">
                  {t("challenge-no-achievements")}
                </p>
              ) : (
                <Select
                  id={id}
                  value={apiName}
                  onChange={setApiName}
                  options={[
                    { value: "", label: t("challenge-pick-achievement") },
                    ...tracked.map((candidate) => ({
                      value: candidate.api_name,
                      label: candidate.title,
                    })),
                  ]}
                />
              )
            }
          </Field>
        )}
        <Field label={t("challenge-length")}>
          {(id) => (
            <Select
              id={id}
              value={days}
              onChange={setDays}
              options={LENGTH_DAYS.map((count) => ({
                value: String(count),
                label: t("challenge-days", { count }),
              }))}
            />
          )}
        </Field>
        <p className="text-fg-muted text-sm">{t("challenge-help")}</p>
        {save.isError && (
          <p role="alert" className="reveal-in text-danger">
            {describeError(t, save.error)}
          </p>
        )}
      </div>
    </Dialog>
  );
}
