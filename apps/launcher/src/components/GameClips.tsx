import type { Clip } from "@patina/bindings/Clip";
import { EmptyState, glideList, IconButton, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Clapperboard, Trash2 } from "lucide-react";
import { useI18n } from "../i18n/I18nProvider";
import { formatBytes, formatRelativeTime } from "../lib/format";
import { api, fileUrl } from "../lib/ipc";
import { keys } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";

const SKELETON_CLIPS = 2;

/** Clips saved from the replay buffer for one game, newest first. */
export function GameClips({ gameId }: { gameId: string }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const clips = useQuery({ queryKey: keys.clips(gameId), queryFn: () => api.getClips(gameId) });
  const remove = useMutation({
    mutationFn: (clip: Clip) => api.deleteClip(clip.id),
    onSettled: () => client.invalidateQueries({ queryKey: keys.clips(gameId) }),
  });
  if (clips.isPending) {
    return (
      <div className="grid grid-cols-1 gap-4 md:grid-cols-2" aria-busy="true">
        {Array.from({ length: SKELETON_CLIPS }, (_, index) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
          <Skeleton key={index} className="aspect-video" />
        ))}
      </div>
    );
  }
  if (clips.isLoadingError) {
    return <QueryError error={clips.error} onRetry={() => void clips.refetch()} />;
  }
  if (clips.data.length === 0) {
    return (
      <EmptyState
        icon={Clapperboard}
        title={t("clips-empty-title")}
        description={t("clips-empty-description")}
      />
    );
  }
  return (
    <div className="flex flex-col gap-3">
      <ul ref={glideList} className="grid grid-cols-1 gap-4 md:grid-cols-2">
        {clips.data.map((clip) => {
          const source = fileUrl(clip.path);
          return (
            <li key={clip.id} className="flex flex-col gap-2">
              {source && (
                // biome-ignore lint/a11y/useMediaCaption: game footage has no captions
                <video
                  src={source}
                  controls
                  preload="metadata"
                  className="aspect-video w-full rounded-md bg-surface"
                />
              )}
              <div className="flex items-center justify-between gap-2">
                <span className="text-fg-muted text-sm tabular-nums">
                  {t(`clips-trigger-${clip.trigger}`)} ·{" "}
                  {formatRelativeTime(locale, clip.created_at)} ·{" "}
                  {formatBytes(locale, clip.size_bytes)}
                </span>
                <IconButton
                  icon={Trash2}
                  label={t("clips-delete")}
                  size="sm"
                  disabled={remove.isPending}
                  onClick={() => remove.mutate(clip)}
                />
              </div>
            </li>
          );
        })}
      </ul>
      {remove.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, remove.error)}
        </p>
      )}
    </div>
  );
}
