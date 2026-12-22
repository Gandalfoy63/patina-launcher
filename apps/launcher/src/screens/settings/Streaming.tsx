import { Badge, Button, EmptyState, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleCheck, CircleSlash, Monitor, MonitorPlay, Power, Trash2 } from "lucide-react";
import { describeError, QueryError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import { api } from "../../lib/ipc";
import { keys } from "../../lib/queries";

/** Moonlight sees Patina's installed games through Sunshine on this PC. */
function SunshineSettings() {
  const { t } = useI18n();
  const client = useQueryClient();
  const status = useQuery({ queryKey: keys.sunshine, queryFn: api.getSunshineStatus });
  const applied = (next: Awaited<ReturnType<typeof api.getSunshineStatus>>) =>
    client.setQueryData(keys.sunshine, next);
  const register = useMutation({ mutationFn: api.registerSunshineGames, onSuccess: applied });
  const unregister = useMutation({ mutationFn: api.unregisterSunshineGames, onSuccess: applied });
  const error = register.error ?? unregister.error;

  return (
    <section aria-labelledby="sunshine-heading" className="flex max-w-xl flex-col gap-3">
      <h3 id="sunshine-heading" className="font-semibold text-fg">
        {t("sunshine-heading")}
      </h3>
      <p className="text-fg-muted text-sm">{t("sunshine-description")}</p>
      {status.isPending && <Skeleton className="h-10" />}
      {status.isError && <QueryError error={status.error} onRetry={() => void status.refetch()} />}
      {status.data && !status.data.is_found && (
        <Badge tone="neutral" icon={CircleSlash}>
          {t("sunshine-not-found")}
        </Badge>
      )}
      {status.data?.is_found && (
        <>
          <Badge tone={status.data.registered > 0 ? "success" : "neutral"} icon={CircleCheck}>
            {t("sunshine-registered", { count: status.data.registered })}
          </Badge>
          <div className="flex flex-wrap gap-2">
            <Button
              icon={MonitorPlay}
              isLoading={register.isPending}
              onClick={() => register.mutate()}
            >
              {t("sunshine-register")}
            </Button>
            {status.data.registered > 0 && (
              <Button
                variant="ghost"
                icon={Trash2}
                isLoading={unregister.isPending}
                onClick={() => unregister.mutate()}
              >
                {t("sunshine-unregister")}
              </Button>
            )}
          </div>
          <p className="text-fg-subtle text-sm">{t("sunshine-restart-hint")}</p>
        </>
      )}
      {error && (
        <p role="alert" className="text-danger">
          {describeError(t, error)}
        </p>
      )}
    </section>
  );
}

/** Wake another of the person's PCs before streaming from it. */
function WakeSettings() {
  const { t } = useI18n();
  const devices = useQuery({ queryKey: keys.myDevices, queryFn: api.listMyDevices, retry: false });
  const wake = useMutation({ mutationFn: (keyId: number) => api.wakeDevice(keyId) });
  const others = devices.data?.filter((device) => !device.is_this_device) ?? [];

  return (
    <section aria-labelledby="wake-heading" className="flex max-w-xl flex-col gap-3">
      <h3 id="wake-heading" className="font-semibold text-fg">
        {t("wake-heading")}
      </h3>
      <p className="text-fg-muted text-sm">{t("wake-description")}</p>
      {devices.isPending && <Skeleton className="h-16" />}
      {devices.isError && (
        <QueryError error={devices.error} onRetry={() => void devices.refetch()} />
      )}
      {devices.data && others.length === 0 && <EmptyState icon={Monitor} title={t("wake-empty")} />}
      {others.length > 0 && (
        <ul className="flex flex-col divide-y divide-border rounded-md border border-border">
          {others.map((device) => (
            <li key={device.key_id} className="flex items-center gap-3 p-3">
              <Monitor aria-hidden size={16} className="shrink-0 text-fg-muted" />
              <span className="min-w-0 flex-1 truncate text-fg">{device.name}</span>
              {device.can_wake ? (
                <Button
                  variant="secondary"
                  size="sm"
                  icon={Power}
                  isLoading={wake.isPending && wake.variables === device.key_id}
                  onClick={() => wake.mutate(device.key_id)}
                >
                  {t("wake-action")}
                </Button>
              ) : (
                <span className="text-fg-subtle text-sm">{t("wake-unavailable")}</span>
              )}
            </li>
          ))}
        </ul>
      )}
      {wake.isSuccess && (
        <p role="status" className="text-fg-muted text-sm">
          {t("wake-sent")}
        </p>
      )}
      {wake.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, wake.error)}
        </p>
      )}
    </section>
  );
}

export function StreamingSettings() {
  return (
    <div className="flex flex-col gap-10">
      <SunshineSettings />
      <WakeSettings />
    </div>
  );
}
