import type { OverlayState } from "@patina/bindings/OverlayState";
import type { Person } from "@patina/bindings/Person";
import type { Settings } from "@patina/bindings/Settings";
import { Button, EASE_OUT_SOFT, isMotionReduced, Skeleton, Switch } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Camera, CircleCheck, Clapperboard, Download, Power, Upload, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { describeError, QueryError } from "../components/ErrorMessage";
import { useI18n } from "../i18n/I18nProvider";
import { formatPlaytime } from "../lib/format";
import { installGamepadNavigation } from "../lib/gamepad";
import { api } from "../lib/ipc";
import { keys, useDepotStatus, useThemes } from "../lib/queries";
import { installKeyboardNavigation } from "../lib/spatialNavigation";
import { useAppearance } from "../lib/useAppearance";
import { QuickTuning } from "./QuickTuning";

const OVERLAY_KEY = ["overlay"] as const;
const CLOCK_INTERVAL_MS = 30_000;
const SECONDS_PER_MINUTE = 60;
const ARRIVE_MS = 260;

function hide() {
  void api.hideOverlay();
}

/** The overlay window shown over a running game: playtime, friends, clips and screenshots. */
export function Overlay({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  useAppearance(settings, useThemes().data);
  const overlay = useQuery({
    queryKey: OVERLAY_KEY,
    queryFn: api.getOverlayState,
    // The window is reused: each time it shows, the game and friends may have changed.
    refetchOnWindowFocus: true,
    staleTime: 0,
  });
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") hide();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  const panelRef = useRef<HTMLElement>(null);
  // The window is hidden and shown, never remounted, so the panel arrives each
  // time it shows. It starts half visible: the last frame drawn may show first,
  // and a panel that blinks out over a game is worse than none moving.
  useEffect(() => {
    const arrive = () => {
      if (document.visibilityState !== "visible" || isMotionReduced()) return;
      panelRef.current?.animate([{ opacity: 0.5, transform: "translateX(-16px)" }, {}], {
        duration: ARRIVE_MS,
        easing: EASE_OUT_SOFT,
      });
    };
    arrive();
    document.addEventListener("visibilitychange", arrive);
    return () => document.removeEventListener("visibilitychange", arrive);
  }, []);
  useEffect(() => installKeyboardNavigation(), []);
  useEffect(() => installGamepadNavigation({ onBack: hide }), []);

  return (
    <div className="flex h-full items-start p-8">
      <section
        ref={panelRef}
        aria-labelledby="overlay-title"
        className="flex w-96 flex-col gap-6 rounded-lg border border-border bg-canvas/95 p-6 shadow-lg"
      >
        {overlay.isPending && <Skeleton className="h-24" />}
        {overlay.isLoadingError && (
          <QueryError error={overlay.error} onRetry={() => void overlay.refetch()} />
        )}
        {overlay.data !== undefined && !overlay.data && (
          <p className="fade-in text-fg-muted">{t("overlay-no-game")}</p>
        )}
        {overlay.data && <Session overlay={overlay.data} canClip={settings.clips_enabled} />}
        <Friends />
        <Button variant="secondary" icon={X} className="self-start" onClick={hide}>
          {t("overlay-close")}
        </Button>
      </section>
    </div>
  );
}

function useNow() {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), CLOCK_INTERVAL_MS);
    return () => window.clearInterval(timer);
  }, []);
  return now;
}

function Session({ overlay, canClip }: { overlay: OverlayState; canClip: boolean }) {
  const { locale, t } = useI18n();
  const now = useNow();
  const minutes = Math.max(0, Math.floor((now / 1000 - overlay.started_at) / SECONDS_PER_MINUTE));
  const client = useQueryClient();
  const clip = useMutation({ mutationFn: api.saveClip });
  const screenshot = useMutation({ mutationFn: api.takeScreenshot });
  const state = useMutation({
    mutationFn: (isSave: boolean) => api.sendQuickState(overlay.game_id, isSave),
  });
  const power = useMutation({
    mutationFn: (isOn: boolean) => api.setQuickPower(overlay.game_id, isOn),
    onSettled: () => void client.invalidateQueries({ queryKey: OVERLAY_KEY }),
  });
  const [isQuitting, setIsQuitting] = useState(false);
  const quit = useMutation({
    mutationFn: () => api.stopGame(overlay.game_id),
    onSuccess: hide,
  });
  const menu = overlay.quick_menu;
  const error = clip.error ?? screenshot.error ?? state.error ?? power.error ?? quit.error;
  return (
    <div className="fade-in flex flex-col gap-4">
      <div>
        <h1 id="overlay-title" className="font-semibold text-fg text-lg">
          {overlay.title}
        </h1>
        <p className="text-fg-muted tabular-nums">
          {t("overlay-playing-for", { time: formatPlaytime(locale, minutes) })}
        </p>
      </div>
      <div className="flex flex-wrap gap-2">
        {canClip && (
          <Button
            variant="secondary"
            icon={Clapperboard}
            isLoading={clip.isPending}
            onClick={() => clip.mutate()}
          >
            {t("overlay-save-clip")}
          </Button>
        )}
        <Button
          variant="secondary"
          icon={Camera}
          isLoading={screenshot.isPending}
          onClick={() => screenshot.mutate()}
        >
          {t("overlay-screenshot")}
        </Button>
        {menu.can_use_states && (
          <>
            <Button
              variant="secondary"
              icon={Download}
              isLoading={state.isPending && state.variables === true}
              onClick={() => state.mutate(true)}
            >
              {t("overlay-save-state")}
            </Button>
            <Button
              variant="secondary"
              icon={Upload}
              isLoading={state.isPending && state.variables === false}
              onClick={() => state.mutate(false)}
            >
              {t("overlay-load-state")}
            </Button>
          </>
        )}
      </div>
      {menu.can_set_power && (
        <Switch
          label={t("overlay-performance-power")}
          description={t("overlay-performance-power-hint")}
          checked={power.isPending ? (power.variables ?? false) : menu.is_power_boosted}
          disabled={power.isPending}
          onChange={(checked) => power.mutate(checked)}
        />
      )}
      <QuickTuning gameId={overlay.game_id} menu={menu} queryKey={OVERLAY_KEY} />
      {isQuitting ? (
        <div className="fade-in flex flex-wrap items-center gap-2">
          <Button
            variant="danger"
            icon={Power}
            isLoading={quit.isPending}
            onClick={() => quit.mutate()}
          >
            {t("overlay-quit-confirm")}
          </Button>
          <Button variant="ghost" onClick={() => setIsQuitting(false)}>
            {t("action-cancel")}
          </Button>
        </div>
      ) : (
        <Button
          variant="ghost"
          icon={Power}
          className="fade-in self-start"
          onClick={() => setIsQuitting(true)}
        >
          {t("overlay-quit")}
        </Button>
      )}
      {state.isSuccess && (
        <p role="status" className="reveal-in flex items-center gap-2 text-fg">
          <CircleCheck aria-hidden size={16} className="land-in text-success" />
          {t(state.variables ? "overlay-state-saved" : "overlay-state-loaded")}
        </p>
      )}
      {clip.isSuccess && (
        <p role="status" className="reveal-in flex items-center gap-2 text-fg">
          <CircleCheck aria-hidden size={16} className="land-in text-success" />
          {t("overlay-clip-saved")}
        </p>
      )}
      {error && (
        <p role="alert" className="reveal-in text-danger">
          {describeError(t, error)}
        </p>
      )}
    </div>
  );
}

function presenceLabel(t: ReturnType<typeof useI18n>["t"], person: Person): string {
  const presence = person.presence;
  if (presence?.state === "playing" && presence.game) {
    return t("presence-playing", { title: presence.game.title });
  }
  return t(presence?.state === "away" ? "presence-away" : "presence-online");
}

function Friends() {
  const { t } = useI18n();
  const depot = useDepotStatus();
  const isLinked = depot.data?.is_linked ?? false;
  const people = useQuery({
    queryKey: keys.people,
    queryFn: api.getPeople,
    enabled: isLinked,
    refetchOnWindowFocus: true,
  });
  if (depot.data !== undefined && !isLinked) return null;
  const online = people.data?.friends.filter((person) => person.presence !== null) ?? [];
  return (
    <section aria-labelledby="overlay-friends" className="flex flex-col gap-2">
      <h2 id="overlay-friends" className="font-semibold text-fg">
        {t("overlay-friends")}
      </h2>
      {(depot.isPending || people.isPending) && <Skeleton className="h-12" />}
      {people.isLoadingError && (
        <QueryError error={people.error} onRetry={() => void people.refetch()} />
      )}
      {people.data !== undefined && online.length === 0 && (
        <p className="fade-in text-fg-muted">{t("overlay-no-friends")}</p>
      )}
      {online.length > 0 && (
        <ul className="flex flex-col gap-1">
          {online.map((person) => (
            <li key={person.id} className="fade-in flex items-baseline justify-between gap-3">
              <span className="truncate text-fg">{person.display_name}</span>
              <span className="truncate text-fg-muted text-sm">{presenceLabel(t, person)}</span>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
