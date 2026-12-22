import type { BackgroundTask } from "@patina/bindings/BackgroundTask";
import type { DownloadItem } from "@patina/bindings/DownloadItem";
import { cx, Progress, usePresence } from "@patina/ui";
import { listen } from "@tauri-apps/api/event";
import { ChevronRight, CircleAlert, CircleCheck, Cpu, Download, Radio } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Link } from "react-router";
import { EmulatorLogo } from "../components/BrandIcon";
import { type Translate, useI18n } from "../i18n/I18nProvider";
import { GRAPH_SAMPLES, useLiveProgress } from "../lib/downloadProgress";
import { formatBytes } from "../lib/format";
import { fileUrl } from "../lib/ipc";
import { useDownloads, useGames } from "../lib/queries";

const BACKGROUND_TASK_EVENT = "background-task";
const ACTIVE = new Set(["downloading", "verifying", "installing"]);
const WAITING = new Set(["queued", "paused"]);
/** How long a finished install stays in the bar so its end is seen. */
const FINISHED_VISIBLE_MS = 6_000;
const SPARK_WIDTH = 120;
const SPARK_HEIGHT = 28;

/**
 * Background installs reported by the backend, keyed by task id. Finished
 * ones leave the bar a few seconds after they end.
 */
function useBackgroundTasks(): BackgroundTask[] {
  const [tasks, setTasks] = useState<Record<string, BackgroundTask>>({});
  useEffect(() => {
    const timers = new Map<string, ReturnType<typeof setTimeout>>();
    const unlisten = listen<BackgroundTask>(BACKGROUND_TASK_EVENT, (event) => {
      const task = event.payload;
      clearTimeout(timers.get(task.id));
      setTasks((previous) => ({ ...previous, [task.id]: task }));
      if (task.phase === "completed" || task.phase === "failed") {
        timers.set(
          task.id,
          setTimeout(() => {
            setTasks(({ [task.id]: _gone, ...rest }) => rest);
            timers.delete(task.id);
          }, FINISHED_VISIBLE_MS),
        );
      }
    });
    return () => {
      for (const timer of timers.values()) clearTimeout(timer);
      void unlisten.then((stop) => stop());
    };
  }, []);
  return Object.values(tasks);
}

/** Download speed over the last minute as a small line, read as text beside it. */
function Sparkline({ samples }: { samples: number[] }) {
  const peak = Math.max(...samples, 1);
  const step = SPARK_WIDTH / (GRAPH_SAMPLES - 1);
  const offset = (GRAPH_SAMPLES - samples.length) * step;
  const points = samples
    .map(
      (value, index) =>
        `${offset + index * step},${SPARK_HEIGHT - (value / peak) * (SPARK_HEIGHT - 2)}`,
    )
    .join(" ");
  return (
    <svg
      aria-hidden
      viewBox={`0 0 ${SPARK_WIDTH} ${SPARK_HEIGHT}`}
      preserveAspectRatio="none"
      className="hidden h-7 w-30 shrink-0 md:block"
    >
      <polyline
        points={points}
        fill="none"
        stroke="currentColor"
        strokeWidth={2}
        vectorEffect="non-scaling-stroke"
        className="text-accent"
      />
    </svg>
  );
}

function statusLabel(t: Translate, download: DownloadItem): string {
  return t(`download-${download.status}`);
}

function taskLabel(t: Translate, task: BackgroundTask): string {
  return t(`task-phase-${task.phase}`);
}

/** Art for a Depot download: the library game's banner once it is known. */
function Thumb({ source, children }: { source: string | null; children: React.ReactNode }) {
  return (
    <span className="flex aspect-[460/215] w-16 shrink-0 items-center justify-center overflow-hidden rounded-sm border border-border bg-surface-raised text-fg-muted">
      {source ? (
        <img src={source} alt="" draggable={false} className="h-full w-full object-cover" />
      ) : (
        children
      )}
    </span>
  );
}

function TaskIcon({ task }: { task: BackgroundTask }) {
  if (task.kind === "emulator") {
    return <EmulatorLogo emulatorId={task.id.replace(/^emulator:/, "")} size={18} />;
  }
  if (task.kind === "streaming") return <Radio aria-hidden size={16} />;
  return <Cpu aria-hidden size={16} />;
}

/**
 * The bar slides up from the window's edge when work starts and sinks back
 * when it is done. The clip keeps it from growing the page meanwhile.
 */
export function DownloadsBar() {
  const { shown, isLeaving } = usePresence(useBarContent());
  if (shown === null) return null;
  return (
    <div className="shrink-0 overflow-hidden">
      <div className={isLeaving ? "shell-sink" : "sheet-in"}>{shown}</div>
    </div>
  );
}

/**
 * The bar at the bottom of the window, like Steam's: the running download
 * or install with its progress and speed, and how many wait behind it. It
 * opens the Downloads page, and is absent when nothing is running or queued.
 */
function useBarContent(): React.ReactNode {
  const { locale, t } = useI18n();
  const downloads = useDownloads();
  const games = useGames();
  const live = useLiveProgress();
  const tasks = useBackgroundTasks();

  const items = downloads.data ?? [];
  const current = items.find((item) => ACTIVE.has(item.status));
  const waiting = items.filter((item) => WAITING.has(item.status)).length;
  const task = tasks.find((candidate) => candidate.phase !== "completed") ?? tasks[0];
  const others = waiting + Math.max(tasks.length - 1, 0) + (current && task ? 1 : 0);

  const art = useMemo(() => {
    if (!current) return null;
    const game = (games.data ?? []).find((candidate) => candidate.title === current.title);
    return fileUrl(game?.header_path ?? game?.hero_path ?? null);
  }, [current, games.data]);

  if (!current && !task && waiting === 0) return null;

  // What the bar is about: when it changes, its art, title and progress start afresh.
  const subject = current?.id ?? task?.id ?? "queue";
  // While a download runs, the speed and its line keep their room, so the progress bar keeps its length.
  const isDownloading = current?.status === "downloading";
  let title: string;
  let status: string;
  let value: number | undefined;
  let speed: string | null = null;
  let thumb: React.ReactNode;
  let samples: number[] = [];
  let statusIcon: React.ReactNode = null;

  if (current) {
    const progress = live.progress?.id === current.id ? live.progress : null;
    const done = progress?.downloaded_bytes ?? current.downloaded_bytes;
    const total = progress?.total_bytes ?? current.total_bytes;
    title = current.title;
    status = statusLabel(t, current);
    value = total > 0 ? done / total : undefined;
    if (progress && progress.bytes_per_second > 0) {
      speed = t("download-speed", { speed: formatBytes(locale, progress.bytes_per_second) });
      samples = live.samples;
    }
    thumb = (
      <Thumb source={art}>
        <Download aria-hidden size={16} />
      </Thumb>
    );
  } else if (task) {
    title = task.name;
    status = taskLabel(t, task);
    value = task.phase === "downloading" && task.total ? task.received / task.total : undefined;
    if (task.phase === "completed") {
      value = 1;
      statusIcon = <CircleCheck aria-hidden size={14} className="land-in text-success" />;
    }
    if (task.phase === "failed") {
      value = 0;
      statusIcon = <CircleAlert aria-hidden size={14} className="land-in text-danger" />;
    }
    thumb = (
      <Thumb source={null}>
        <TaskIcon task={task} />
      </Thumb>
    );
  } else {
    title = t("downloads-bar-queued", { count: waiting });
    status = t("download-queued");
    thumb = (
      <Thumb source={null}>
        <Download aria-hidden size={16} />
      </Thumb>
    );
  }

  const percent = value === undefined ? null : Math.round(value * 100);

  return (
    <Link
      to="/downloads"
      aria-label={t("downloads-bar-label", { title })}
      className="flex h-14 shrink-0 items-center gap-4 border-border border-t bg-surface/85 px-6 outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-inset"
    >
      <span key={`art-${subject}`} className="fade-in shrink-0">
        {thumb}
      </span>
      <span key={`title-${subject}`} className="fade-in flex w-56 min-w-0 shrink-0 flex-col">
        <span className="truncate text-fg text-sm">{title}</span>
        <span className="flex items-center gap-1 truncate text-fg-subtle text-xs tabular-nums">
          {statusIcon}
          {status}
          {percent !== null && ` ${t("downloads-bar-percent", { percent })}`}
        </span>
      </span>
      <Progress
        key={`progress-${subject}`}
        value={value}
        label={t("download-progress-label", { title })}
        className={cx("min-w-24 flex-1", task?.phase === "failed" && "opacity-50")}
      />
      {isDownloading && (
        <span className="min-w-24 shrink-0 text-right text-fg-muted text-sm tabular-nums">
          {speed}
        </span>
      )}
      {isDownloading && <Sparkline samples={samples} />}
      {others > 0 && (
        <span className="fade-in shrink-0 text-fg-subtle text-sm">
          {t("downloads-bar-more", { count: others })}
        </span>
      )}
      <ChevronRight aria-hidden size={16} className="shrink-0 text-fg-subtle" />
    </Link>
  );
}
