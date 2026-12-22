import type { Settings } from "@patina/bindings/Settings";
import type { UpdateChannel } from "@patina/bindings/UpdateChannel";
import { Button, Field, Select, Skeleton, Switch } from "@patina/ui";
import { useMutation, useQuery } from "@tanstack/react-query";
import { CircleAlert, CircleCheck, Download, GitBranch, RefreshCw } from "lucide-react";
import { describeError, QueryError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import { api } from "../../lib/ipc";
import { keys, useUpdateSettings } from "../../lib/queries";

const CHANNELS: UpdateChannel[] = ["stable", "beta"];

/** Updating Patina itself: channel, automatic checks, and installing. */
export function AppUpdates({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  const update = useUpdateSettings();
  const check = useQuery({
    queryKey: [...keys.appUpdate, settings.update_channel],
    queryFn: api.checkAppUpdate,
  });
  const install = useMutation({ mutationFn: api.installAppUpdate });
  return (
    <section aria-labelledby="app-updates-heading" className="flex flex-col gap-4">
      <h3 id="app-updates-heading" className="font-semibold text-fg">
        {t("app-updates-heading")}
      </h3>
      <Field
        icon={GitBranch}
        label={t("app-updates-channel")}
        description={t("app-updates-channel-hint")}
      >
        {(id) => (
          <Select
            id={id}
            value={settings.update_channel}
            options={CHANNELS.map((value) => ({ value, label: t(`app-updates-channel-${value}`) }))}
            onChange={(value) =>
              update.mutate({ ...settings, update_channel: value as UpdateChannel })
            }
          />
        )}
      </Field>
      <Switch
        icon={RefreshCw}
        label={t("app-updates-automatic")}
        checked={settings.check_app_updates}
        onChange={(checked) => update.mutate({ ...settings, check_app_updates: checked })}
      />
      {check.isPending && <Skeleton className="h-10" />}
      {check.isError && <QueryError error={check.error} onRetry={() => void check.refetch()} />}
      {check.isSuccess && !check.data && (
        <div className="flex flex-wrap items-center gap-3">
          <span className="flex items-center gap-2 text-fg-muted">
            <CircleCheck aria-hidden size={16} className="text-success" />
            {t("app-updates-current")}
          </span>
          <Button variant="ghost" icon={RefreshCw} onClick={() => void check.refetch()}>
            {t("action-check-updates")}
          </Button>
        </div>
      )}
      {check.isSuccess && check.data && (
        <div className="flex flex-col gap-3 rounded-lg border border-border bg-surface p-4">
          <p className="font-semibold text-fg">
            {t("app-updates-available", {
              version: check.data.version,
              current: check.data.current_version,
            })}
          </p>
          {check.data.notes && (
            <p className="whitespace-pre-line text-fg-muted">{check.data.notes}</p>
          )}
          <Button
            variant="primary"
            icon={Download}
            className="self-start"
            isLoading={install.isPending}
            onClick={() => install.mutate()}
          >
            {t("action-install-update")}
          </Button>
          {install.isError && (
            <p role="alert" className="flex items-center gap-2 text-danger">
              <CircleAlert aria-hidden size={16} />
              {describeError(t, install.error)}
            </p>
          )}
        </div>
      )}
      {update.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, update.error)}
        </p>
      )}
    </section>
  );
}
