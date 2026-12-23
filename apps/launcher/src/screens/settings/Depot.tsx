import type { DepotStatus } from "@patina/bindings/DepotStatus";
import type { Settings } from "@patina/bindings/Settings";
import { Badge, Button, cx, Dialog, Field, Input, Select, Skeleton, Switch } from "@patina/ui";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import {
  AtSign,
  BellRing,
  CalendarClock,
  CircleAlert,
  CirclePause,
  CloudDownload,
  Gauge,
  Images,
  Inbox,
  Link,
  Link2,
  Link2Off,
  LockKeyhole,
  LogIn,
  MessageSquare,
  Network,
  RefreshCw,
  Save,
  Server,
  Share2,
  TriangleAlert,
  UserPlus,
} from "lucide-react";
import { useState } from "react";
import { describeError, QueryError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import { formatBytes, formatRelativeTime } from "../../lib/format";
import { api } from "../../lib/ipc";
import { keys, useDepotStatus, useUpdateSettings } from "../../lib/queries";
import { ErrorLine, Reveal, useChanged } from "./motion";

const MINUTES_PER_HOUR = 60;
const BYTES_PER_KIB = 1024;
const HOURS = Array.from({ length: 24 }, (_, hour) => hour);
/** KiB per second; 0 means no limit. */
const SPEED_LIMITS = [0, 1024, 5 * 1024, 10 * 1024, 25 * 1024, 50 * 1024];

/** Linking a Depot and the schedule for its background downloads. */
export function Depot({ settings, isChild }: { settings: Settings; isChild: boolean }) {
  const { t } = useI18n();
  const status = useDepotStatus();
  const hasLinkChanged = useChanged(status.data?.is_linked);

  return (
    <div className="flex flex-col gap-10">
      <section aria-labelledby="depot-link-heading" className="flex flex-col gap-4">
        <h3 id="depot-link-heading" className="font-semibold text-fg">
          {t("depot-link-heading")}
        </h3>
        {status.isPending && <Skeleton className="h-32" />}
        {status.isLoadingError && (
          <QueryError error={status.error} onRetry={() => void status.refetch()} />
        )}
        {status.data &&
          (status.data.is_linked ? (
            <LinkedDepot
              status={status.data}
              isChild={isChild}
              className={cx(hasLinkChanged && "reveal-in")}
            />
          ) : isChild ? (
            <p className="text-fg-muted">{t("depot-child-not-allowed")}</p>
          ) : (
            <div className={cx("flex flex-col gap-8", hasLinkChanged && "reveal-in")}>
              <LinkForm />
              <DiscordSignIn />
            </div>
          ))}
      </section>
      <DownloadSchedule settings={settings} />
      <LanSharing settings={settings} />
      <DesktopNotifications settings={settings} />
    </div>
  );
}

/** Serving installed Depot games to other launchers on the network. */
function LanSharing({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  const update = useUpdateSettings();
  return (
    <section aria-labelledby="lan-heading" className="flex flex-col gap-4">
      <div className="flex flex-col gap-1">
        <h3 id="lan-heading" className="font-semibold text-fg">
          {t("settings-lan")}
        </h3>
        <p className="text-fg-muted">{t("settings-lan-hint")}</p>
      </div>
      <Switch
        icon={Share2}
        label={t("settings-lan-sharing")}
        description={t("settings-lan-sharing-hint")}
        checked={settings.lan_sharing}
        onChange={(checked) => update.mutate({ ...settings, lan_sharing: checked })}
      />
      <Reveal when={settings.lan_sharing}>
        <Field icon={Network} label={t("settings-lan-scope")}>
          {(id) => (
            <Select
              id={id}
              value={settings.lan_scope}
              onChange={(value) =>
                update.mutate({ ...settings, lan_scope: value as Settings["lan_scope"] })
              }
              options={[
                { value: "own_devices", label: t("settings-lan-scope-own_devices") },
                { value: "depot_people", label: t("settings-lan-scope-depot_people") },
              ]}
            />
          )}
        </Field>
      </Reveal>
      <ErrorLine error={update.error} />
    </section>
  );
}

/** Which notifications also reach the desktop. The bell keeps them all. */
function DesktopNotifications({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  const update = useUpdateSettings();
  return (
    <section aria-labelledby="notifications-heading" className="flex flex-col gap-4">
      <div className="flex flex-col gap-1">
        <h3 id="notifications-heading" className="font-semibold text-fg">
          {t("settings-notifications")}
        </h3>
        <p className="text-fg-muted">{t("settings-notifications-hint")}</p>
      </div>
      <Switch
        icon={Inbox}
        label={t("settings-notify-requests")}
        description={t("settings-notify-requests-hint")}
        checked={settings.notify_requests}
        onChange={(checked) => update.mutate({ ...settings, notify_requests: checked })}
      />
      <Switch
        icon={BellRing}
        label={t("settings-notify-updates")}
        description={t("settings-notify-updates-hint")}
        checked={settings.notify_updates}
        onChange={(checked) => update.mutate({ ...settings, notify_updates: checked })}
      />
      <Switch
        icon={Save}
        label={t("settings-sync-saves")}
        description={t("settings-sync-saves-hint")}
        checked={settings.sync_saves}
        onChange={(checked) => update.mutate({ ...settings, sync_saves: checked })}
      />
      <Switch
        icon={Images}
        label={t("settings-sync-screenshots")}
        description={t("settings-sync-screenshots-hint")}
        checked={settings.sync_screenshots}
        onChange={(checked) => update.mutate({ ...settings, sync_screenshots: checked })}
      />
      <Switch
        icon={TriangleAlert}
        label={t("settings-notify-alerts")}
        description={t("settings-notify-alerts-hint")}
        checked={settings.notify_alerts}
        onChange={(checked) => update.mutate({ ...settings, notify_alerts: checked })}
      />
      <Switch
        icon={UserPlus}
        label={t("settings-notify-friends")}
        description={t("settings-notify-friends-hint")}
        checked={settings.notify_friends}
        onChange={(checked) => update.mutate({ ...settings, notify_friends: checked })}
      />
      <Switch
        icon={MessageSquare}
        label={t("settings-notify-chat")}
        description={t("settings-notify-chat-hint")}
        checked={settings.notify_chat}
        onChange={(checked) => update.mutate({ ...settings, notify_chat: checked })}
      />
      <ErrorLine error={update.error} />
    </section>
  );
}

function useLink(onLinked?: () => void) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (link: string) => api.linkDepot(link),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: keys.depot });
      void client.invalidateQueries({ queryKey: keys.games });
      onLinked?.();
    },
  });
}

export function LinkForm({ onLinked }: { onLinked?: () => void }) {
  const { t } = useI18n();
  const [text, setText] = useState("");
  const link = useLink(() => {
    setText("");
    onLinked?.();
  });
  return (
    <form
      className="flex flex-col gap-3"
      onSubmit={(event) => {
        event.preventDefault();
        if (text.trim()) link.mutate(text.trim());
      }}
    >
      <p className="text-fg-muted">{t("depot-link-help")}</p>
      <Field icon={Link} label={t("depot-link-label")}>
        {(id) => (
          <Input
            id={id}
            value={text}
            // The link holds the key: masked like a password, so it never shows on screen.
            type="password"
            autoComplete="off"
            spellCheck={false}
            placeholder="patina://depot/link?..."
            onChange={(event) => setText(event.target.value)}
          />
        )}
      </Field>
      <div className="flex items-center gap-3">
        <Button type="submit" icon={Link2} isLoading={link.isPending} disabled={!text.trim()}>
          {t("action-link-depot")}
        </Button>
        {link.isError && (
          <span role="alert" className="reveal-in flex items-center gap-2 text-danger">
            <CircleAlert aria-hidden size={16} />
            {describeError(t, link.error)}
          </span>
        )}
      </div>
    </form>
  );
}

/** Linking by signing in with Discord, on a Depot whose owner set it up. */
function DiscordSignIn() {
  const { t } = useI18n();
  const [address, setAddress] = useState("https://");
  const start = useMutation({ mutationFn: (url: string) => api.startDiscordLogin(url) });
  const url = address.trim();
  const canStart = url.startsWith("https://") && url.length > "https://".length;
  return (
    <form
      aria-labelledby="discord-sign-in-heading"
      className="flex flex-col gap-3"
      onSubmit={(event) => {
        event.preventDefault();
        if (canStart) start.mutate(url);
      }}
    >
      <h4 id="discord-sign-in-heading" className="font-semibold text-fg">
        {t("discord-sign-in-heading")}
      </h4>
      <p className="text-fg-muted">{t("discord-sign-in-help")}</p>
      <Field icon={AtSign} label={t("discord-sign-in-address")}>
        {(id) => (
          <Input
            id={id}
            value={address}
            inputMode="url"
            autoComplete="url"
            spellCheck={false}
            placeholder="https://depot.example.org"
            onChange={(event) => {
              start.reset();
              setAddress(event.target.value);
            }}
          />
        )}
      </Field>
      <div className="flex flex-wrap items-center gap-3">
        <Button type="submit" icon={LogIn} isLoading={start.isPending} disabled={!canStart}>
          {t("action-sign-in-discord")}
        </Button>
        {start.isSuccess && (
          <span className="reveal-in text-fg-muted">{t("discord-sign-in-waiting")}</span>
        )}
        {start.isError && (
          <span role="alert" className="reveal-in flex items-center gap-2 text-danger">
            <CircleAlert aria-hidden size={16} />
            {describeError(t, start.error)}
          </span>
        )}
      </div>
    </form>
  );
}

function LinkedDepot({
  status,
  isChild,
  className,
}: {
  status: DepotStatus;
  isChild: boolean;
  className?: string;
}) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const [isConfirming, setIsConfirming] = useState(false);
  const sync = useMutation({
    mutationFn: api.syncDepot,
    onSettled: () => client.invalidateQueries({ queryKey: keys.depot }),
  });
  const unlink = useMutation({
    mutationFn: api.unlinkDepot,
    onSuccess: () => {
      setIsConfirming(false);
      void client.invalidateQueries({ queryKey: keys.depot });
      void client.invalidateQueries({ queryKey: keys.games });
    },
  });

  return (
    <div
      className={cx(
        "flex flex-col gap-4 rounded-lg border border-border bg-surface/85 p-4",
        className,
      )}
    >
      <div className="flex items-start gap-3">
        <Server aria-hidden size={20} className="mt-0.5 shrink-0 text-accent" />
        <div className="min-w-0 flex-1">
          <p className="font-semibold text-fg">{status.depot_name}</p>
          <p className="truncate text-fg-muted">{status.url}</p>
          <p className="text-fg-muted">
            {t("depot-signed-in-as", { name: status.display_name ?? status.username ?? "" })}
          </p>
        </div>
        {status.is_pinned && <Badge icon={LockKeyhole}>{t("depot-pinned")}</Badge>}
      </div>
      <p className="text-fg-subtle text-sm">
        {status.synced_at === null
          ? t("depot-never-synced")
          : t("depot-synced", { when: formatRelativeTime(locale, status.synced_at) })}
      </p>
      <div className="flex flex-wrap items-center gap-3">
        <Button icon={RefreshCw} isLoading={sync.isPending} onClick={() => sync.mutate()}>
          {t("action-sync-depot")}
        </Button>
        {!isChild && (
          <Button variant="ghost" icon={Link2Off} onClick={() => setIsConfirming(true)}>
            {t("action-unlink-depot")}
          </Button>
        )}
        {sync.isSuccess && (
          <span className="reveal-in text-fg-muted">
            {t("depot-sync-done", { count: sync.data })}
          </span>
        )}
        {sync.isError && (
          <span role="alert" className="reveal-in text-danger">
            {describeError(t, sync.error)}
          </span>
        )}
      </div>
      <Dialog
        isOpen={isConfirming}
        title={t("depot-unlink-title")}
        closeLabel={t("action-close")}
        onClose={() => setIsConfirming(false)}
        footer={
          <>
            <Button variant="ghost" data-autofocus onClick={() => setIsConfirming(false)}>
              {t("action-cancel")}
            </Button>
            <Button
              variant="danger"
              icon={Link2Off}
              isLoading={unlink.isPending}
              onClick={() => unlink.mutate()}
            >
              {t("action-unlink-depot")}
            </Button>
          </>
        }
      >
        <p className="text-fg-muted">{t("depot-unlink-description")}</p>
        {unlink.isError && (
          <p role="alert" className="reveal-in mt-3 text-danger">
            {describeError(t, unlink.error)}
          </p>
        )}
      </Dialog>
    </div>
  );
}

function DownloadSchedule({ settings }: { settings: Settings }) {
  const { locale, t } = useI18n();
  const update = useUpdateSettings();
  const hourOptions = HOURS.map((hour) => ({
    value: String(hour * MINUTES_PER_HOUR),
    label: new Intl.DateTimeFormat(locale, {
      hour: "numeric",
      minute: "2-digit",
      timeZone: "UTC",
    }).format(Date.UTC(2000, 0, 1, hour)),
  }));
  // A limit set elsewhere still shows as itself, never as "No limit".
  const limits = SPEED_LIMITS.includes(settings.download_speed_limit)
    ? SPEED_LIMITS
    : [...SPEED_LIMITS, settings.download_speed_limit].sort((a, b) => a - b);
  const limitOptions = limits.map((limit) => ({
    value: String(limit),
    label:
      limit === 0
        ? t("download-no-limit")
        : t("download-speed", { speed: formatBytes(locale, limit * BYTES_PER_KIB) }),
  }));
  const isAnyTime = settings.download_window_start === settings.download_window_end;

  return (
    <section aria-labelledby="download-schedule-heading" className="flex flex-col gap-6">
      <div>
        <h3 id="download-schedule-heading" className="font-semibold text-fg">
          {t("download-schedule-heading")}
        </h3>
        <p className="mt-1 text-fg-muted">{t("download-schedule-help")}</p>
      </div>
      <div className="flex flex-wrap gap-6">
        <Field icon={CalendarClock} label={t("download-window-start")}>
          {(id) => (
            <Select
              id={id}
              options={hourOptions}
              value={String(settings.download_window_start)}
              onChange={(value) =>
                update.mutate({ ...settings, download_window_start: Number(value) })
              }
            />
          )}
        </Field>
        <Field icon={CalendarClock} label={t("download-window-end")}>
          {(id) => (
            <Select
              id={id}
              options={hourOptions}
              value={String(settings.download_window_end)}
              onChange={(value) =>
                update.mutate({ ...settings, download_window_end: Number(value) })
              }
            />
          )}
        </Field>
      </div>
      <Reveal when={isAnyTime}>
        <p className="text-fg-muted">{t("download-window-any-time")}</p>
      </Reveal>
      <Switch
        icon={CloudDownload}
        label={t("setting-predownload-updates")}
        description={t("setting-predownload-updates-help")}
        checked={settings.predownload_updates}
        onChange={(checked) => update.mutate({ ...settings, predownload_updates: checked })}
      />
      <Switch
        icon={CirclePause}
        label={t("setting-pause-while-playing")}
        description={t("setting-pause-while-playing-help")}
        checked={settings.pause_downloads_while_playing}
        onChange={(checked) =>
          update.mutate({ ...settings, pause_downloads_while_playing: checked })
        }
      />
      <Field
        icon={Gauge}
        label={t("download-speed-limit")}
        description={t("download-speed-limit-help")}
      >
        {(id) => (
          <Select
            id={id}
            options={limitOptions}
            value={String(settings.download_speed_limit)}
            onChange={(value) =>
              update.mutate({ ...settings, download_speed_limit: Number(value) })
            }
          />
        )}
      </Field>
      <ErrorLine error={update.error} />
    </section>
  );
}
