import type { ScanKind } from "@patina/bindings/ScanKind";
import type { ScanMedia } from "@patina/bindings/ScanMedia";
import { Badge, Button, Dialog, EmptyState, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { BookOpen, CircleAlert, ImageOff, Images } from "lucide-react";
import { lazy, Suspense, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { api, fileUrl } from "../lib/ipc";
import { keys } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";

// pdf.js is large: load it when a manual opens.
const ManualViewer = lazy(() =>
  import("./ManualViewer").then((module) => ({ default: module.ManualViewer })),
);

/** Kinds that can stand in for the game's art, and which art. */
const ART_FIELD: Partial<Record<ScanKind, "cover" | "logo">> = {
  box_front: "cover",
  box3d: "cover",
  wheel: "logo",
};

function ScanImage({ media, label }: { media: ScanMedia; label: string }) {
  const { t } = useI18n();
  const file = useQuery({
    queryKey: keys.scanFile(media.id),
    queryFn: () => api.getScanFile(media.id, media.format),
    staleTime: Number.POSITIVE_INFINITY,
  });
  if (file.isPending) return <Skeleton className="h-[70vh] w-full" />;
  if (file.isLoadingError) {
    return <QueryError error={file.error} onRetry={() => void file.refetch()} />;
  }
  const source = fileUrl(file.data);
  if (!source) return <EmptyState icon={ImageOff} title={t("scans-image-missing")} />;
  return <img src={source} alt={label} className="h-[70vh] w-full object-contain" />;
}

function ScanDialog({
  gameId,
  media,
  label,
  onClose,
}: {
  gameId: string;
  media: ScanMedia;
  label: string;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const client = useQueryClient();
  const field = ART_FIELD[media.kind];
  const useAsArt = useMutation({
    mutationFn: async () => {
      if (!field) return null;
      const path = await api.getScanFile(media.id, media.format);
      return api.setGameArt(gameId, field, path);
    },
    onSuccess: (detail) => {
      if (!detail) return;
      client.setQueryData(keys.game(gameId), detail);
      void client.invalidateQueries({ queryKey: keys.games });
      onClose();
    },
  });
  return (
    <Dialog
      isOpen
      size="lg"
      title={label}
      closeLabel={t("action-close")}
      onClose={onClose}
      footer={
        field && (
          <Button isLoading={useAsArt.isPending} onClick={() => useAsArt.mutate()}>
            {t(field === "cover" ? "scans-use-cover" : "scans-use-logo")}
          </Button>
        )
      }
    >
      <div className="flex flex-col gap-3">
        <ScanImage media={media} label={label} />
        {useAsArt.isError && (
          <p role="alert" className="text-danger">
            {describeError(t, useAsArt.error)}
          </p>
        )}
      </div>
    </Dialog>
  );
}

/** Box art, scans and manuals from ScreenScraper, through the Depot. */
export function GameScans({ gameId }: { gameId: string }) {
  const { t } = useI18n();
  const [opened, setOpened] = useState<ScanMedia | null>(null);
  const scans = useQuery({
    queryKey: keys.gameScans(gameId),
    queryFn: () => api.getGameScans(gameId),
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  });
  const [reading, setReading] = useState<ScanMedia | null>(null);

  if (scans.isPending) return <Skeleton className="h-24 max-w-xl" />;
  if (scans.isLoadingError) {
    return <QueryError error={scans.error} onRetry={() => void scans.refetch()} />;
  }
  const lookup = scans.data;
  if (lookup === null) {
    return <p className="max-w-xl text-fg-muted text-sm">{t("scans-unsupported")}</p>;
  }
  if (lookup.state === "not_configured") {
    return <p className="max-w-xl text-fg-muted text-sm">{t("scans-not-configured")}</p>;
  }
  if (lookup.state === "not_found") {
    return <EmptyState icon={ImageOff} title={t("scans-not-found")} />;
  }
  if (lookup.state === "unavailable") {
    return (
      <div className="flex max-w-xl items-center gap-2">
        <Badge tone="warning" icon={CircleAlert}>
          {t(`scans-unavailable-${lookup.reason}`)}
        </Badge>
        <Button variant="ghost" size="sm" onClick={() => void scans.refetch()}>
          {t("action-retry")}
        </Button>
      </div>
    );
  }
  const label = (media: ScanMedia) =>
    t("scans-item", { kind: t(`scans-kind-${media.kind}`), region: media.region.toUpperCase() });
  const images = lookup.media.filter((media) => media.kind !== "manual");
  const manuals = lookup.media.filter((media) => media.kind === "manual");
  if (lookup.media.length === 0) {
    return <EmptyState icon={ImageOff} title={t("scans-none", { title: lookup.title })} />;
  }
  return (
    <div className="flex max-w-3xl flex-col gap-4">
      <p className="text-fg-muted text-sm">{t("scans-description", { title: lookup.title })}</p>
      {manuals.length > 0 && (
        <div className="flex flex-wrap gap-2">
          {manuals.map((media) => (
            <Button key={media.id} icon={BookOpen} onClick={() => setReading(media)}>
              {t("scans-open-manual", { region: media.region.toUpperCase() })}
            </Button>
          ))}
        </div>
      )}
      {images.length > 0 && (
        <ul className="flex flex-wrap gap-2">
          {images.map((media) => (
            <li key={media.id}>
              <Button variant="ghost" size="sm" icon={Images} onClick={() => setOpened(media)}>
                {label(media)}
              </Button>
            </li>
          ))}
        </ul>
      )}
      {reading && (
        <Suspense fallback={<Skeleton className="h-24 max-w-xl" />}>
          <ManualViewer
            media={reading}
            title={t("scans-open-manual", { region: reading.region.toUpperCase() })}
            onClose={() => setReading(null)}
          />
        </Suspense>
      )}
      {opened && (
        <ScanDialog
          gameId={gameId}
          media={opened}
          label={label(opened)}
          onClose={() => setOpened(null)}
        />
      )}
    </div>
  );
}
