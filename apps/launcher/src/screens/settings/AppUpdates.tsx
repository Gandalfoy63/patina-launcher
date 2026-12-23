import type { AppUpdateState } from "@patina/bindings/AppUpdateState";
import type { AppUpdateStatus } from "@patina/bindings/AppUpdateStatus";
import type { Settings } from "@patina/bindings/Settings";
import type { UpdateChannel } from "@patina/bindings/UpdateChannel";
import { Button, Field, Select, Skeleton, Switch } from "@patina/ui";
import {
  CircleAlert,
  CircleCheck,
  Clock,
  Download,
  GitBranch,
  LoaderCircle,
  Package,
  RefreshCw,
  RotateCw,
  Wrench,
} from "lucide-react";
import { QueryError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import {
  describeFailure,
  useAppUpdate,
  useAppUpdateAction,
  useAppUpdateCheck,
} from "../../lib/appUpdate";
import { api } from "../../lib/ipc";
import { useUpdateSettings } from "../../lib/queries";
import { ErrorLine } from "./motion";

const CHANNELS: UpdateChannel[] = ["stable", "beta"];

/** Updating Patina itself: channel, automatic checks, and what the update prompt shows. */
export function AppUpdates({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  const update = useUpdateSettings();
  const check = useAppUpdateCheck(settings.update_channel);
  const status = useAppUpdate();
  // An update that already runs, or waits for an answer, is shown without a check.
  const isAnswered = check.isSuccess || (status.data && status.data.state.kind !== "idle");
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
      {!isAnswered && check.isPending && <Skeleton className="h-10" />}
      {!isAnswered && check.isError && (
        <QueryError error={check.error} onRetry={() => void check.refetch()} />
      )}
      {isAnswered && status.data && (
        <UpdateState
          status={status.data}
          isChecking={check.isFetching}
          onCheck={() => void check.refetch()}
        />
      )}
      <ErrorLine error={update.error} />
    </section>
  );
}

function UpdateState({
  status,
  isChecking,
  onCheck,
}: {
  status: AppUpdateStatus;
  isChecking: boolean;
  onCheck: () => void;
}) {
  const { t, locale } = useI18n();
  const install = useAppUpdateAction(() => api.installAppUpdate(false));
  const repair = useAppUpdateAction(api.repairApp);
  const show = useAppUpdateAction(api.showAppUpdate);
  const { state } = status;
  switch (state.kind) {
    case "idle":
    case "repaired":
    case "rolled_back":
      return (
        <div className="fade-in flex flex-wrap items-center gap-3">
          <span className="flex items-center gap-2 text-fg-muted">
            <CircleCheck aria-hidden size={16} className="text-success" />
            {t("app-updates-current")}
          </span>
          <Button variant="ghost" icon={RefreshCw} isLoading={isChecking} onClick={onCheck}>
            {t("action-check-updates")}
          </Button>
        </div>
      );
    case "available":
      return (
        <div className="fade-in flex flex-col gap-3 rounded-lg border border-border bg-surface p-4">
          <p className="font-semibold text-fg">
            {t("app-updates-available", { version: state.version, current: state.current_version })}
          </p>
          {state.has_failed && (
            <p className="flex items-center gap-2 text-warning">
              <CircleAlert aria-hidden size={16} />
              {t("app-updates-failed-before")}
            </p>
          )}
          {state.notes && <p className="whitespace-pre-line text-fg-muted">{state.notes}</p>}
          <Button
            variant="primary"
            icon={Download}
            className="self-start"
            isLoading={install.isPending}
            onClick={() => install.mutate()}
          >
            {t("action-update-now")}
          </Button>
          <ErrorLine error={install.error} />
        </div>
      );
    case "failed":
      return (
        <div className="fade-in flex flex-col gap-3 rounded-lg border border-border bg-surface p-4">
          <p className="flex items-start gap-2 text-fg">
            <CircleAlert aria-hidden size={16} className="mt-0.5 shrink-0 text-danger" />
            {describeFailure(t, locale, state)}
          </p>
          <p className="text-fg-muted">
            {t(state.is_repair ? "app-update-still-missing" : "app-update-unchanged")}
          </p>
          <Button
            icon={RotateCw}
            className="self-start"
            isLoading={install.isPending || repair.isPending}
            onClick={() => (state.is_repair ? repair : install).mutate()}
          >
            {t("action-retry")}
          </Button>
          <ErrorLine error={install.error ?? repair.error} />
        </div>
      );
    case "install_missing":
      return (
        <div className="fade-in flex flex-col gap-3 rounded-lg border border-border bg-surface p-4">
          <p className="flex items-start gap-2 text-fg">
            <CircleAlert aria-hidden size={16} className="mt-0.5 shrink-0 text-danger" />
            {t(state.is_damaged ? "app-update-broken-text" : "app-update-missing-text")}
          </p>
          <Button
            variant="primary"
            icon={Wrench}
            className="self-start"
            isLoading={repair.isPending}
            onClick={() => repair.mutate()}
          >
            {t("action-repair-patina")}
          </Button>
          <ErrorLine error={repair.error} />
        </div>
      );
    default:
      return (
        <div className="fade-in flex flex-wrap items-center gap-3">
          <BusyLine state={state} />
          <Button variant="ghost" isLoading={show.isPending} onClick={() => show.mutate()}>
            {t("action-show-progress")}
          </Button>
          <ErrorLine error={show.error} />
        </div>
      );
  }
}

function BusyLine({ state }: { state: AppUpdateState }) {
  const { t } = useI18n();
  const isWaiting = state.kind === "waiting_for_game";
  const Icon = isWaiting ? Clock : LoaderCircle;
  return (
    <span className="flex items-center gap-2 text-fg-muted">
      <Icon aria-hidden size={16} className={isWaiting ? undefined : "animate-spin"} />
      {t(isWaiting ? "app-update-waiting-title" : "app-update-busy-title")}
    </span>
  );
}

/** For a Patina a package manager installed, which it must not replace itself. */
export function PackagedUpdates() {
  const { t } = useI18n();
  return (
    <section aria-labelledby="app-updates-heading" className="flex flex-col gap-3">
      <h3 id="app-updates-heading" className="font-semibold text-fg">
        {t("app-updates-heading")}
      </h3>
      <p className="flex items-center gap-2 text-fg-muted">
        <Package aria-hidden size={16} />
        {t("app-updates-packaged")}
      </p>
    </section>
  );
}
