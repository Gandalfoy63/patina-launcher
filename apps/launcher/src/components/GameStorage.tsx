import { Button, Field, Select, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { Archive, ArchiveRestore, FolderInput, HardDrive, Trash2, Usb } from "lucide-react";
import { useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { formatBytes, formatDate } from "../lib/format";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";

function invalidateStorage(client: ReturnType<typeof useQueryClient>, gameId: string) {
  for (const key of [
    keys.movableGame(gameId),
    keys.gameArchive(gameId),
    keys.game(gameId),
    keys.folders,
    keys.moveSuggestions,
    keys.games,
  ]) {
    void client.invalidateQueries({ queryKey: key });
  }
}

/** An archived game: restore it where it was, or delete the archive. */
function ArchivedGame({ gameId }: { gameId: string }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const archive = useQuery({
    queryKey: keys.gameArchive(gameId),
    queryFn: () => api.getGameArchive(gameId),
  });
  const [isConfirming, setIsConfirming] = useState(false);
  const restore = useMutation({
    mutationFn: () => api.restoreGame(gameId),
    onSuccess: () => invalidateStorage(client, gameId),
  });
  const remove = useMutation({
    mutationFn: () => api.deleteGameArchive(gameId),
    onSuccess: () => invalidateStorage(client, gameId),
  });
  if (archive.isPending) return <Skeleton className="h-16" />;
  if (archive.isLoadingError) {
    return <QueryError error={archive.error} onRetry={() => void archive.refetch()} />;
  }
  if (!archive.data) return null;
  const error = restore.error ?? remove.error;
  return (
    <div className="flex flex-col gap-3">
      <p className="flex items-center gap-2 text-fg">
        <Archive aria-hidden size={16} />
        {t("storage-archived", {
          date: formatDate(locale, archive.data.created_at),
          size: formatBytes(locale, archive.data.archived_bytes),
          full: formatBytes(locale, archive.data.size_bytes),
        })}
      </p>
      <p className="break-all font-mono text-fg-muted text-xs">{archive.data.archive_path}</p>
      <div className="flex flex-wrap gap-2">
        <Button
          variant="secondary"
          icon={ArchiveRestore}
          isLoading={restore.isPending}
          disabled={remove.isPending}
          onClick={() => restore.mutate()}
        >
          {t("storage-restore")}
        </Button>
        {isConfirming ? (
          <>
            <Button
              variant="danger"
              icon={Trash2}
              className="fade-in"
              isLoading={remove.isPending}
              onClick={() => remove.mutate()}
            >
              {t("storage-delete-archive")}
            </Button>
            <Button variant="ghost" className="fade-in" onClick={() => setIsConfirming(false)}>
              {t("action-cancel")}
            </Button>
          </>
        ) : (
          <Button
            variant="ghost"
            icon={Trash2}
            disabled={restore.isPending}
            onClick={() => setIsConfirming(true)}
          >
            {t("storage-delete-archive")}
          </Button>
        )}
      </div>
      {isConfirming && (
        <p className="reveal-in text-fg-muted text-sm">{t("storage-delete-archive-confirm")}</p>
      )}
      {restore.isPending && (
        <p role="status" className="text-fg-muted text-sm">
          {t("storage-restoring")}
        </p>
      )}
      {error && (
        <p role="alert" className="text-danger">
          {describeError(t, error)}
        </p>
      )}
    </div>
  );
}

/** Moves a game Patina laid out to another library folder, such as a faster drive, or archives it. */
export function GameStorage({ gameId }: { gameId: string }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const movable = useQuery({
    queryKey: keys.movableGame(gameId),
    queryFn: () => api.getMovableGame(gameId),
  });
  const folders = useQuery({ queryKey: keys.folders, queryFn: api.listLibraryFolders });
  const archive = useQuery({
    queryKey: keys.gameArchive(gameId),
    queryFn: () => api.getGameArchive(gameId),
  });
  const [target, setTarget] = useState<number | null>(null);
  const [archiveTarget, setArchiveTarget] = useState<number | null>(null);
  const move = useMutation({
    mutationFn: (folderId: number) => api.moveGame(gameId, folderId),
    onSuccess: () => {
      setTarget(null);
      invalidateStorage(client, gameId);
    },
  });
  const exportGame = useMutation({
    mutationFn: async () => {
      const destination = await open({
        directory: true,
        multiple: false,
        title: t("storage-copy-to-drive"),
      });
      if (typeof destination !== "string") return null;
      return api.exportGameToDrive(gameId, destination);
    },
  });
  const archiveGame = useMutation({
    mutationFn: (folderId: number) => api.archiveGame(gameId, folderId),
    onSuccess: () => invalidateStorage(client, gameId),
  });

  if (movable.isPending || folders.isPending || archive.isPending) {
    return <Skeleton className="h-20" />;
  }
  if (archive.data) return <ArchivedGame gameId={gameId} />;
  if (movable.isLoadingError) {
    return <QueryError error={movable.error} onRetry={() => void movable.refetch()} />;
  }
  if (folders.isLoadingError) {
    return <QueryError error={folders.error} onRetry={() => void folders.refetch()} />;
  }
  const current = movable.data;
  if (!current) return <p className="text-fg-muted">{t("storage-not-movable")}</p>;
  const others = folders.data.filter((folder) => folder.path !== current && folder.is_available);
  const chosen = target ?? others[0]?.id ?? null;
  const available = folders.data.filter((folder) => folder.is_available);
  const archiveChosen = archiveTarget ?? others[0]?.id ?? available[0]?.id ?? null;
  const folderOptions = (list: typeof folders.data) =>
    list.map((folder) => ({
      value: String(folder.id),
      label:
        folder.free_bytes === null
          ? folder.path
          : t("storage-folder-free", {
              path: folder.path,
              free: formatBytes(locale, folder.free_bytes),
            }),
    }));

  return (
    <div className="flex flex-col gap-3">
      <p className="flex items-center gap-2 text-fg-muted">
        <HardDrive aria-hidden size={16} />
        <span className="break-all font-mono text-sm">{current}</span>
      </p>
      {others.length === 0 ? (
        <p className="text-fg-muted">{t("storage-no-other-folder")}</p>
      ) : (
        <form
          className="flex flex-wrap items-end gap-2"
          onSubmit={(event) => {
            event.preventDefault();
            if (chosen !== null) move.mutate(chosen);
          }}
        >
          <Field label={t("storage-move-to")} className="min-w-64 flex-1">
            {(id) => (
              <Select
                id={id}
                value={String(chosen)}
                onChange={(value) => setTarget(Number(value))}
                options={folderOptions(others)}
              />
            )}
          </Field>
          <Button
            type="submit"
            variant="secondary"
            icon={FolderInput}
            isLoading={move.isPending}
            disabled={chosen === null}
          >
            {t("storage-move")}
          </Button>
        </form>
      )}
      {move.isPending && (
        <p role="status" className="text-fg-muted text-sm">
          {t("storage-moving")}
        </p>
      )}
      {move.isSuccess && (
        <p role="status" className="text-fg-muted text-sm">
          {t("storage-moved")}
        </p>
      )}
      {move.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, move.error)}
        </p>
      )}
      <form
        className="flex flex-wrap items-end gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          if (archiveChosen !== null) archiveGame.mutate(archiveChosen);
        }}
      >
        <Field
          label={t("storage-archive-in")}
          description={t("storage-archive-hint")}
          className="min-w-64 flex-1"
        >
          {(id) => (
            <Select
              id={id}
              value={String(archiveChosen)}
              onChange={(value) => setArchiveTarget(Number(value))}
              options={folderOptions(available)}
            />
          )}
        </Field>
        <Button
          type="submit"
          variant="secondary"
          icon={Archive}
          isLoading={archiveGame.isPending}
          disabled={archiveChosen === null || move.isPending}
        >
          {t("storage-archive")}
        </Button>
      </form>
      {archiveGame.isPending && (
        <p role="status" className="text-fg-muted text-sm">
          {t("storage-archiving")}
        </p>
      )}
      {archiveGame.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, archiveGame.error)}
        </p>
      )}
      <div className="flex flex-col gap-2">
        <p className="text-fg-muted text-sm">{t("storage-copy-hint")}</p>
        <Button
          variant="secondary"
          icon={Usb}
          className="self-start"
          isLoading={exportGame.isPending}
          disabled={move.isPending || archiveGame.isPending}
          onClick={() => exportGame.mutate()}
        >
          {t("storage-copy-to-drive")}
        </Button>
        {exportGame.isPending && (
          <p role="status" className="text-fg-muted text-sm">
            {t("storage-copying")}
          </p>
        )}
        {exportGame.data && (
          <p role="status" className="break-all text-fg-muted text-sm">
            {t("storage-copied", { path: exportGame.data })}
          </p>
        )}
        {exportGame.isError && (
          <p role="alert" className="text-danger">
            {describeError(t, exportGame.error)}
          </p>
        )}
      </div>
    </div>
  );
}
