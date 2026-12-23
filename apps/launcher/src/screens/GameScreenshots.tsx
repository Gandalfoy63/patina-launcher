import type { LocalScreenshot } from "@patina/bindings/LocalScreenshot";
import type { ScreenshotGallery } from "@patina/bindings/ScreenshotGallery";
import { Badge, Button, cx, Dialog, EmptyState, glideList, IconButton, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import {
  ChevronLeft,
  ChevronRight,
  CircleAlert,
  CloudDownload,
  CloudUpload,
  FolderOpen,
  ImagePlus,
  Images,
  PenLine,
  Server,
  Trash2,
} from "lucide-react";
import { useEffect, useState } from "react";
import { describeError, QueryError } from "../components/ErrorMessage";
import { ScreenshotEditor } from "../components/ScreenshotEditor";
import { useI18n } from "../i18n/I18nProvider";
import { formatDate } from "../lib/format";
import { api, fileUrl } from "../lib/ipc";
import { keys } from "../lib/queries";

const IMAGE_EXTENSIONS = ["png", "jpg", "jpeg", "webp"];

/** A game's screenshots on this device and on the Depot. */
export function GameScreenshots({ gameId }: { gameId: string }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const gallery = useQuery({
    queryKey: keys.screenshots(gameId),
    queryFn: () => api.getScreenshots(gameId),
  });
  const [openIndex, setOpenIndex] = useState<number | null>(null);
  // The side the next picture comes from; 0 when the viewer just opened.
  const [direction, setDirection] = useState(0);
  const [editing, setEditing] = useState<string | null>(null);
  // The edited copy opens in the viewer, where it can go to the Depot feed.
  const showSaved = async (path: string) => {
    setEditing(null);
    await client.invalidateQueries({ queryKey: keys.screenshots(gameId) });
    const fresh = client.getQueryData<ScreenshotGallery>(keys.screenshots(gameId));
    const index = fresh?.local.findIndex((item) => item.path === path) ?? -1;
    setDirection(0);
    setOpenIndex(index >= 0 ? index : null);
  };
  const refresh = () => void client.invalidateQueries({ queryKey: keys.screenshots(gameId) });
  const add = useMutation({
    mutationFn: async () => {
      const picked = await open({
        multiple: true,
        title: t("screenshots-add"),
        filters: [{ name: t("edit-art-images"), extensions: IMAGE_EXTENSIONS }],
      });
      if (!picked || picked.length === 0) return;
      await api.addScreenshots(gameId, picked);
    },
    onSettled: refresh,
  });
  const upload = useMutation({
    mutationFn: (path: string) => api.uploadScreenshot(gameId, path),
    onSettled: refresh,
  });
  const download = useMutation({
    mutationFn: (id: string) => api.downloadScreenshot(gameId, id),
    onSettled: refresh,
  });
  const remove = useMutation({
    mutationFn: (shot: LocalScreenshot) => api.deleteScreenshot(gameId, shot.path),
    onSuccess: () => setOpenIndex(null),
    onSettled: refresh,
  });
  const removeFromDepot = useMutation({
    mutationFn: (id: string) => api.deleteDepotScreenshot(id),
    onSettled: refresh,
  });
  // Arrow keys move through the pictures while one is open.
  const count = gallery.data?.local.length ?? 0;
  const isOpen = openIndex !== null;
  useEffect(() => {
    if (!isOpen || count < 2) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
      const by = event.key === "ArrowLeft" ? -1 : 1;
      setDirection(by);
      setOpenIndex((index) => (index === null ? null : (index + by + count) % count));
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [isOpen, count]);
  // The neighbours load ahead, so the next picture is there when it slides in.
  const shots = gallery.data?.local;
  useEffect(() => {
    if (openIndex === null || !shots || shots.length < 2) return;
    for (const by of [-1, 1]) {
      const near = shots[(openIndex + by + shots.length) % shots.length];
      const source = near && fileUrl(near.path);
      if (source) new Image().src = source;
    }
  }, [openIndex, shots]);
  const error =
    add.error ?? upload.error ?? download.error ?? remove.error ?? removeFromDepot.error;

  if (gallery.isPending) return <Skeleton className="h-40" />;
  if (gallery.isLoadingError) {
    return <QueryError error={gallery.error} onRetry={() => void gallery.refetch()} />;
  }
  const { local, depot_only, is_depot_linked, is_depot_unavailable } = gallery.data;
  const shown = openIndex === null ? undefined : local[openIndex];
  const step = (by: number) => {
    setDirection(by);
    setOpenIndex((index) =>
      index === null || local.length === 0 ? null : (index + by + local.length) % local.length,
    );
  };

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap gap-2">
        <Button
          variant="secondary"
          icon={ImagePlus}
          isLoading={add.isPending}
          onClick={() => add.mutate()}
        >
          {t("screenshots-add")}
        </Button>
      </div>
      {is_depot_unavailable && (
        <p className="flex items-center gap-2 text-fg-muted">
          <CircleAlert aria-hidden size={16} className="text-warning" />
          {t("screenshots-depot-unavailable")}
        </p>
      )}
      {local.length === 0 && depot_only.length === 0 && (
        <EmptyState
          icon={Images}
          title={t("screenshots-empty")}
          description={t("screenshots-empty-help")}
        />
      )}
      {local.length > 0 && (
        <ul ref={glideList} className="grid grid-cols-[repeat(auto-fill,minmax(12rem,1fr))] gap-3">
          {local.map((shot, index) => (
            <li key={shot.path} className="relative">
              <button
                type="button"
                className="block aspect-video w-full overflow-hidden rounded-md border border-border bg-surface"
                aria-label={t("screenshots-open", { date: formatDate(locale, shot.taken_at) })}
                onClick={() => {
                  setDirection(0);
                  setOpenIndex(index);
                }}
              >
                <img
                  src={fileUrl(shot.path) ?? undefined}
                  alt=""
                  loading="lazy"
                  className="h-full w-full object-cover"
                />
              </button>
              {shot.depot_id && (
                <Badge tone="info" icon={Server} className="land-in absolute top-2 right-2">
                  {t("screenshots-on-depot")}
                </Badge>
              )}
            </li>
          ))}
        </ul>
      )}
      {depot_only.length > 0 && (
        <section aria-labelledby="depot-shots-heading" className="flex flex-col gap-2">
          <h3 id="depot-shots-heading" className="font-semibold text-fg">
            {t("screenshots-depot-only", { count: depot_only.length })}
          </h3>
          <ul ref={glideList} className="flex flex-col gap-2">
            {depot_only.map((shot) => (
              <li
                key={shot.id}
                className="flex items-center justify-between gap-3 rounded-md border border-border bg-surface px-3 py-2"
              >
                <span className="text-fg">{formatDate(locale, shot.taken_at)}</span>
                <span className="flex gap-2">
                  <Button
                    variant="secondary"
                    icon={CloudDownload}
                    isLoading={download.isPending && download.variables === shot.id}
                    onClick={() => download.mutate(shot.id)}
                  >
                    {t("action-get-screenshot")}
                  </Button>
                  <IconButton
                    icon={Trash2}
                    variant="ghost"
                    label={t("action-delete-from-depot")}
                    onClick={() => removeFromDepot.mutate(shot.id)}
                  />
                </span>
              </li>
            ))}
          </ul>
        </section>
      )}
      {error && (
        <p role="alert" className="text-danger">
          {describeError(t, error)}
        </p>
      )}

      <Dialog
        isOpen={shown !== undefined}
        size="lg"
        title={shown ? formatDate(locale, shown.taken_at) : ""}
        closeLabel={t("action-close")}
        onClose={() => setOpenIndex(null)}
        footer={
          shown && (
            <>
              <Button
                variant="ghost"
                icon={FolderOpen}
                onClick={() => void revealItemInDir(shown.path)}
              >
                {t("action-show-in-folder")}
              </Button>
              <Button
                variant="ghost"
                icon={PenLine}
                onClick={() => {
                  setEditing(shown.path);
                  setOpenIndex(null);
                }}
              >
                {t("editor-open")}
              </Button>
              {is_depot_linked && !shown.depot_id && (
                <Button
                  variant="secondary"
                  icon={CloudUpload}
                  isLoading={upload.isPending}
                  onClick={() => upload.mutate(shown.path)}
                >
                  {t("action-keep-on-depot")}
                </Button>
              )}
              {shown.depot_id && (
                <Button
                  variant="ghost"
                  icon={Trash2}
                  isLoading={removeFromDepot.isPending}
                  onClick={() => shown.depot_id && removeFromDepot.mutate(shown.depot_id)}
                >
                  {t("action-delete-from-depot")}
                </Button>
              )}
              {shown.source === "patina" && (
                <Button
                  variant="danger"
                  icon={Trash2}
                  isLoading={remove.isPending}
                  onClick={() => remove.mutate(shown)}
                >
                  {t("action-delete")}
                </Button>
              )}
            </>
          )
        }
      >
        {shown && (
          <div className="flex items-center gap-2">
            <IconButton
              icon={ChevronLeft}
              variant="ghost"
              label={t("action-previous")}
              disabled={local.length < 2}
              onClick={() => step(-1)}
            />
            {/* One frame for every picture, so the viewer never changes size between two. */}
            <div className="relative aspect-video max-h-[70vh] min-w-0 flex-1 overflow-hidden rounded-md">
              <div
                key={shown.path}
                className={cx(
                  "absolute inset-0",
                  direction > 0 && "shot-next",
                  direction < 0 && "shot-previous",
                )}
              >
                <img
                  src={fileUrl(shown.path) ?? undefined}
                  alt={t("screenshots-open", { date: formatDate(locale, shown.taken_at) })}
                  className="h-full w-full object-contain"
                />
              </div>
            </div>
            <IconButton
              icon={ChevronRight}
              variant="ghost"
              label={t("action-next")}
              disabled={local.length < 2}
              onClick={() => step(1)}
            />
          </div>
        )}
        {shown?.source === "steam" && (
          <p className="mt-3 text-fg-subtle text-sm">{t("screenshots-from-steam")}</p>
        )}
      </Dialog>
      {editing && (
        <ScreenshotEditor
          gameId={gameId}
          path={editing}
          onClose={() => setEditing(null)}
          onSaved={(path) => void showSaved(path)}
        />
      )}
    </div>
  );
}
