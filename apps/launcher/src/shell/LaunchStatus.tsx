import type { LaunchProgress } from "@patina/bindings/LaunchProgress";
import type { LaunchStep } from "@patina/bindings/LaunchStep";
import { Button, Progress, usePresence } from "@patina/ui";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Square } from "lucide-react";
import { useEffect, useState } from "react";
import { describeError } from "../components/ErrorMessage";
import { useI18n } from "../i18n/I18nProvider";
import { api, fileUrl } from "../lib/ipc";
import { gameQuery, useLaunchProgress } from "../lib/queries";

/** From here a start is slow enough to say how long it has taken. */
const SLOW_SECONDS = 5;
/** From here it is slow enough to say that this can be normal. */
const VERY_SLOW_SECONDS = 20;
/** Steps before the game counts as running: there is nothing to stop yet. */
const BEFORE_START = new Set<LaunchStep>(["checking_saves", "preparing"]);

function useSecondsSince(key: string): number {
  const [seconds, setSeconds] = useState(0);
  // biome-ignore lint/correctness/useExhaustiveDependencies: another game starts the count again
  useEffect(() => {
    const began = Date.now();
    setSeconds(0);
    const timer = window.setInterval(
      () => setSeconds(Math.floor((Date.now() - began) / 1000)),
      1000,
    );
    return () => window.clearInterval(timer);
  }, [key]);
  return seconds;
}

/**
 * What a game being started waits for, from Play until its window opens. It
 * rises from the window's edge like the downloads bar, and sinks back.
 */
export function LaunchStatus() {
  const { shown, isLeaving } = usePresence(useLaunchProgress());
  if (shown === null) return null;
  return (
    <div className="relative z-10 shrink-0 overflow-hidden">
      <div className={isLeaving ? "shell-sink" : "sheet-in"}>
        <StatusBar progress={shown} />
      </div>
    </div>
  );
}

function StatusBar({ progress }: { progress: LaunchProgress }) {
  const { t } = useI18n();
  const gameId = progress.game_id;
  const game = useQuery(gameQuery(gameId)).data?.summary;
  const seconds = useSecondsSince(gameId);
  const stop = useMutation({ mutationFn: () => api.stopGame(gameId) });
  const { step } = progress;
  if (step === null) return null;
  const art = fileUrl(game?.header_path ?? game?.hero_path ?? null);
  const label = t("launch-status-label", { title: game?.title ?? "" });

  return (
    <section
      aria-label={label}
      className="flex min-h-18 items-center gap-4 border-border border-t bg-surface/85 px-6 py-3"
    >
      {art && (
        <img
          src={art}
          alt=""
          draggable={false}
          className="fade-in aspect-[460/215] w-24 shrink-0 rounded-sm border border-border object-cover"
        />
      )}
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <div className="flex items-baseline gap-3">
          <span className="truncate font-medium text-fg">{label}</span>
          {seconds >= SLOW_SECONDS && (
            <span className="fade-in shrink-0 text-fg-subtle text-sm tabular-nums">
              {t("launch-status-seconds", { seconds })}
            </span>
          )}
        </div>
        <p role="status" className="text-fg-muted text-sm">
          <span key={step} className="fade-in">
            {t(`launch-step-${step}`)}
          </span>
          {seconds >= VERY_SLOW_SECONDS && !BEFORE_START.has(step) && (
            <span className="fade-in"> {t("launch-status-slow")}</span>
          )}
        </p>
        {stop.isError && (
          <p role="alert" className="text-danger text-sm">
            {describeError(t, stop.error)}
          </p>
        )}
        <Progress label={label} className="mt-1" />
      </div>
      {!BEFORE_START.has(step) && (
        <Button icon={Square} isLoading={stop.isPending} onClick={() => stop.mutate()}>
          {t("action-stop")}
        </Button>
      )}
    </section>
  );
}
