import type { GameSystemSettings as Settings } from "@patina/bindings/GameSystemSettings";
import { Field, Select, Skeleton, Switch } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import { FPS_CAPS, powerChoices } from "../lib/tuning";
import { describeError, QueryError } from "./ErrorMessage";

const KEEP = "keep";

/** Display mode, HDR and power profile while this game runs, put back when it ends. */
export function GameSystemSettings({ gameId }: { gameId: string }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const capabilities = useQuery({
    queryKey: keys.systemCapabilities,
    queryFn: api.getSystemCapabilities,
    staleTime: Number.POSITIVE_INFINITY,
  });
  const tools = useQuery({
    queryKey: keys.performanceTools,
    queryFn: api.getPerformanceTools,
  });
  const settings = useQuery({
    queryKey: keys.gameSystemSettings(gameId),
    queryFn: () => api.getGameSystemSettings(gameId),
  });
  const save = useMutation({
    mutationFn: (next: Settings) => api.setGameSystemSettings(gameId, next),
    onSuccess: (saved) => client.setQueryData(keys.gameSystemSettings(gameId), saved),
  });

  if (capabilities.isPending || settings.isPending) return <Skeleton className="h-24" />;
  if (capabilities.isLoadingError) {
    return <QueryError error={capabilities.error} onRetry={() => void capabilities.refetch()} />;
  }
  if (settings.isLoadingError) {
    return <QueryError error={settings.error} onRetry={() => void settings.refetch()} />;
  }
  const { modes, can_set_hdr, can_set_power, power_limit } = capabilities.data;
  // MangoHud caps the frame rate; it loads for a game with a cap.
  const canCapFps = tools.data?.is_supported === true && tools.data.mangohud.kind !== "missing";
  const current = settings.data;
  const change = (patch: Partial<Settings>) => save.mutate({ ...current, ...patch });
  const modeKey = (mode: Settings["mode"]) =>
    mode ? `${mode.width}x${mode.height}@${mode.refresh_hz}` : KEEP;
  const hasNothing =
    modes.length === 0 && !can_set_hdr && !can_set_power && !power_limit && !canCapFps;

  if (hasNothing) return <p className="text-fg-muted">{t("system-unavailable")}</p>;

  return (
    <div className="flex max-w-xl flex-col gap-4">
      <p className="text-fg-muted text-sm">{t("system-description")}</p>
      {modes.length > 0 && (
        <Field label={t("system-mode")}>
          {(id) => (
            <Select
              id={id}
              value={modeKey(current.mode)}
              onChange={(value) =>
                change({ mode: modes.find((mode) => modeKey(mode) === value) ?? null })
              }
              options={[
                { value: KEEP, label: t("system-mode-keep") },
                ...modes.map((mode) => ({
                  value: modeKey(mode),
                  label: t("system-mode-option", {
                    width: mode.width,
                    height: mode.height,
                    refresh: mode.refresh_hz,
                  }),
                })),
              ]}
            />
          )}
        </Field>
      )}
      {can_set_hdr && (
        <Field label={t("system-hdr")}>
          {(id) => (
            <Select
              id={id}
              value={current.hdr === null ? KEEP : current.hdr ? "on" : "off"}
              onChange={(value) => change({ hdr: value === KEEP ? null : value === "on" })}
              options={[
                { value: KEEP, label: t("system-hdr-keep") },
                { value: "on", label: t("system-hdr-on") },
                { value: "off", label: t("system-hdr-off") },
              ]}
            />
          )}
        </Field>
      )}
      {can_set_power && (
        <Switch
          label={t("system-power")}
          description={t("system-power-hint")}
          checked={current.performance_power}
          onChange={(checked) => change({ performance_power: checked })}
        />
      )}
      {power_limit && (
        <Field label={t("system-power-limit")} description={t("system-power-limit-hint")}>
          {(id) => (
            <Select
              id={id}
              value={current.power_limit_watts === null ? KEEP : String(current.power_limit_watts)}
              onChange={(value) =>
                change({ power_limit_watts: value === KEEP ? null : Number(value) })
              }
              options={[
                { value: KEEP, label: t("system-power-limit-keep") },
                ...powerChoices(power_limit.min_watts, power_limit.max_watts).map((watts) => ({
                  value: String(watts),
                  label: t("overlay-power-limit-value", { watts }),
                })),
              ]}
            />
          )}
        </Field>
      )}
      {canCapFps && (
        <Field label={t("overlay-fps-limit")} description={t("system-fps-limit-hint")}>
          {(id) => (
            <Select
              id={id}
              value={current.fps_limit === null ? KEEP : String(current.fps_limit)}
              onChange={(value) => change({ fps_limit: value === KEEP ? null : Number(value) })}
              options={[
                { value: KEEP, label: t("overlay-fps-limit-off") },
                ...FPS_CAPS.map((cap) => ({
                  value: String(cap),
                  label: t("overlay-fps-limit-value", { fps: cap }),
                })),
              ]}
            />
          )}
        </Field>
      )}
      {save.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, save.error)}
        </p>
      )}
    </div>
  );
}
