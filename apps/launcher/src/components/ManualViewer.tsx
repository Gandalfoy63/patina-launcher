import type { ScanMedia } from "@patina/bindings/ScanMedia";
import { Button, cx, Dialog, Skeleton } from "@patina/ui";
import { useMutation, useQuery } from "@tanstack/react-query";
import { ChevronLeft, ChevronRight, ExternalLink, ZoomIn, ZoomOut } from "lucide-react";
import type { PDFDocumentProxy, RenderTask } from "pdfjs-dist";
import { GlobalWorkerOptions, getDocument } from "pdfjs-dist";
import workerUrl from "pdfjs-dist/build/pdf.worker.min.mjs?url";
import { useEffect, useRef, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { describeError, QueryError } from "./ErrorMessage";

GlobalWorkerOptions.workerSrc = workerUrl;

const ZOOM_STEPS = [0.5, 0.75, 1, 1.25, 1.5, 2, 3];
const FIT_ZOOM_INDEX = 2;

/**
 * Opens a manual with pdf.js. WebAssembly decoders stay off, so the page's
 * content security policy needs no `wasm-unsafe-eval`; the bytes come
 * through IPC, so it needs no `connect-src` either.
 */
async function openManual(mediaId: number): Promise<OpenManual> {
  const bytes = await api.readScanManual(mediaId);
  const task = getDocument({
    data: new Uint8Array(bytes),
    useWasm: false,
    enableXfa: false,
    stopAtErrors: false,
  });
  return { document: await task.promise, close: () => void task.destroy() };
}

type OpenManual = { document: PDFDocumentProxy; close: () => void };

/** One page, drawn to fit the viewer's width times the zoom. */
function ManualPage({
  manual,
  pageNumber,
  zoom,
}: {
  manual: PDFDocumentProxy;
  pageNumber: number;
  zoom: number;
}) {
  const { t } = useI18n();
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const frameRef = useRef<HTMLDivElement>(null);
  const [error, setError] = useState<unknown>(null);
  const [isDrawing, setIsDrawing] = useState(true);

  useEffect(() => {
    let task: RenderTask | null = null;
    let isCurrent = true;
    setIsDrawing(true);
    setError(null);
    const draw = async () => {
      const canvas = canvasRef.current;
      const frame = frameRef.current;
      if (!canvas || !frame) return;
      const page = await manual.getPage(pageNumber);
      if (!isCurrent) return;
      const natural = page.getViewport({ scale: 1 });
      const fitScale = frame.clientWidth / natural.width;
      const ratio = window.devicePixelRatio || 1;
      const viewport = page.getViewport({ scale: fitScale * zoom * ratio });
      canvas.width = Math.floor(viewport.width);
      canvas.height = Math.floor(viewport.height);
      canvas.style.width = `${Math.floor(viewport.width / ratio)}px`;
      canvas.style.height = `${Math.floor(viewport.height / ratio)}px`;
      task = page.render({ canvas, viewport });
      await task.promise;
      if (isCurrent) setIsDrawing(false);
    };
    draw().catch((reason: unknown) => {
      // A newer page or zoom cancels the drawing in progress.
      if (isCurrent) {
        setError(reason);
        setIsDrawing(false);
      }
    });
    return () => {
      isCurrent = false;
      task?.cancel();
    };
  }, [manual, pageNumber, zoom]);

  return (
    <div
      ref={frameRef}
      className="relative max-h-[70vh] w-full overflow-auto rounded-md bg-surface"
    >
      {isDrawing && <Skeleton className="absolute inset-0" />}
      {error !== null && (
        <p role="alert" className="p-4 text-danger">
          {t("manual-page-error")}
        </p>
      )}
      {/* Hidden while it is drawn, so a page fades in whole instead of filling up. */}
      <canvas
        ref={canvasRef}
        aria-label={t("manual-page", { page: pageNumber })}
        role="img"
        className={cx(
          "transition-opacity duration-(--duration-base) ease-standard",
          isDrawing && "opacity-0",
        )}
      />
    </div>
  );
}

/** A game manual, read inside Patina: pages, zoom, keyboard and controller. */
export function ManualViewer({
  media,
  title,
  onClose,
}: {
  media: ScanMedia;
  title: string;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const [pageNumber, setPageNumber] = useState(1);
  const [zoomIndex, setZoomIndex] = useState(FIT_ZOOM_INDEX);
  const manual = useQuery({
    queryKey: ["manual", media.id],
    queryFn: () => openManual(media.id),
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
    retry: false,
  });
  const openOutside = useMutation({ mutationFn: () => api.openScanManual(media.id) });
  const pageCount = manual.data?.document.numPages ?? 0;

  // The worker keeps the whole file: free it with the dialog.
  useEffect(() => {
    const opened = manual.data;
    return () => opened?.close();
  }, [manual.data]);

  const goTo = (next: number) => setPageNumber(Math.min(Math.max(1, next), pageCount || 1));
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "PageDown") setPageNumber((page) => Math.min(page + 1, pageCount || 1));
      if (event.key === "PageUp") setPageNumber((page) => Math.max(page - 1, 1));
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [pageCount]);

  return (
    <Dialog
      isOpen
      size="lg"
      title={title}
      closeLabel={t("action-close")}
      onClose={onClose}
      footer={
        <Button
          variant="ghost"
          icon={ExternalLink}
          isLoading={openOutside.isPending}
          onClick={() => openOutside.mutate()}
        >
          {t("manual-open-outside")}
        </Button>
      }
    >
      <div className="flex flex-col gap-3">
        {manual.isPending && <Skeleton className="h-[60vh] w-full" />}
        {manual.isLoadingError && (
          <QueryError error={manual.error} onRetry={() => void manual.refetch()} />
        )}
        {manual.data && pageCount === 0 && <p className="text-fg-muted">{t("manual-empty")}</p>}
        {manual.data && pageCount > 0 && (
          <>
            <div className="flex flex-wrap items-center gap-2">
              <Button
                variant="secondary"
                size="sm"
                icon={ChevronLeft}
                disabled={pageNumber <= 1}
                data-autofocus
                onClick={() => goTo(pageNumber - 1)}
              >
                {t("manual-previous")}
              </Button>
              <p className="text-fg tabular-nums" aria-live="polite">
                {t("manual-page-of", { page: pageNumber, count: pageCount })}
              </p>
              <Button
                variant="secondary"
                size="sm"
                icon={ChevronRight}
                disabled={pageNumber >= pageCount}
                onClick={() => goTo(pageNumber + 1)}
              >
                {t("manual-next")}
              </Button>
              <Button
                variant="ghost"
                size="sm"
                icon={ZoomOut}
                disabled={zoomIndex === 0}
                onClick={() => setZoomIndex((index) => Math.max(0, index - 1))}
              >
                {t("manual-zoom-out")}
              </Button>
              <Button
                variant="ghost"
                size="sm"
                icon={ZoomIn}
                disabled={zoomIndex === ZOOM_STEPS.length - 1}
                onClick={() => setZoomIndex((index) => Math.min(ZOOM_STEPS.length - 1, index + 1))}
              >
                {t("manual-zoom-in")}
              </Button>
            </div>
            <ManualPage
              manual={manual.data.document}
              pageNumber={pageNumber}
              zoom={ZOOM_STEPS[zoomIndex] ?? 1}
            />
          </>
        )}
        {openOutside.isError && (
          <p role="alert" className="text-danger">
            {describeError(t, openOutside.error)}
          </p>
        )}
      </div>
    </Dialog>
  );
}
