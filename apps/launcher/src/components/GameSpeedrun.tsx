import type { SpeedrunView } from "@patina/bindings/SpeedrunView";
import type { TimerAction } from "@patina/bindings/TimerAction";
import { Button, cx, Field, Input, Skeleton, Textarea } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { FileUp, Flag, Pause, Play, RotateCcw, SkipForward, Undo2 } from "lucide-react";
import { useEffect, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";
import { GameAutoSplitter } from "./GameAutoSplitter";

const TIMER_EVENT = "speedrun-timer";
const TICK_MS = 50;
const GAME_TIME_REFRESH_MS = 1000;
const MS_PER_SECOND = 1000;
const SECONDS_PER_MINUTE = 60;
const MINUTES_PER_HOUR = 60;

/** `1:02:03.45`, `2:03.45` or `3.45`. */
function formatTime(milliseconds: number): string {
  const sign = milliseconds < 0 ? "-" : "";
  const total = Math.abs(milliseconds);
  const hundredths = Math.floor((total % MS_PER_SECOND) / 10);
  const seconds = Math.floor(total / MS_PER_SECOND) % SECONDS_PER_MINUTE;
  const minutes = Math.floor(total / MS_PER_SECOND / SECONDS_PER_MINUTE) % MINUTES_PER_HOUR;
  const hours = Math.floor(total / MS_PER_SECOND / SECONDS_PER_MINUTE / MINUTES_PER_HOUR);
  const tail = `${String(seconds).padStart(minutes || hours ? 2 : 1, "0")}.${String(hundredths).padStart(2, "0")}`;
  if (hours) return `${sign}${hours}:${String(minutes).padStart(2, "0")}:${tail}`;
  if (minutes) return `${sign}${minutes}:${tail}`;
  return `${sign}${tail}`;
}

/** The timer's time, ticking between answers from the backend while it runs. */
function useLiveTime(view: SpeedrunView | undefined, fetchedAt: number): number {
  const [now, setNow] = useState(() => Date.now());
  const isRunning = view?.phase === "running";
  useEffect(() => {
    if (!isRunning) return;
    const timer = window.setInterval(() => setNow(Date.now()), TICK_MS);
    return () => window.clearInterval(timer);
  }, [isRunning]);
  if (!view) return 0;
  return isRunning ? view.current_ms + Math.max(0, now - fetchedAt) : view.current_ms;
}

function NewSplits({ gameId, onDone }: { gameId: string; onDone?: () => void }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const [category, setCategory] = useState("Any%");
  const [names, setNames] = useState("");
  const saved = (view: SpeedrunView) => {
    client.setQueryData(keys.speedrun(gameId), view);
    onDone?.();
  };
  const create = useMutation({
    mutationFn: () =>
      api.createSplits(
        gameId,
        category,
        names
          .split("\n")
          .map((name) => name.trim())
          .filter(Boolean),
      ),
    onSuccess: saved,
  });
  const importFile = useMutation({
    mutationFn: async () => {
      const path = await open({
        multiple: false,
        title: t("speedrun-import"),
        filters: [{ name: t("speedrun-splits-files"), extensions: ["lss", "json", "wsplit"] }],
      });
      if (typeof path !== "string") return null;
      return api.importSplits(gameId, path);
    },
    onSuccess: (view) => view && saved(view),
  });
  const error = create.error ?? importFile.error;
  return (
    <div className="flex max-w-xl flex-col gap-3">
      <form
        className="flex flex-col gap-3"
        onSubmit={(event) => {
          event.preventDefault();
          create.mutate();
        }}
      >
        <Field label={t("speedrun-category")}>
          {(id) => (
            <Input id={id} value={category} onChange={(event) => setCategory(event.target.value)} />
          )}
        </Field>
        <Field label={t("speedrun-split-names")} description={t("speedrun-split-names-hint")}>
          {(id) => (
            <Textarea
              id={id}
              rows={5}
              value={names}
              onChange={(event) => setNames(event.target.value)}
            />
          )}
        </Field>
        <div className="flex flex-wrap gap-2">
          <Button
            type="submit"
            variant="secondary"
            icon={Flag}
            isLoading={create.isPending}
            disabled={!names.trim() || !category.trim()}
          >
            {t("speedrun-create")}
          </Button>
          <Button
            variant="ghost"
            icon={FileUp}
            isLoading={importFile.isPending}
            onClick={() => importFile.mutate()}
          >
            {t("speedrun-import")}
          </Button>
        </div>
      </form>
      {error && (
        <p role="alert" className="text-danger">
          {describeError(t, error)}
        </p>
      )}
    </div>
  );
}

/** A LiveSplit-style timer with splits per game. */
export function GameSpeedrun({ gameId }: { gameId: string }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const [fetchedAt, setFetchedAt] = useState(() => Date.now());
  const [isReplacing, setIsReplacing] = useState(false);
  const speedrun = useQuery({
    queryKey: keys.speedrun(gameId),
    queryFn: async () => {
      const view = await api.getSpeedrun(gameId);
      setFetchedAt(Date.now());
      return view;
    },
    // Game time comes from the auto-splitter, which pauses it for loads:
    // only the backend knows it, so ask again while it runs.
    refetchInterval: (query) =>
      query.state.data?.phase === "running" && query.state.data.game_time_ms !== null
        ? GAME_TIME_REFRESH_MS
        : false,
  });
  // The split hotkey works from inside the game: follow it here.
  useEffect(() => {
    const stop = listen<string>(TIMER_EVENT, (event) => {
      if (event.payload === gameId) {
        void client.invalidateQueries({ queryKey: keys.speedrun(gameId) });
      }
    });
    return () => void stop.then((unlisten) => unlisten());
  }, [client, gameId]);
  const act = useMutation({
    mutationFn: (action: TimerAction) => api.speedrunAction(gameId, action),
    onSuccess: (view) => {
      setFetchedAt(Date.now());
      client.setQueryData(keys.speedrun(gameId), view);
    },
  });
  const time = useLiveTime(speedrun.data, fetchedAt);

  if (speedrun.isPending) return <Skeleton className="h-32" />;
  if (speedrun.isLoadingError) {
    return <QueryError error={speedrun.error} onRetry={() => void speedrun.refetch()} />;
  }
  const view = speedrun.data;
  if (!view.has_splits || isReplacing) {
    return (
      // Keyed apart from the timer, so each one arrives when it replaces the other.
      <div key="setup" className="flex flex-col gap-3">
        <p className="text-fg-muted">{t("speedrun-empty")}</p>
        <NewSplits gameId={gameId} onDone={() => setIsReplacing(false)} />
        {isReplacing && (
          <Button variant="ghost" className="self-start" onClick={() => setIsReplacing(false)}>
            {t("action-cancel")}
          </Button>
        )}
      </div>
    );
  }
  const isIdle = view.phase === "not_running";
  const startLabel = isIdle ? t("speedrun-start") : t("speedrun-split");

  return (
    <div key="timer" className="flex flex-col gap-4">
      <div className="flex flex-wrap items-baseline gap-4">
        <p
          className="font-semibold text-3xl text-fg tabular-nums"
          role="timer"
          aria-label={t("speedrun-time")}
        >
          {formatTime(time)}
        </p>
        {view.game_time_ms !== null && (
          <p className="text-fg tabular-nums">
            {t("speedrun-game-time", { time: formatTime(view.game_time_ms) })}
          </p>
        )}
        <p className="text-fg-muted">
          {t("speedrun-attempts", { category: view.category, count: view.attempts })}
        </p>
      </div>
      <div className="flex flex-wrap gap-2">
        <Button
          variant="secondary"
          icon={Flag}
          className="min-w-32"
          disabled={view.phase === "ended" || view.phase === "paused"}
          onClick={() => act.mutate("start_or_split")}
        >
          <span key={isIdle ? "start" : "split"} className="swap-in">
            {startLabel}
          </span>
        </Button>
        <Button
          variant="ghost"
          icon={view.phase === "paused" ? Play : Pause}
          className="icon-land min-w-32"
          disabled={isIdle || view.phase === "ended"}
          onClick={() => act.mutate("toggle_pause")}
        >
          <span key={view.phase === "paused" ? "resume" : "pause"} className="swap-in">
            {view.phase === "paused" ? t("speedrun-resume") : t("speedrun-pause")}
          </span>
        </Button>
        <Button
          variant="ghost"
          icon={Undo2}
          disabled={isIdle}
          onClick={() => act.mutate("undo_split")}
        >
          {t("speedrun-undo")}
        </Button>
        <Button
          variant="ghost"
          icon={SkipForward}
          disabled={view.phase !== "running"}
          onClick={() => act.mutate("skip_split")}
        >
          {t("speedrun-skip")}
        </Button>
        <Button
          variant="ghost"
          icon={RotateCcw}
          disabled={isIdle}
          onClick={() => act.mutate("reset")}
        >
          {t("speedrun-reset")}
        </Button>
      </div>
      {act.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, act.error)}
        </p>
      )}
      <table className="w-full max-w-xl text-sm">
        <thead>
          <tr className="text-left text-fg-muted">
            <th className="py-1 font-normal">{t("speedrun-split-column")}</th>
            <th className="py-1 text-right font-normal">{t("speedrun-delta-column")}</th>
            <th className="py-1 text-right font-normal">{t("speedrun-best-column")}</th>
          </tr>
        </thead>
        <tbody>
          {view.splits.map((split, index) => {
            const isCurrent = view.current_index === index && !isIdle;
            const delta =
              split.attempt_ms !== null && split.personal_best_ms !== null
                ? split.attempt_ms - split.personal_best_ms
                : null;
            return (
              <tr
                // biome-ignore lint/suspicious/noArrayIndexKey: splits keep their order and names can repeat.
                key={index}
                aria-current={isCurrent ? "step" : undefined}
                className={cx(
                  "transition-colors duration-(--duration-base) ease-standard",
                  isCurrent ? "text-accent" : "text-fg",
                )}
              >
                <td className="py-1">{split.name}</td>
                <td className="py-1 text-right tabular-nums">
                  {delta !== null && (
                    <span className="land-in inline-block">
                      {`${delta > 0 ? "+" : ""}${formatTime(delta)}`}
                    </span>
                  )}
                </td>
                <td className="py-1 text-right tabular-nums">
                  {split.attempt_ms !== null
                    ? formatTime(split.attempt_ms)
                    : split.personal_best_ms !== null
                      ? formatTime(split.personal_best_ms)
                      : ""}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      {isIdle && (
        <Button variant="ghost" className="self-start" onClick={() => setIsReplacing(true)}>
          {t("speedrun-replace")}
        </Button>
      )}
      <GameAutoSplitter gameId={gameId} />
    </div>
  );
}
