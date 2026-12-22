import type { GameSystemSettings as Settings } from "@patina/bindings/GameSystemSettings";
import { Field, Select, Skeleton, Switch } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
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
  const settings = useQuery({
    queryKey: keys.gameSystemSettings(gameId),
    queryFn: () => api.getGameSystemSettings(gameId),
  });
  const save = useMutation({
    mutationFn: (next: Settings) => api.setGameSystemSettings(gameId, next),
    onSuccess: (saved) => client.setQueryData(keys.gameSystemSettings(gameId), saved),
  });

  if (capabilities.isPending || settings.isPending) return <Skeleton className="h-24" />;
  if (capabilities.isError) {
    return <QueryError error={capabilities.error} onRetry={() => void capabilities.refetch()} />;
  }
  if (settings.isError) {
    return <QueryError error={settings.error} onRetry={() => void settings.refetch()} />;
  }
  const { modes, can_set_hdr, can_set_power } = capabilities.data;
  const current = settings.data;
  const change = (patch: Partial<Settings>) => save.mutate({ ...current, ...patch });
  const modeKey = (mode: Settings["mode"]) =>
    mode ? `${mode.width}x${mode.height}@${mode.refresh_hz}` : KEEP;
  const hasNothing = modes.length === 0 && !can_set_hdr && !can_set_power;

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
      {save.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, save.error)}
        </p>
      )}
    </div>
  );
}
