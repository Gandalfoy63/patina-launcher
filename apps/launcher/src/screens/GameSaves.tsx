import type { SaveEntry } from "@patina/bindings/SaveEntry";
import { Badge, Button, Dialog, EmptyState, glideList, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CloudOff, HardDrive, History, Save, Server } from "lucide-react";
import { useState } from "react";
import { describeError, QueryError } from "../components/ErrorMessage";
import { useI18n } from "../i18n/I18nProvider";
import { formatBytes, formatDate, formatPlaytime, formatRelativeTime } from "../lib/format";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";

/** Save snapshots of an installed PC game: here and on the Depot. */
export function GameSaves({ gameId }: { gameId: string }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const [restoring, setRestoring] = useState<SaveEntry | null>(null);
  const saves = useQuery({
    queryKey: keys.gameSaves(gameId),
    queryFn: () => api.getSaves(gameId),
  });
  const backUp = useMutation({
    mutationFn: () => api.backUpSaves(gameId),
    onSettled: () => client.invalidateQueries({ queryKey: keys.gameSaves(gameId) }),
  });

  if (saves.isPending) return <Skeleton className="h-40 w-full" />;
  if (saves.isLoadingError) {
    return <QueryError error={saves.error} onRetry={() => void saves.refetch()} />;
  }
  const overview = saves.data;
  if (!overview.is_supported) {
    return (
      <EmptyState
        icon={Save}
        title={t("saves-unsupported")}
        description={t(
          overview.is_emulated ? "saves-unsupported-emulator-hint" : "saves-unsupported-hint",
        )}
        className="rounded-md border border-border py-8"
      />
    );
  }

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <p className="text-fg-muted">
          {t("saves-files-here", { count: Number(overview.file_count) })}
        </p>
        <Button icon={Save} isLoading={backUp.isPending} onClick={() => backUp.mutate()}>
          {t("action-back-up-saves")}
        </Button>
      </div>
      {backUp.isSuccess && (
        <p role="status" className="text-fg-muted">
          {backUp.data ? t("saves-backed-up") : t("saves-nothing-to-back-up")}
        </p>
      )}
      {backUp.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, backUp.error)}
        </p>
      )}
      {overview.is_depot_unreachable && (
        <p role="status" className="flex items-center gap-2 text-warning">
          <CloudOff size={16} aria-hidden />
          {t("saves-depot-unreachable")}
        </p>
      )}
      {overview.entries.length === 0 ? (
        <p className="rounded-md border border-border p-4 text-fg-muted">{t("saves-empty")}</p>
      ) : (
        <ul ref={glideList} className="flex flex-col gap-2">
          {overview.entries.map((entry) => (
            <li
              key={entry.id}
              className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-border bg-surface p-3"
            >
              <div className="flex min-w-0 flex-col gap-1">
                <span className="text-fg" title={formatDate(locale, Number(entry.saved_at))}>
                  {formatRelativeTime(locale, Number(entry.saved_at))}
                  <span className="text-fg-muted"> · {entry.device_name}</span>
                </span>
                <span className="text-fg-muted text-xs tabular-nums">
                  {t("saves-entry-detail", {
                    count: Number(entry.file_count),
                    size: formatBytes(locale, Number(entry.size_bytes)),
                    playtime: formatPlaytime(locale, Number(entry.playtime_minutes)),
                  })}
                </span>
                <span className="flex flex-wrap gap-2">
                  {entry.is_local && <Badge icon={HardDrive}>{t("saves-on-this-computer")}</Badge>}
                  {entry.is_on_depot && <Badge icon={Server}>{t("saves-on-depot")}</Badge>}
                  {entry.reason && <Badge>{t(`saves-reason-${entry.reason}`)}</Badge>}
                </span>
              </div>
              <Button variant="ghost" icon={History} onClick={() => setRestoring(entry)}>
                {t("action-restore")}
              </Button>
            </li>
          ))}
        </ul>
      )}
      <RestoreDialog gameId={gameId} entry={restoring} onClose={() => setRestoring(null)} />
    </div>
  );
}

function RestoreDialog({
  gameId,
  entry,
  onClose,
}: {
  gameId: string;
  entry: SaveEntry | null;
  onClose: () => void;
}) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const restore = useMutation({
    mutationFn: (chosen: SaveEntry) => api.restoreSaves(gameId, chosen.id, chosen.is_local),
    onSettled: () => client.invalidateQueries({ queryKey: keys.gameSaves(gameId) }),
  });
  const close = () => {
    restore.reset();
    onClose();
  };
  return (
    <Dialog
      isOpen={entry !== null}
      title={t("saves-restore-title")}
      closeLabel={t("action-close")}
      onClose={close}
      footer={
        restore.isSuccess ? (
          <Button data-autofocus onClick={close}>
            {t("action-close")}
          </Button>
        ) : (
          <>
            <Button variant="ghost" disabled={restore.isPending} onClick={close}>
              {t("action-cancel")}
            </Button>
            <Button
              icon={History}
              data-autofocus
              isLoading={restore.isPending}
              onClick={() => entry && restore.mutate(entry)}
            >
              {t("action-restore")}
            </Button>
          </>
        )
      }
    >
      {entry && !restore.isSuccess && (
        <p className="text-fg-muted">
          {t("saves-restore-body", {
            date: formatDate(locale, Number(entry.saved_at)),
            device: entry.device_name,
          })}
        </p>
      )}
      {restore.isSuccess && (
        <p role="status" className="text-fg">
          {t("saves-restored", { count: restore.data })}
        </p>
      )}
      {restore.isError && (
        <p role="alert" className="mt-3 text-danger">
          {describeError(t, restore.error)}
        </p>
      )}
    </Dialog>
  );
}
