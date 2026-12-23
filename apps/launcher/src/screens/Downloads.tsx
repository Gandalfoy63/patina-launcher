import type { DownloadItem } from "@patina/bindings/DownloadItem";
import type { DownloadProgress } from "@patina/bindings/DownloadProgress";
import type { Platform } from "@patina/bindings/Platform";
import {
  Badge,
  Button,
  cx,
  EmptyState,
  glideList,
  glideSections,
  IconButton,
  Progress,
  Skeleton,
} from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  ArrowDown,
  ArrowUp,
  CircleAlert,
  CircleCheck,
  Clock,
  Download,
  HardDrive,
  Pause,
  Play,
  RotateCcw,
  Server,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Link } from "react-router";
import { BandwidthGraph } from "../components/BandwidthGraph";
import { PlatformIcon } from "../components/BrandIcon";
import { DepotTools } from "../components/DepotTools";
import { describeError, QueryError } from "../components/ErrorMessage";
import { useChangeMotion } from "../components/useChangeMotion";
import { useI18n } from "../i18n/I18nProvider";
import { GRAPH_SAMPLES, useLiveProgress } from "../lib/downloadProgress";
import { formatBytes, formatPlaytime, formatRelativeTime } from "../lib/format";
import { api } from "../lib/ipc";
import { platformLabel } from "../lib/labels";
import { keys, useDepotStatus, useDownloads } from "../lib/queries";
import "./downloads.css";

const SECONDS_PER_MINUTE = 60;
const ACTIVE = new Set(["downloading", "verifying", "installing"]);
const WAITING = new Set(["queued", "paused"]);
/** A download that finished this recently seats into the list; older ones are just there. */
const JUST_FINISHED_MS = 4000;
const DEPOT_SETTINGS_PATH = "/settings?tab=depot";

function useDownloadAction<T>(action: (value: T) => Promise<void>) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: action,
    onSettled: () => client.invalidateQueries({ queryKey: keys.downloads }),
  });
}

const QUOTA_REFRESH_MS = 60_000;

/** The Depot download allowance, shown only when the owner set one. */
function QuotaLine() {
  const { locale, t } = useI18n();
  const quota = useQuery({
    queryKey: keys.depotQuota,
    queryFn: api.getDepotQuota,
    refetchInterval: QUOTA_REFRESH_MS,
  });
  if (quota.isPending || quota.isLoadingError || !quota.data) return null;
  const { used_bytes, quota: allowance } = quota.data;
  const isUsedUp = used_bytes >= allowance.bytes;
  return (
    <p className={isUsedUp ? "flex items-center gap-2 text-warning" : "text-fg-muted"}>
      {isUsedUp && <CircleAlert aria-hidden size={16} />}
      {t(`downloads-quota-${allowance.period}`, {
        used: formatBytes(locale, Math.min(used_bytes, allowance.bytes)),
        total: formatBytes(locale, allowance.bytes),
      })}
      {isUsedUp && ` ${t("downloads-quota-used-up")}`}
    </p>
  );
}

/** Free space per drive once the queue finishes, so a queue that will not fit shows before it fails. */
function SpaceForecast() {
  const { locale, t } = useI18n();
  const forecast = useQuery({
    queryKey: keys.spaceForecast,
    queryFn: api.getSpaceForecast,
    refetchInterval: QUOTA_REFRESH_MS,
  });
  if (forecast.isPending) return <Skeleton className="h-12" />;
  if (forecast.isLoadingError) {
    return (
      <p role="alert" className="reveal-in text-danger">
        {describeError(t, forecast.error)}
      </p>
    );
  }
  const drives = forecast.data.filter((drive) => drive.queued_bytes > 0);
  if (drives.length === 0) return null;
  return (
    <section aria-labelledby="space-forecast-heading" className="flex flex-col gap-2">
      <h2 id="space-forecast-heading" className="font-semibold text-fg">
        {t("downloads-space-heading")}
      </h2>
      <ul className="flex flex-col gap-1">
        {drives.map((drive) => {
          const doesNotFit = drive.free_after_bytes < 0;
          return (
            <li
              key={drive.mount_point}
              className={
                doesNotFit
                  ? "flex items-center gap-2 text-warning"
                  : "flex items-center gap-2 text-fg-muted"
              }
            >
              {doesNotFit ? (
                <CircleAlert aria-hidden size={16} />
              ) : (
                <HardDrive aria-hidden size={16} />
              )}
              <span className="font-mono">{drive.mount_point}</span>
              <span className="tabular-nums">
                {doesNotFit
                  ? t("downloads-space-short", {
                      missing: formatBytes(locale, -drive.free_after_bytes),
                    })
                  : t("downloads-space-after", {
                      queued: formatBytes(locale, drive.queued_bytes),
                      free: formatBytes(locale, drive.free_after_bytes),
                    })}
              </span>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

export function Downloads() {
  const { t } = useI18n();
  const downloads = useDownloads();
  const depot = useDepotStatus();
  const live = useLiveProgress();
  const clear = useDownloadAction(() => api.clearDownloads());

  const items = downloads.data ?? [];
  const current = items.find((item) => ACTIVE.has(item.status));
  const queue = items.filter((item) => WAITING.has(item.status));
  const completed = items.filter((item) => item.status === "completed");
  const failed = items.filter((item) => item.status === "failed");
  const hasFinished = completed.length > 0 || items.some((item) => item.status === "cancelled");
  const pageRef = useRef<HTMLDivElement>(null);

  // Pausing or finishing moves a download to another list and its button
  // goes away: keep keyboard and controller focus on the same download.
  const lastFocusedId = useRef<string | null>(null);
  useEffect(() => {
    const page = pageRef.current;
    if (!page) return;
    const stopGliding = glideSections(page);
    const remember = (event: FocusEvent) => {
      const row = (event.target as HTMLElement).closest<HTMLElement>("[data-download-id]");
      if (row) lastFocusedId.current = row.dataset.downloadId ?? null;
    };
    page.addEventListener("focusin", remember);
    return () => {
      stopGliding?.();
      page.removeEventListener("focusin", remember);
    };
  }, []);
  useEffect(() => {
    const page = pageRef.current;
    if (!page || !downloads.data) return;
    const isFocusLost = !document.activeElement || document.activeElement === document.body;
    if (!isFocusLost) return;
    const row = lastFocusedId.current
      ? page.querySelector(`[data-download-id="${lastFocusedId.current}"]`)
      : null;
    const target =
      row?.querySelector<HTMLElement>("button:not([disabled])") ??
      page.querySelector<HTMLElement>("[data-download-id] button:not([disabled])");
    target?.focus();
  }, [downloads.data]);

  return (
    <div ref={pageRef} className="mx-auto flex max-w-5xl flex-col gap-8 p-8">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <h1 className="font-semibold text-fg text-xl">{t("downloads-title")}</h1>
        <div className="flex items-center gap-2">
          {depot.data?.is_linked && (
            <Link
              to={DEPOT_SETTINGS_PATH}
              className="rounded-md px-3 py-2 text-accent outline-none hover:underline focus-visible:ring-2 focus-visible:ring-focus"
            >
              {t("downloads-schedule-link")}
            </Link>
          )}
          {hasFinished && (
            <Button variant="ghost" isLoading={clear.isPending} onClick={() => clear.mutate()}>
              {t("action-clear-finished")}
            </Button>
          )}
        </div>
      </div>

      {depot.data?.is_linked && <QuotaLine />}
      {(current || queue.length > 0) && <SpaceForecast />}

      {downloads.isPending && (
        <div className="flex flex-col gap-4">
          <Skeleton className="h-48" />
          <Skeleton className="h-16" />
          <Skeleton className="h-16" />
        </div>
      )}
      {downloads.isLoadingError && (
        <QueryError error={downloads.error} onRetry={() => void downloads.refetch()} />
      )}
      {downloads.data !== undefined && items.length === 0 && (
        <EmptyState
          className="mt-8"
          icon={depot.data?.is_linked ? Download : Server}
          title={t("downloads-empty-title")}
          description={
            depot.data?.is_linked
              ? t("downloads-empty-linked", { depot: depot.data.depot_name ?? "" })
              : t("downloads-empty-description")
          }
          action={
            depot.data?.is_linked ? (
              <Link
                to="/library?store=depot"
                className="rounded-md px-3 py-2 text-accent outline-none hover:underline focus-visible:ring-2 focus-visible:ring-focus"
              >
                {t("action-browse-depot")}
              </Link>
            ) : (
              <Link
                to={DEPOT_SETTINGS_PATH}
                className="rounded-md px-3 py-2 text-accent outline-none hover:underline focus-visible:ring-2 focus-visible:ring-focus"
              >
                {t("action-link-depot")}
              </Link>
            )
          }
        />
      )}

      {current && (
        <CurrentDownload
          // The next download is another card: it arrives, and keeps no error of the last one.
          key={current.id}
          item={current}
          progress={live.progress?.id === current.id ? live.progress : null}
          samples={live.progress?.id === current.id ? live.samples : []}
        />
      )}

      {queue.length > 0 && (
        <section aria-labelledby="queue-heading" className="flex flex-col gap-3">
          <h2 id="queue-heading" className="font-semibold text-fg">
            {t("downloads-queue", { count: queue.length })}
          </h2>
          <ul ref={glideList} className="flex flex-col gap-2">
            {queue.map((item, index) => (
              <QueueRow
                key={item.id}
                item={item}
                isFirst={index === 0}
                isLast={index === queue.length - 1}
              />
            ))}
          </ul>
        </section>
      )}

      {failed.length > 0 && (
        <section aria-labelledby="failed-heading" className="flex flex-col gap-3">
          <h2 id="failed-heading" className="font-semibold text-fg">
            {t("downloads-failed")}
          </h2>
          <ul ref={glideList} className="flex flex-col gap-2">
            {failed.map((item) => (
              <FailedRow key={item.id} item={item} />
            ))}
          </ul>
        </section>
      )}

      {completed.length > 0 && (
        <section aria-labelledby="completed-heading" className="flex flex-col gap-3">
          <h2 id="completed-heading" className="font-semibold text-fg">
            {t("downloads-completed")}
          </h2>
          <ul ref={glideList} className="flex flex-col gap-2">
            {completed.map((item) => (
              <CompletedRow key={item.id} item={item} />
            ))}
          </ul>
        </section>
      )}
      {depot.data?.is_linked && <DepotTools />}
    </div>
  );
}

function Title({ item }: { item: DownloadItem }) {
  const { t } = useI18n();
  const platform = item.platform as Platform;
  return (
    <div className="flex min-w-0 items-center gap-3">
      <PlatformIcon platform={platform} size={18} className="shrink-0 text-fg-subtle" />
      <div className="min-w-0">
        <p className="truncate font-semibold text-fg">{item.title}</p>
        <p className="truncate text-fg-subtle text-xs">
          {item.is_update
            ? t("download-update-of", { platform: platformLabel(t, platform) })
            : platformLabel(t, platform)}
        </p>
      </div>
    </div>
  );
}

function CurrentDownload({
  item,
  progress,
  samples,
}: {
  item: DownloadItem;
  progress: DownloadProgress | null;
  samples: number[];
}) {
  const { locale, t } = useI18n();
  const pause = useDownloadAction((id: number) => api.pauseDownload(id));
  const cancel = useDownloadAction((id: number) => api.cancelDownload(id));
  const downloaded = progress?.downloaded_bytes ?? item.downloaded_bytes;
  const total = item.total_bytes;
  const speed = progress?.bytes_per_second ?? 0;
  const isTransferring = item.status === "downloading";
  const secondsLeft = speed > 0 ? (total - downloaded) / speed : null;
  const statusText =
    item.status === "verifying"
      ? t("download-verifying")
      : item.status === "installing"
        ? t("download-installing")
        : t("download-downloading");
  const error = pause.error ?? cancel.error;

  return (
    <section
      data-leaves
      data-download-id={item.id}
      aria-labelledby="current-heading"
      className="flex flex-col gap-4 rounded-lg border border-border bg-surface/85 p-6"
    >
      <h2 id="current-heading" className="sr-only">
        {t("downloads-current")}
      </h2>
      <div className="flex items-start justify-between gap-4">
        <Title item={item} />
        <div className="flex shrink-0 gap-2">
          <Button
            icon={Pause}
            isLoading={pause.isPending}
            disabled={!isTransferring}
            onClick={() => pause.mutate(item.id)}
          >
            {t("action-pause")}
          </Button>
          <IconButton
            icon={X}
            label={t("action-cancel-download")}
            disabled={item.status === "installing"}
            onClick={() => cancel.mutate(item.id)}
          />
        </div>
      </div>
      <BandwidthGraph samples={samples} capacity={GRAPH_SAMPLES} />
      <Progress
        className="download-progress"
        value={total > 0 ? downloaded / total : undefined}
        label={t("download-progress-label", { title: item.title })}
      />
      <dl className="grid grid-cols-2 gap-4 text-sm sm:grid-cols-4">
        <Stat label={t("download-status")} value={statusText} fades />
        <Stat
          label={t("download-speed-label")}
          value={
            isTransferring
              ? t("download-speed", { speed: formatBytes(locale, speed) })
              : t("download-none")
          }
        />
        <Stat
          label={t("download-time-left")}
          value={
            isTransferring && secondsLeft !== null
              ? secondsLeft < SECONDS_PER_MINUTE
                ? t("download-under-a-minute")
                : formatPlaytime(locale, Math.ceil(secondsLeft / SECONDS_PER_MINUTE))
              : t("download-none")
          }
        />
        <Stat
          label={t("download-size")}
          value={t("download-of", {
            done: formatBytes(locale, downloaded),
            total: formatBytes(locale, total),
          })}
        />
      </dl>
      {error && (
        <p role="alert" className="reveal-in flex items-center gap-2 text-danger">
          <CircleAlert aria-hidden size={16} />
          {describeError(t, error)}
        </p>
      )}
    </section>
  );
}

/** `fades` is for words that change now and then, not for numbers that change all the time. */
function Stat({ label, value, fades = false }: { label: string; value: string; fades?: boolean }) {
  const valueRef = useChangeMotion<HTMLElement>(fades ? value : null, "fade");
  return (
    <div>
      <dt className="text-fg-subtle text-xs">{label}</dt>
      <dd ref={valueRef} className="text-fg tabular-nums">
        {value}
      </dd>
    </div>
  );
}

function QueueRow({
  item,
  isFirst,
  isLast,
}: {
  item: DownloadItem;
  isFirst: boolean;
  isLast: boolean;
}) {
  const { locale, t } = useI18n();
  const move = useDownloadAction(({ isEarlier }: { isEarlier: boolean }) =>
    api.moveDownload(item.id, isEarlier),
  );
  const pause = useDownloadAction(() => api.pauseDownload(item.id));
  const resume = useDownloadAction(() => api.resumeDownload(item.id));
  const cancel = useDownloadAction(() => api.cancelDownload(item.id));
  const isPaused = item.status === "paused";
  const badgeRef = useChangeMotion<HTMLSpanElement>(isPaused, "fade");
  const error = move.error ?? pause.error ?? resume.error ?? cancel.error;

  return (
    <li
      data-download-id={item.id}
      className="flex flex-col gap-2 rounded-md border border-border bg-surface/85 px-4 py-3"
    >
      <div className="flex items-center justify-between gap-4">
        <Title item={item} />
        <div className="flex shrink-0 items-center gap-2">
          <span className="text-fg-muted text-sm tabular-nums">
            {formatBytes(locale, item.total_bytes)}
          </span>
          <span ref={badgeRef} className="inline-flex">
            {isPaused ? (
              <Badge icon={Pause}>{t("download-paused")}</Badge>
            ) : item.is_background ? (
              <Badge icon={Clock}>{t("download-scheduled")}</Badge>
            ) : (
              <Badge>{t("download-queued")}</Badge>
            )}
          </span>
          <IconButton
            icon={ArrowUp}
            label={t("action-move-up")}
            disabled={isFirst}
            onClick={() => move.mutate({ isEarlier: true })}
          />
          <IconButton
            icon={ArrowDown}
            label={t("action-move-down")}
            disabled={isLast}
            onClick={() => move.mutate({ isEarlier: false })}
          />
          {isPaused ? (
            <IconButton
              icon={Play}
              label={t("action-resume")}
              isLoading={resume.isPending}
              onClick={() => resume.mutate(undefined)}
            />
          ) : (
            <IconButton
              icon={Pause}
              label={t("action-pause")}
              isLoading={pause.isPending}
              onClick={() => pause.mutate(undefined)}
            />
          )}
          <IconButton
            icon={X}
            label={t("action-cancel-download")}
            onClick={() => cancel.mutate(undefined)}
          />
        </div>
      </div>
      {item.downloaded_bytes > 0 && (
        <Progress
          value={item.total_bytes > 0 ? item.downloaded_bytes / item.total_bytes : undefined}
          label={t("download-progress-label", { title: item.title })}
        />
      )}
      {error && (
        <p role="alert" className="reveal-in text-danger text-sm">
          {describeError(t, error)}
        </p>
      )}
    </li>
  );
}

function FailedRow({ item }: { item: DownloadItem }) {
  const { t } = useI18n();
  const retry = useDownloadAction(() => api.resumeDownload(item.id));
  const remove = useDownloadAction(() => api.cancelDownload(item.id));
  return (
    <li
      data-download-id={item.id}
      className="flex items-center justify-between gap-4 rounded-md border border-border bg-surface/85 px-4 py-3"
    >
      <div className="flex min-w-0 flex-col gap-1">
        <Title item={item} />
        <p className="flex items-center gap-2 text-danger text-sm">
          <CircleAlert aria-hidden size={14} />
          {item.error ?? t("download-failed")}
        </p>
      </div>
      <div className="flex shrink-0 gap-2">
        <Button
          icon={RotateCcw}
          isLoading={retry.isPending}
          onClick={() => retry.mutate(undefined)}
        >
          {t("action-retry")}
        </Button>
        <IconButton
          icon={X}
          label={t("action-remove-download")}
          onClick={() => remove.mutate(undefined)}
        />
      </div>
    </li>
  );
}

function CompletedRow({ item }: { item: DownloadItem }) {
  const { locale, t } = useI18n();
  // Decided once: the row must neither replay nor lose its landing later.
  const [isJustFinished] = useState(
    () => item.finished_at !== null && Date.now() - item.finished_at * 1000 < JUST_FINISHED_MS,
  );
  return (
    <li
      data-own-entrance={isJustFinished || undefined}
      className={cx(
        "relative flex items-center justify-between gap-4 rounded-md border border-border bg-surface/85 px-4 py-3",
        isJustFinished && "download-seated",
      )}
    >
      {isJustFinished && (
        <span aria-hidden className="download-streaks">
          <span />
          <span />
          <span />
        </span>
      )}
      <Title item={item} />
      <div className="flex shrink-0 items-center gap-3 text-fg-muted text-sm">
        <span className="tabular-nums">{formatBytes(locale, item.total_bytes)}</span>
        {item.finished_at !== null && <span>{formatRelativeTime(locale, item.finished_at)}</span>}
        <Badge tone="success" icon={CircleCheck} className="download-badge">
          {t("download-installed")}
        </Badge>
      </div>
    </li>
  );
}
