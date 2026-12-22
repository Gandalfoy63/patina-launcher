import { Button, Field, Select, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FolderInput, HardDrive } from "lucide-react";
import { useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { formatBytes } from "../lib/format";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";

/** Moves a game Patina laid out to another library folder, such as a faster drive. */
export function GameStorage({ gameId }: { gameId: string }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const movable = useQuery({
    queryKey: keys.movableGame(gameId),
    queryFn: () => api.getMovableGame(gameId),
  });
  const folders = useQuery({ queryKey: keys.folders, queryFn: api.listLibraryFolders });
  const [target, setTarget] = useState<number | null>(null);
  const move = useMutation({
    mutationFn: (folderId: number) => api.moveGame(gameId, folderId),
    onSuccess: () => {
      setTarget(null);
      for (const key of [
        keys.movableGame(gameId),
        keys.game(gameId),
        keys.folders,
        keys.moveSuggestions,
      ]) {
        void client.invalidateQueries({ queryKey: key });
      }
    },
  });

  if (movable.isPending || folders.isPending) return <Skeleton className="h-20" />;
  if (movable.isError) {
    return <QueryError error={movable.error} onRetry={() => void movable.refetch()} />;
  }
  if (folders.isError) {
    return <QueryError error={folders.error} onRetry={() => void folders.refetch()} />;
  }
  const current = movable.data;
  if (!current) return <p className="text-fg-muted">{t("storage-not-movable")}</p>;
  const others = folders.data.filter((folder) => folder.path !== current && folder.is_available);
  const chosen = target ?? others[0]?.id ?? null;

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
                options={others.map((folder) => ({
                  value: String(folder.id),
                  label:
                    folder.free_bytes === null
                      ? folder.path
                      : t("storage-folder-free", {
                          path: folder.path,
                          free: formatBytes(locale, folder.free_bytes),
                        }),
                }))}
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
    </div>
  );
}
