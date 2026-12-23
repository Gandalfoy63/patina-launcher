import type { DepotRequest } from "@patina/bindings/DepotRequest";
import type { RequestStatus } from "@patina/bindings/RequestStatus";
import {
  Badge,
  Button,
  buttonClasses,
  cx,
  EmptyState,
  glideList,
  glideSections,
  Skeleton,
} from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Check,
  Circle,
  CircleCheck,
  CircleX,
  Download,
  Gamepad2,
  Inbox,
  Server,
  Undo2,
} from "lucide-react";
import { type RefObject, useEffect, useRef } from "react";
import { Link } from "react-router";
import { PlatformIcon } from "../components/BrandIcon";
import { describeError, QueryError } from "../components/ErrorMessage";
import { useChangeMotion } from "../components/useChangeMotion";
import { useI18n } from "../i18n/I18nProvider";
import { formatDate } from "../lib/format";
import { api } from "../lib/ipc";
import { platformLabel } from "../lib/labels";
import { keys, useDepotRequests, useDepotStatus, useDownloads } from "../lib/queries";

const DEPOT_SETTINGS_PATH = "/settings?tab=depot";
/** The steps every request shows; the Depot's own downloads add theirs between. */
const MANUAL_STEPS: RequestStatus[] = ["requested", "approved", "ready"];
const FETCH_STEPS: RequestStatus[] = [
  "requested",
  "approved",
  "searching",
  "found",
  "downloading",
  "importing",
  "ready",
];
const ACTIVE_DOWNLOAD = new Set(["queued", "downloading", "paused", "verifying", "installing"]);

export function Requests() {
  const { t } = useI18n();
  const depot = useDepotStatus();
  const requests = useDepotRequests(depot.data?.is_linked === true);
  const pageRef = useRef<HTMLDivElement>(null);
  usePageGlide(pageRef, depot.data !== undefined && !depot.data.is_linked);
  // A withdrawn request leaves the list with its button: keep keyboard and
  // controller focus in the page.
  useEffect(() => {
    if (!requests.data) return;
    const isFocusLost = !document.activeElement || document.activeElement === document.body;
    if (!isFocusLost) return;
    pageRef.current
      ?.querySelector<HTMLElement>("[data-request-id] :is(button, a):not([disabled])")
      ?.focus();
  }, [requests.data]);

  if (depot.data !== undefined && !depot.data.is_linked) {
    return (
      <EmptyState
        icon={Server}
        title={t("requests-no-depot")}
        description={t("requests-no-depot-help")}
        action={
          <Link
            to={DEPOT_SETTINGS_PATH}
            className={cx(
              buttonClasses("secondary", "md"),
              "outline-none focus-visible:ring-2 focus-visible:ring-focus",
            )}
          >
            {t("action-open-depot-settings")}
          </Link>
        }
      />
    );
  }

  const open = requests.data?.filter((request) => isOpen(request.status)) ?? [];
  const closed = requests.data?.filter((request) => !isOpen(request.status)) ?? [];

  return (
    <div ref={pageRef} className="mx-auto flex max-w-5xl flex-col gap-8 p-8">
      <div className="flex flex-col gap-1">
        <h1 className="font-semibold text-fg text-xl">{t("requests-title")}</h1>
        <p className="text-fg-muted">{t("requests-help")}</p>
      </div>
      {(depot.isPending || requests.isPending) && (
        <div className="flex flex-col gap-3">
          <Skeleton className="h-32" />
          <Skeleton className="h-32" />
        </div>
      )}
      {requests.isLoadingError && (
        <QueryError error={requests.error} onRetry={() => void requests.refetch()} />
      )}
      {requests.data !== undefined && requests.data.length === 0 && (
        <EmptyState
          icon={Inbox}
          title={t("requests-empty")}
          description={t("requests-empty-help")}
          action={
            <Link
              to="/discover"
              className={cx(
                buttonClasses("secondary", "md"),
                "outline-none focus-visible:ring-2 focus-visible:ring-focus",
              )}
            >
              {t("action-browse-discover")}
            </Link>
          }
        />
      )}
      {open.length > 0 && (
        <RequestSection title={t("requests-open", { count: open.length })} requests={open} />
      )}
      {closed.length > 0 && <RequestSection title={t("requests-closed")} requests={closed} />}
    </div>
  );
}

/** The page's root is another element once a Depot is linked: follow the one shown. */
function usePageGlide(pageRef: RefObject<HTMLDivElement | null>, isUnlinked: boolean) {
  // biome-ignore lint/correctness/useExhaustiveDependencies: isUnlinked decides whether the ref has an element
  useEffect(() => glideSections(pageRef.current), [pageRef, isUnlinked]);
}

function isOpen(status: RequestStatus): boolean {
  return status !== "ready" && status !== "declined" && status !== "cancelled";
}

function RequestSection({ title, requests }: { title: string; requests: DepotRequest[] }) {
  return (
    <section className="flex flex-col gap-3">
      <h2 className="font-semibold text-fg-muted text-sm">{title}</h2>
      <ul ref={glideList} className="flex flex-col gap-3">
        {requests.map((request) => (
          <RequestCard key={request.id} request={request} />
        ))}
      </ul>
    </section>
  );
}

function RequestCard({ request }: { request: DepotRequest }) {
  const { t, locale } = useI18n();
  const client = useQueryClient();
  const withdraw = useMutation({
    mutationFn: () => api.withdrawDepotRequest(request.id),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.depotRequests }),
  });
  const title =
    request.kind === "system_file" && request.system_kind
      ? t("request-system-file-title", {
          file: t(`system-file-${request.system_kind}`),
          platform: platformLabel(t, request.platform),
        })
      : request.title;
  const others = request.follower_count - 1;
  const statusRef = useChangeMotion<HTMLSpanElement>(request.status, "fade");

  return (
    <li
      data-request-id={request.id}
      className="flex flex-col gap-4 rounded-md border border-border bg-surface/85 px-5 py-4"
    >
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div className="flex min-w-0 items-center gap-3">
          <PlatformIcon platform={request.platform} size={18} className="shrink-0 text-fg-subtle" />
          <div className="min-w-0">
            <p className="truncate font-semibold text-fg">{title}</p>
            <p className="truncate text-fg-subtle text-xs">
              {platformLabel(t, request.platform)} ·{" "}
              {request.is_requester
                ? t("request-asked-on", { date: formatDate(locale, request.created_at) })
                : t("request-following")}
              {others > 0 && ` · ${t("request-others", { count: others })}`}
            </p>
          </div>
        </div>
        <div className="flex items-center gap-2">
          <span ref={statusRef} className="inline-flex">
            <StatusBadge status={request.status} />
          </span>
          {request.status === "ready" && request.game_id && (
            <InstallButton depotGameId={request.game_id} />
          )}
          {isOpen(request.status) && (
            <Button
              variant="ghost"
              icon={Undo2}
              isLoading={withdraw.isPending}
              onClick={() => withdraw.mutate()}
            >
              {t("action-withdraw")}
            </Button>
          )}
        </div>
      </div>
      {request.status === "declined" ? (
        <p className="text-fg-muted">
          {request.decline_reason
            ? t("request-declined-because", { reason: request.decline_reason })
            : t("request-declined")}
        </p>
      ) : (
        <Timeline request={request} />
      )}
      {withdraw.isError && (
        <p role="alert" className="reveal-in text-danger">
          {describeError(t, withdraw.error)}
        </p>
      )}
    </li>
  );
}

function StatusBadge({ status }: { status: RequestStatus }) {
  const { t } = useI18n();
  if (status === "ready") {
    return (
      <Badge tone="success" icon={CircleCheck}>
        {t("request-status-ready")}
      </Badge>
    );
  }
  if (status === "declined" || status === "cancelled") {
    return <Badge icon={CircleX}>{t(`request-status-${status}`)}</Badge>;
  }
  return <Badge tone="info">{t(`request-status-${status}`)}</Badge>;
}

/** The steps so far with their dates, then the ones still to come. */
function Timeline({ request }: { request: DepotRequest }) {
  const { t, locale } = useI18n();
  const reached = new Map(request.events.map((event) => [event.status, event.at]));
  const isFetched = request.events.some((event) => !MANUAL_STEPS.includes(event.status));
  const steps = isFetched ? FETCH_STEPS : MANUAL_STEPS;
  const currentIndex = steps.indexOf(request.status);

  return (
    <ol
      ref={glideList}
      className="flex flex-wrap items-start gap-x-2 gap-y-3"
      aria-label={t("request-timeline")}
    >
      {steps.map((step, index) => {
        const at = reached.get(step);
        const isDone = at !== undefined || index <= currentIndex;
        const isCurrent = index === currentIndex && step !== "ready";
        return (
          <li key={step} className="flex items-center gap-2">
            {index > 0 && (
              <span aria-hidden className="h-px w-8 bg-border">
                <span
                  className={cx(
                    "block h-full origin-left bg-accent transition-transform duration-(--duration-slow) ease-(--ease-out-soft)",
                    isDone ? "scale-x-100" : "scale-x-0",
                  )}
                />
              </span>
            )}
            <StepMark isDone={isDone} isCurrent={isCurrent} />
            <span className="flex flex-col">
              <span
                className={cx(
                  "text-sm tabular-nums transition-colors duration-(--duration-slow) ease-standard",
                  isDone ? "text-fg" : "text-fg-subtle",
                )}
              >
                {t(`request-status-${step}`)}
                {step === "downloading" &&
                  isCurrent &&
                  request.progress !== null &&
                  ` ${Math.round(request.progress * 100)} %`}
              </span>
              {at !== undefined && (
                <span className="fade-in text-fg-subtle text-xs tabular-nums">
                  {formatDate(locale, at)}
                </span>
              )}
            </span>
          </li>
        );
      })}
    </ol>
  );
}

/** A step's circle: its check lands when the request moves past it. */
function StepMark({ isDone, isCurrent }: { isDone: boolean; isCurrent: boolean }) {
  const isPassed = isDone && !isCurrent;
  const markRef = useChangeMotion<HTMLSpanElement>(`${isPassed} ${isCurrent}`, "pop");
  return (
    <span
      className={cx(
        "flex size-6 items-center justify-center rounded-full border",
        "transition-colors duration-(--duration-slow) ease-standard",
        isDone ? "border-accent bg-accent/15 text-accent" : "border-border text-fg-subtle",
      )}
    >
      <span ref={markRef}>
        {isPassed ? (
          <Check aria-hidden size={14} />
        ) : (
          <Circle aria-hidden size={8} className={isCurrent ? "fill-current" : undefined} />
        )}
      </span>
    </span>
  );
}

/** Install a ready game, or open it once it is installed. */
export function InstallButton({ depotGameId }: { depotGameId: string }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const downloads = useDownloads();
  const inLibrary = useQuery({
    queryKey: ["depot-game-in-library", depotGameId],
    queryFn: () => api.depotGameInLibrary(depotGameId),
  });
  const install = useMutation({
    mutationFn: () => api.startDownload(depotGameId),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.downloads }),
  });
  const active = downloads.data?.find(
    (item) => item.depot_game_id === depotGameId && ACTIVE_DOWNLOAD.has(item.status),
  );
  if (inLibrary.data?.is_installed) {
    return (
      <Link
        to={`/game/${inLibrary.data.game_id}`}
        className={cx(
          buttonClasses("secondary", "md"),
          "fade-in outline-none focus-visible:ring-2 focus-visible:ring-focus",
        )}
      >
        <Gamepad2 aria-hidden size={16} />
        {t("action-open-game")}
      </Link>
    );
  }
  if (active) {
    return (
      <Link
        to="/downloads"
        className={cx(
          buttonClasses("secondary", "md"),
          "fade-in outline-none focus-visible:ring-2 focus-visible:ring-focus",
        )}
      >
        <Download aria-hidden size={16} />
        {t("game-downloading")}
      </Link>
    );
  }
  return (
    <>
      <Button
        variant="primary"
        icon={Download}
        isLoading={install.isPending}
        onClick={() => install.mutate()}
      >
        {t("action-install")}
      </Button>
      {install.isError && (
        <p role="alert" className="reveal-in basis-full text-danger">
          {describeError(t, install.error)}
        </p>
      )}
    </>
  );
}
