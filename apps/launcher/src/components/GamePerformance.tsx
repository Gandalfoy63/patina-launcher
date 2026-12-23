import type { CheckItem } from "@patina/bindings/CheckItem";
import type { CheckStatus } from "@patina/bindings/CheckStatus";
import type { HardwarePreset } from "@patina/bindings/HardwarePreset";
import type { PerformanceReport } from "@patina/bindings/PerformanceReport";
import {
  Badge,
  type BadgeTone,
  Button,
  buttonClasses,
  cx,
  EmptyState,
  glideList,
  IconButton,
  Skeleton,
} from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Activity,
  CircleAlert,
  CircleCheck,
  CircleHelp,
  ExternalLink,
  Gauge,
  type LucideIcon,
  Settings as SettingsIcon,
  Share2,
  Trash2,
  Users,
} from "lucide-react";
import { useState } from "react";
import { Link } from "react-router";
import { useI18n } from "../i18n/I18nProvider";
import { formatRelativeTime } from "../lib/format";
import { api } from "../lib/ipc";
import { keys, useBootstrap, useDepotStatus } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";
import { FrameRateChart } from "./FrameRateChart";

const STATUS: Record<CheckStatus, { tone: BadgeTone; icon: LucideIcon }> = {
  recommended: { tone: "success", icon: CircleCheck },
  minimum: { tone: "warning", icon: CircleAlert },
  below: { tone: "danger", icon: CircleAlert },
  unknown: { tone: "neutral", icon: CircleHelp },
};

const fps = (value: number) => Math.round(value).toString();

/** "Can I run it?", this computer's session reports and what others measured. */
export function GamePerformance({ gameId, gameKey }: { gameId: string; gameKey: string }) {
  const isLinked = useDepotStatus().data?.is_linked ?? false;
  return (
    <div className="flex flex-col gap-8">
      <CanIRunIt gameId={gameId} />
      <SessionReports gameId={gameId} gameKey={gameKey} isLinked={isLinked} />
      {isLinked && <CommunityPerformance gameKey={gameKey} />}
    </div>
  );
}

function CanIRunIt({ gameId }: { gameId: string }) {
  const { t } = useI18n();
  const check = useQuery({
    queryKey: keys.canRun(gameId),
    queryFn: () => api.checkCanRun(gameId),
    staleTime: Number.POSITIVE_INFINITY,
  });
  return (
    <section aria-labelledby="can-run-heading" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 id="can-run-heading" className="font-semibold text-fg">
          {t("performance-can-run")}
        </h3>
        {check.data?.source && check.data.items.length > 0 && (
          <StatusBadge status={check.data.verdict} />
        )}
      </div>
      {check.isPending && <Skeleton className="h-24" />}
      {check.isLoadingError && (
        <QueryError error={check.error} onRetry={() => void check.refetch()} />
      )}
      {check.data && (check.data.source === null || check.data.items.length === 0) && (
        <p className="text-fg-muted text-sm">{t("performance-can-run-unknown")}</p>
      )}
      {check.data?.source && check.data.items.length > 0 && (
        <div className="fade-in flex flex-col gap-3">
          <table className="w-full text-left text-sm">
            <thead className="text-fg-subtle">
              <tr>
                <th scope="col" className="py-1 pr-3 font-semibold">
                  <span className="sr-only">{t("performance-can-run-part")}</span>
                </th>
                <th scope="col" className="py-1 pr-3 font-semibold">
                  {t("performance-can-run-minimum")}
                </th>
                <th scope="col" className="py-1 pr-3 font-semibold">
                  {t("performance-can-run-recommended")}
                </th>
                <th scope="col" className="py-1 font-semibold">
                  {t("performance-can-run-mine")}
                </th>
              </tr>
            </thead>
            <tbody className="divide-y divide-border">
              {check.data.items.map((item) => (
                <CheckRow key={`${item.kind}-${item.label}`} item={item} />
              ))}
            </tbody>
          </table>
          <p className="flex flex-wrap items-center gap-2 text-fg-muted text-xs">
            {check.data.source.kind === "steam"
              ? t("performance-can-run-from-steam")
              : t("performance-can-run-from-emulator", {
                  emulator: check.data.source.emulator_name,
                })}
            {check.data.source.kind === "emulator" && (
              <Button
                variant="ghost"
                size="sm"
                icon={ExternalLink}
                onClick={() =>
                  check.data.source?.kind === "emulator" && void api.openLink(check.data.source.url)
                }
              >
                {t("performance-can-run-open-source")}
              </Button>
            )}
          </p>
        </div>
      )}
    </section>
  );
}

function StatusBadge({ status }: { status: CheckStatus }) {
  const { t } = useI18n();
  const { tone, icon } = STATUS[status];
  return (
    <Badge tone={tone} icon={icon}>
      {t(`performance-status-${status}`)}
    </Badge>
  );
}

function CheckRow({ item }: { item: CheckItem }) {
  const { t } = useI18n();
  const label = item.kind === "other" ? item.label : t(`performance-part-${item.kind}`);
  return (
    <tr className="align-top">
      <th scope="row" className="py-2 pr-3 font-semibold text-fg">
        {label}
      </th>
      <td className="py-2 pr-3 text-fg-muted">{item.minimum ?? "-"}</td>
      <td className="py-2 pr-3 text-fg-muted">{item.recommended ?? "-"}</td>
      <td className="py-2 text-fg">
        <span className="flex flex-wrap items-center gap-2">
          {item.mine ?? "-"}
          {item.status !== "unknown" && <StatusBadge status={item.status} />}
        </span>
      </td>
    </tr>
  );
}

function SessionReports({
  gameId,
  gameKey,
  isLinked,
}: {
  gameId: string;
  gameKey: string;
  isLinked: boolean;
}) {
  const { t } = useI18n();
  const settings = useBootstrap().data?.settings;
  const tools = useQuery({ queryKey: keys.performanceTools, queryFn: api.getPerformanceTools });
  const reports = useQuery({
    queryKey: keys.performanceReports(gameId),
    queryFn: () => api.listPerformanceReports(gameId),
  });
  const [selectedId, setSelectedId] = useState<number | null>(null);
  if (tools.data && !tools.data.is_supported) return null;
  const isReady = settings?.performance_reports && tools.data?.mangohud.kind !== "missing";
  const selected =
    reports.data?.find((report) => report.id === selectedId) ?? reports.data?.[0] ?? null;
  return (
    <section aria-labelledby="session-reports-heading" className="flex flex-col gap-3">
      <h3 id="session-reports-heading" className="font-semibold text-fg">
        {t("performance-reports")}
      </h3>
      {(reports.isPending || tools.isPending) && <Skeleton className="h-40" />}
      {reports.isLoadingError && (
        <QueryError error={reports.error} onRetry={() => void reports.refetch()} />
      )}
      {tools.isLoadingError && (
        <QueryError error={tools.error} onRetry={() => void tools.refetch()} />
      )}
      {reports.data?.length === 0 && tools.data && (
        <EmptyState
          icon={Activity}
          title={t("performance-reports-empty")}
          description={
            isReady ? t("performance-reports-empty-hint") : t("performance-reports-off-hint")
          }
          action={
            isReady ? undefined : (
              <Link
                to="/settings?tab=clips"
                className={cx(
                  buttonClasses("secondary", "md"),
                  "outline-none focus-visible:ring-2 focus-visible:ring-focus",
                )}
              >
                <SettingsIcon aria-hidden size={16} />
                {t("performance-reports-open-settings")}
              </Link>
            )
          }
        />
      )}
      {selected && (
        <ReportDetails
          // Another report replaces this one in place, with a fade.
          key={selected.id}
          report={selected}
          gameId={gameId}
          gameKey={gameKey}
          isLinked={isLinked}
        />
      )}
      {reports.data && reports.data.length > 1 && (
        <ul
          ref={glideList}
          aria-label={t("performance-reports-earlier")}
          className="fade-in flex flex-col divide-y divide-border rounded-md border border-border"
        >
          {reports.data.map((report) => (
            <ReportRow
              key={report.id}
              report={report}
              isSelected={report.id === selected?.id}
              onSelect={() => setSelectedId(report.id)}
            />
          ))}
        </ul>
      )}
    </section>
  );
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex flex-col gap-1 rounded-md border border-border p-3">
      <dt className="text-fg-muted text-xs">{label}</dt>
      <dd className="font-semibold text-fg text-lg tabular-nums">{value}</dd>
    </div>
  );
}

function ReportDetails({
  report,
  gameId,
  gameKey,
  isLinked,
}: {
  report: PerformanceReport;
  gameId: string;
  gameKey: string;
  isLinked: boolean;
}) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const refresh = () => client.invalidateQueries({ queryKey: keys.performanceReports(gameId) });
  const share = useMutation({
    mutationFn: () => api.sharePerformanceReport(report.id, gameKey),
    onSuccess: async () => {
      await refresh();
      await client.invalidateQueries({ queryKey: keys.gamePerformance(gameKey) });
    },
  });
  const remove = useMutation({
    mutationFn: () => api.deletePerformanceReport(report.id),
    onSuccess: refresh,
  });
  const temperature = (value: number | null) =>
    value === null ? "-" : t("performance-temperature", { degrees: Math.round(value) });
  return (
    <div className="fade-in flex flex-col gap-4 rounded-md border border-border p-4">
      <div className="flex flex-wrap items-center gap-2">
        <p className="min-w-0 flex-1 text-fg-muted text-sm">
          {t("performance-report-when", {
            when: formatRelativeTime(locale, report.started_at),
            minutes: Math.round(report.duration_seconds / 60),
          })}
          {" · "}
          {t(`emulator-data-preset-${report.device}`)}
          {" · "}
          {report.gpu}
        </p>
        <IconButton
          icon={Trash2}
          label={t("performance-report-delete")}
          onClick={() => remove.mutate()}
        />
        {isLinked &&
          (report.shared_at === null ? (
            <Button icon={Share2} isLoading={share.isPending} onClick={() => share.mutate()}>
              {t("performance-report-share")}
            </Button>
          ) : (
            <Badge icon={CircleCheck} tone="success" className="land-in">
              {t("performance-report-shared")}
            </Badge>
          ))}
      </div>
      <dl className="grid grid-cols-2 gap-3 sm:grid-cols-4">
        <Stat label={t("performance-average")} value={fps(report.average_fps)} />
        <Stat label={t("performance-low")} value={fps(report.low_fps)} />
        <Stat label={t("performance-stutters")} value={report.stutter_count.toString()} />
        <Stat
          label={t("performance-hottest")}
          value={`${temperature(report.max_cpu_temp)} / ${temperature(report.max_gpu_temp)}`}
        />
      </dl>
      {report.timeline.length > 1 && (
        <FrameRateChart
          timeline={report.timeline}
          averageFps={report.average_fps}
          durationSeconds={report.duration_seconds}
        />
      )}
      {(share.isError || remove.isError) && (
        <p role="alert" className="text-danger">
          {describeError(t, share.error ?? remove.error)}
        </p>
      )}
    </div>
  );
}

function ReportRow({
  report,
  isSelected,
  onSelect,
}: {
  report: PerformanceReport;
  isSelected: boolean;
  onSelect: () => void;
}) {
  const { locale, t } = useI18n();
  return (
    <li>
      <button
        type="button"
        aria-pressed={isSelected}
        onClick={onSelect}
        className="flex w-full flex-wrap items-center gap-3 p-3 text-left outline-none transition-colors duration-(--duration-fast) ease-standard hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus aria-pressed:bg-surface-raised"
      >
        <Gauge aria-hidden size={16} className={isSelected ? "text-accent" : "text-fg-subtle"} />
        <span className="min-w-0 flex-1 text-fg">
          {formatRelativeTime(locale, report.started_at)}
        </span>
        <span className="text-fg-muted text-sm tabular-nums">
          {t("performance-report-summary", {
            average: fps(report.average_fps),
            low: fps(report.low_fps),
          })}
        </span>
      </button>
    </li>
  );
}

function presetName(t: ReturnType<typeof useI18n>["t"], preset: HardwarePreset) {
  return t(`emulator-data-preset-${preset}`);
}

function CommunityPerformance({ gameKey }: { gameKey: string }) {
  const { locale, t } = useI18n();
  const community = useQuery({
    queryKey: keys.gamePerformance(gameKey),
    queryFn: () => api.getGamePerformance(gameKey),
  });
  return (
    <section aria-labelledby="community-performance-heading" className="flex flex-col gap-3">
      <h3 id="community-performance-heading" className="font-semibold text-fg">
        {t("performance-community")}
      </h3>
      {community.isPending && <Skeleton className="h-16" />}
      {community.isLoadingError && (
        <QueryError error={community.error} onRetry={() => void community.refetch()} />
      )}
      {community.data?.groups.length === 0 && (
        <EmptyState
          icon={Users}
          title={t("performance-community-empty")}
          description={t("performance-community-empty-hint")}
        />
      )}
      {community.data && community.data.groups.length > 0 && (
        <ul className="fade-in flex flex-col divide-y divide-border rounded-md border border-border">
          {community.data.groups.map((group) => (
            <li
              key={`${group.device}-${group.gpu}-${group.emulator_id}-${group.settings_preset}`}
              className="flex flex-wrap items-center gap-3 p-3"
            >
              <div className="min-w-0 flex-1">
                <p className="text-fg">
                  {group.settings_preset
                    ? t("performance-community-with-settings", {
                        device: presetName(t, group.device),
                        settings: presetName(t, group.settings_preset),
                      })
                    : presetName(t, group.device)}
                </p>
                <p className="text-fg-muted text-sm">
                  {group.gpu}
                  {" · "}
                  {t("performance-community-count", { count: group.report_count })}
                  {" · "}
                  {formatRelativeTime(locale, group.updated_at)}
                </p>
              </div>
              <p className="text-fg tabular-nums">
                {t("performance-report-summary", {
                  average: fps(group.average_fps),
                  low: fps(group.low_fps),
                })}
              </p>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
