import type { Mood } from "@patina/bindings/Mood";
import type { PickedGame } from "@patina/bindings/PickedGame";
import type { PickReason } from "@patina/bindings/PickReason";
import type { Players } from "@patina/bindings/Players";
import { Badge, Button, cx, Dialog, EmptyState, Field, Select, Skeleton } from "@patina/ui";
import { useMutation } from "@tanstack/react-query";
import { Dices, Moon, Play, Shuffle, Sparkles } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { useLaunchGame } from "../lib/queries";
import { Cover } from "./Cover";
import { describeError } from "./ErrorMessage";

const MOODS: Mood[] = ["relaxed", "intense", "story", "competitive"];
const PLAYERS: Players[] = ["any", "solo", "together"];
const TIME_CHOICES = ["15", "30", "60", "120", "any"] as const;
const SEED_RANGE = 2 ** 31;

const newSeed = () => Math.floor(Math.random() * SEED_RANGE);

/** One suggested game: cover, why it was picked, Play and Not tonight. */
function PickedCard({
  picked,
  onSkip,
  onClose,
}: {
  picked: PickedGame;
  onSkip: (gameId: string) => void;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const launch = useLaunchGame();
  const { game } = picked;
  return (
    <li className="flex gap-3 rounded-md border border-border bg-surface p-3">
      <Cover game={game} isThumbnail className="w-16 shrink-0" />
      <div className="flex min-w-0 flex-1 flex-col gap-2">
        <Link
          to={`/game/${encodeURIComponent(game.id)}`}
          onClick={onClose}
          className="truncate font-semibold text-fg hover:underline"
        >
          {game.title}
        </Link>
        <div className="flex flex-wrap gap-1">
          {picked.reasons.map((reason) => (
            <Badge key={reason} tone="neutral">
              {reasonLabel(t, reason, picked.average_session_minutes)}
            </Badge>
          ))}
        </div>
        <div className="mt-auto flex flex-wrap gap-2">
          {game.is_installed && (
            <Button
              variant="primary"
              size="sm"
              icon={Play}
              isLoading={launch.isPending}
              onClick={() => launch.mutate(game.id)}
            >
              {t("action-play")}
            </Button>
          )}
          <Button size="sm" variant="ghost" icon={Moon} onClick={() => onSkip(game.id)}>
            {t("picker-not-tonight")}
          </Button>
        </div>
        {launch.isError && (
          <p role="alert" className="text-danger text-sm">
            {describeError(t, launch.error)}
          </p>
        )}
      </div>
    </li>
  );
}

function reasonLabel(
  t: ReturnType<typeof useI18n>["t"],
  reason: PickReason,
  minutes: number | null,
): string {
  if (reason === "fits_time" && minutes !== null) {
    return t("picker-reason-fits_time", { minutes });
  }
  return t(`picker-reason-${reason}`);
}

/** "What should I play?": mood, time and players, then three games and a reroll. */
export function PlayPickerDialog({ isOpen, onClose }: { isOpen: boolean; onClose: () => void }) {
  const { t } = useI18n();
  const [mood, setMood] = useState<Mood | null>(null);
  const [time, setTime] = useState<(typeof TIME_CHOICES)[number]>("any");
  const [players, setPlayers] = useState<Players>("any");
  const [seen, setSeen] = useState<string[]>([]);
  const pick = useMutation({
    mutationFn: (alreadySeen: string[]) =>
      api.pickGames({
        mood,
        minutes: time === "any" ? null : Number(time),
        players,
        seen: alreadySeen,
        seed: newSeed(),
      }),
    onSuccess: (picked) =>
      setSeen((current) => [...current, ...picked.map((game) => game.game.id)]),
  });
  const skip = useMutation({
    mutationFn: (gameId: string) => api.skipGameTonight(gameId),
    onSuccess: () => pick.mutate(seen),
  });
  const suggest = () => {
    setSeen([]);
    pick.mutate([]);
  };
  return (
    <Dialog
      isOpen={isOpen}
      onClose={onClose}
      title={t("picker-title")}
      closeLabel={t("action-close")}
      size="lg"
    >
      <div className="flex flex-col gap-4">
        <fieldset className="flex flex-col gap-2">
          <legend className="mb-2 text-fg-muted text-sm">{t("picker-mood")}</legend>
          <div className="flex flex-wrap gap-2">
            {MOODS.map((choice) => (
              <Button
                key={choice}
                size="sm"
                variant={mood === choice ? "secondary" : "ghost"}
                aria-pressed={mood === choice}
                className={cx(mood === choice && "ring-1 ring-accent")}
                onClick={() => setMood(mood === choice ? null : choice)}
              >
                {t(`picker-mood-${choice}`)}
              </Button>
            ))}
          </div>
        </fieldset>
        <div className="grid grid-cols-2 gap-4">
          <Field label={t("picker-time")}>
            {(id) => (
              <Select
                id={id}
                value={time}
                onChange={(value) => setTime(value as (typeof TIME_CHOICES)[number])}
                options={TIME_CHOICES.map((choice) => ({
                  value: choice,
                  label:
                    choice === "any"
                      ? t("picker-time-any")
                      : t("picker-time-minutes", { minutes: Number(choice) }),
                }))}
              />
            )}
          </Field>
          <Field label={t("picker-players")}>
            {(id) => (
              <Select
                id={id}
                value={players}
                onChange={(value) => setPlayers(value as Players)}
                options={PLAYERS.map((choice) => ({
                  value: choice,
                  label: t(`picker-players-${choice}`),
                }))}
              />
            )}
          </Field>
        </div>
        <div className="flex gap-2">
          <Button icon={Sparkles} isLoading={pick.isPending && seen.length === 0} onClick={suggest}>
            {t("picker-suggest")}
          </Button>
          {pick.isSuccess && pick.data.length > 0 && (
            <Button
              variant="ghost"
              icon={Shuffle}
              isLoading={pick.isPending}
              onClick={() => pick.mutate(seen)}
            >
              {t("picker-reroll")}
            </Button>
          )}
        </div>
        {pick.isPending && seen.length === 0 && <Skeleton className="h-28" />}
        {pick.isError && (
          <p role="alert" className="text-danger">
            {describeError(t, pick.error)}
          </p>
        )}
        {skip.isError && (
          <p role="alert" className="text-danger">
            {describeError(t, skip.error)}
          </p>
        )}
        {pick.isSuccess &&
          (pick.data.length === 0 ? (
            <EmptyState
              icon={Sparkles}
              title={t("picker-empty-title")}
              description={t("picker-empty-description")}
            />
          ) : (
            <ul className="flex flex-col gap-2">
              {pick.data.map((picked) => (
                <PickedCard
                  key={picked.game.id}
                  picked={picked}
                  onSkip={(gameId) => skip.mutate(gameId)}
                  onClose={onClose}
                />
              ))}
            </ul>
          ))}
      </div>
    </Dialog>
  );
}

/** Backlog roulette: one random untouched game, with a reroll and Not tonight. */
export function BacklogRouletteDialog({
  isOpen,
  onClose,
}: {
  isOpen: boolean;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const [seen, setSeen] = useState<string[]>([]);
  const spin = useMutation({
    mutationFn: (alreadySeen: string[]) => api.spinBacklogRoulette(alreadySeen, newSeed()),
    onSuccess: (picked) => {
      if (picked) setSeen((current) => [...current, picked.game.id]);
    },
  });
  const skip = useMutation({
    mutationFn: (gameId: string) => api.skipGameTonight(gameId),
    onSuccess: () => spin.mutate(seen),
  });
  return (
    <Dialog
      isOpen={isOpen}
      onClose={onClose}
      title={t("roulette-title")}
      closeLabel={t("action-close")}
    >
      <div className="flex flex-col gap-4">
        <p className="text-fg-muted text-sm">{t("roulette-description")}</p>
        <div>
          <Button icon={Dices} isLoading={spin.isPending} onClick={() => spin.mutate(seen)}>
            {spin.isSuccess ? t("roulette-spin-again") : t("roulette-spin")}
          </Button>
        </div>
        {spin.isError && (
          <p role="alert" className="text-danger">
            {describeError(t, spin.error)}
          </p>
        )}
        {skip.isError && (
          <p role="alert" className="text-danger">
            {describeError(t, skip.error)}
          </p>
        )}
        {spin.isSuccess &&
          (spin.data === null ? (
            <EmptyState
              icon={Dices}
              title={t("roulette-empty-title")}
              description={t("roulette-empty-description")}
            />
          ) : (
            <ul>
              <PickedCard
                picked={spin.data}
                onSkip={(gameId) => skip.mutate(gameId)}
                onClose={onClose}
              />
            </ul>
          ))}
      </div>
    </Dialog>
  );
}
