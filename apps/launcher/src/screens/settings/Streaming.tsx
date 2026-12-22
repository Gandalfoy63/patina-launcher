import { Badge, Button, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleCheck, CircleSlash, MonitorPlay, Trash2 } from "lucide-react";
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

export function StreamingSettings() {
  return (
    <div className="flex flex-col gap-10">
      <SunshineSettings />
    </div>
  );
}
