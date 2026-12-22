import type { Mood } from "@patina/bindings/Mood";
import type { PickedGame } from "@patina/bindings/PickedGame";
import type { PickReason } from "@patina/bindings/PickReason";
import type { Players } from "@patina/bindings/Players";
import { Badge, Button, cx, Dialog, EmptyState, Field, Select, waitForMotion } from "@patina/ui";
import { useMutation } from "@tanstack/react-query";
import { Dices, Moon, Play, Shuffle, Sparkles } from "lucide-react";
import { type CSSProperties, useState } from "react";
import { Link } from "react-router";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { useLaunchGame } from "../lib/queries";
import { Cover } from "./Cover";
import { describeError } from "./ErrorMessage";
import "./home-motion.css";

const MOODS: Mood[] = ["relaxed", "intense", "story", "competitive"];
const PLAYERS: Players[] = ["any", "solo", "together"];
const TIME_CHOICES = ["15", "30", "60", "120", "any"] as const;
const SEED_RANGE = 2 ** 31;
/** The backend suggests this many games at most. */
const PICK_SLOTS = 3;
/** The covers leave their slots before the next ones come in (home-motion.css). */
const LEAVE_MS = 140;
/** A slot is as tall as the card it receives: a w-16 cover, its padding and border. */
const SLOT_HEIGHT = "min-h-[calc(7.5rem+2px)]";

const newSeed = () => Math.floor(Math.random() * SEED_RANGE);

/** One suggested game: cover, why it was picked, Play and Not tonight. */
function PickedCard({
  picked,
  index,
  isLeaving,
  onSkip,
  onClose,
}: {
  picked: PickedGame;
  /** Its slot, counted from the top: each cover seats just after the one above. */
  index: number;
  isLeaving: boolean;
  onSkip: (gameId: string) => void;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const launch = useLaunchGame();
  const { game } = picked;
  return (
    <li
      data-filled
      data-leaving={isLeaving || undefined}
      style={{ "--pick-index": index } as CSSProperties}
      className={cx(
        "pick-slot flex gap-3 overflow-hidden rounded-md border border-border bg-surface p-3",
        SLOT_HEIGHT,
      )}
    >
      <div className="pick-cover w-16 shrink-0">
        <Cover game={game} isThumbnail />
      </div>
      <div className="pick-words flex min-w-0 flex-1 flex-col gap-2">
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
          <p role="alert" className="reveal-in text-danger text-sm">
            {describeError(t, launch.error)}
          </p>
        )}
      </div>
    </li>
  );
}

/**
 * The slots the picks go into. They are there before the first pick and
 * between two rounds, so the dialog keeps its size and its place.
 */
function PickSlots({
  picks,
  slots,
  isPicking,
  skippingId,
  onSkip,
  onClose,
}: {
  picks: PickedGame[];
  slots: number;
  isPicking: boolean;
  /** The game being skipped leaves first, ahead of the round that replaces it. */
  skippingId: string | undefined;
  onSkip: (gameId: string) => void;
  onClose: () => void;
}) {
  const emptySlots = Math.max(slots - picks.length, 0);
  return (
    <ul className="flex flex-col gap-2" aria-busy={isPicking}>
      {picks.map((picked, index) => (
        <PickedCard
          key={picked.game.id}
          picked={picked}
          index={index}
          isLeaving={isPicking || skippingId === picked.game.id}
          onSkip={onSkip}
          onClose={onClose}
        />
      ))}
      {Array.from({ length: emptySlots }, (_, index) => (
        <li
          // biome-ignore lint/suspicious/noArrayIndexKey: empty slots have no identity
          key={`empty-${index}`}
          aria-hidden
          className={cx(
            "rounded-md border border-border bg-surface",
            SLOT_HEIGHT,
            isPicking && "animate-pulse",
          )}
        />
      ))}
    </ul>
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
  // Kept here and not read from the mutation, which forgets them while the next round loads.
  const [picks, setPicks] = useState<PickedGame[] | null>(null);
  const pick = useMutation({
    mutationFn: async (alreadySeen: string[]) => {
      const [picked] = await Promise.all([
        api.pickGames({
          mood,
          minutes: time === "any" ? null : Number(time),
          players,
          seen: alreadySeen,
          seed: newSeed(),
        }),
        waitForMotion(picks?.length ? LEAVE_MS : 0),
      ]);
      return picked;
    },
    onSuccess: (picked) => {
      setPicks(picked);
      setSeen((current) => [...current, ...picked.map((game) => game.game.id)]);
    },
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
                // The same border width either way, so choosing one never nudges the others.
                className={mood === choice ? "ring-1 ring-accent" : "border border-transparent"}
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
          {picks !== null && picks.length > 0 && (
            <Button
              variant="ghost"
              className="fade-in"
              icon={Shuffle}
              isLoading={pick.isPending && seen.length > 0}
              onClick={() => pick.mutate(seen)}
            >
              {t("picker-reroll")}
            </Button>
          )}
        </div>
        {pick.isError && (
          <p role="alert" className="reveal-in text-danger">
            {describeError(t, pick.error)}
          </p>
        )}
        {skip.isError && (
          <p role="alert" className="reveal-in text-danger">
            {describeError(t, skip.error)}
          </p>
        )}
        {picks?.length === 0 ? (
          <EmptyState
            className="fade-in min-h-[calc(23.5rem+6px)]"
            icon={Sparkles}
            title={t("picker-empty-title")}
            description={t("picker-empty-description")}
          />
        ) : (
          <PickSlots
            picks={picks ?? []}
            slots={PICK_SLOTS}
            isPicking={pick.isPending}
            skippingId={skip.isPending ? skip.variables : undefined}
            onSkip={(gameId) => skip.mutate(gameId)}
            onClose={onClose}
          />
        )}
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
  // Undefined before the first spin, null when no game is left to draw.
  const [drawn, setDrawn] = useState<PickedGame | null>();
  const spin = useMutation({
    mutationFn: async (alreadySeen: string[]) => {
      const [picked] = await Promise.all([
        api.spinBacklogRoulette(alreadySeen, newSeed()),
        waitForMotion(drawn ? LEAVE_MS : 0),
      ]);
      return picked;
    },
    onSuccess: (picked) => {
      setDrawn(picked);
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
            {drawn !== undefined ? t("roulette-spin-again") : t("roulette-spin")}
          </Button>
        </div>
        {spin.isError && (
          <p role="alert" className="reveal-in text-danger">
            {describeError(t, spin.error)}
          </p>
        )}
        {skip.isError && (
          <p role="alert" className="reveal-in text-danger">
            {describeError(t, skip.error)}
          </p>
        )}
        {drawn === null ? (
          <EmptyState
            className="fade-in"
            icon={Dices}
            title={t("roulette-empty-title")}
            description={t("roulette-empty-description")}
          />
        ) : (
          <PickSlots
            picks={drawn ? [drawn] : []}
            slots={1}
            isPicking={spin.isPending}
            skippingId={skip.isPending ? skip.variables : undefined}
            onSkip={(gameId) => skip.mutate(gameId)}
            onClose={onClose}
          />
        )}
      </div>
    </Dialog>
  );
}
