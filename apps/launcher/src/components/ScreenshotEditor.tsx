import { Button, cx, Dialog, Skeleton } from "@patina/ui";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Crop, Eraser, PenLine, Save, Square, Undo2 } from "lucide-react";
import { type PointerEvent, useEffect, useRef, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { describeError, QueryError } from "./ErrorMessage";

type Tool = "crop" | "box" | "pen" | "blur";
type Point = { x: number; y: number };

/** Undo keeps this many earlier versions; 4K pictures are large. */
const MAX_UNDO = 10;
/** Blurred areas become blocks this many pixels wide. */
const BLUR_BLOCK = 16;
const STROKE_WIDTH_RATIO = 0.004;
const MIN_STROKE = 3;
const MIN_AREA = 4;

function tokenColor(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

function area(from: Point, to: Point) {
  return {
    x: Math.round(Math.min(from.x, to.x)),
    y: Math.round(Math.min(from.y, to.y)),
    width: Math.round(Math.abs(to.x - from.x)),
    height: Math.round(Math.abs(to.y - from.y)),
  };
}

/** Hides an area behind coarse blocks: unreadable, unlike a light blur. */
function pixelate(context: CanvasRenderingContext2D, box: ReturnType<typeof area>) {
  const columns = Math.max(1, Math.ceil(box.width / BLUR_BLOCK));
  const rows = Math.max(1, Math.ceil(box.height / BLUR_BLOCK));
  const small = document.createElement("canvas");
  small.width = columns;
  small.height = rows;
  const smallContext = small.getContext("2d");
  if (!smallContext) return;
  smallContext.drawImage(context.canvas, box.x, box.y, box.width, box.height, 0, 0, columns, rows);
  context.save();
  context.imageSmoothingEnabled = false;
  context.drawImage(small, 0, 0, columns, rows, box.x, box.y, box.width, box.height);
  context.restore();
}

/** Crop, outline, draw on and blur a screenshot, saved as a new picture. */
export function ScreenshotEditor({
  gameId,
  path,
  onClose,
  onSaved,
}: {
  gameId: string;
  path: string;
  onClose: () => void;
  onSaved: (path: string) => void;
}) {
  const { t } = useI18n();
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const overlayRef = useRef<HTMLCanvasElement>(null);
  const [tool, setTool] = useState<Tool>("box");
  const [history, setHistory] = useState<ImageData[]>([]);
  const start = useRef<Point | null>(null);
  const [isReady, setIsReady] = useState(false);

  const picture = useQuery({
    queryKey: ["screenshot-bytes", gameId, path],
    queryFn: () => api.readScreenshot(gameId, path),
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
  });

  useEffect(() => {
    if (!picture.data) return;
    const url = URL.createObjectURL(new Blob([picture.data]));
    const image = new Image();
    image.onload = () => {
      const canvas = canvasRef.current;
      const overlay = overlayRef.current;
      const context = canvas?.getContext("2d");
      if (!canvas || !overlay || !context) return;
      canvas.width = overlay.width = image.naturalWidth;
      canvas.height = overlay.height = image.naturalHeight;
      context.drawImage(image, 0, 0);
      URL.revokeObjectURL(url);
      setIsReady(true);
    };
    image.src = url;
    return () => URL.revokeObjectURL(url);
  }, [picture.data]);

  const context = () => canvasRef.current?.getContext("2d") ?? null;
  const pointOf = (event: PointerEvent<HTMLCanvasElement>): Point => {
    const box = event.currentTarget.getBoundingClientRect();
    const canvas = event.currentTarget;
    return {
      x: ((event.clientX - box.left) / box.width) * canvas.width,
      y: ((event.clientY - box.top) / box.height) * canvas.height,
    };
  };
  const strokeWidth = () =>
    Math.max(MIN_STROKE, (canvasRef.current?.width ?? 0) * STROKE_WIDTH_RATIO);
  const remember = () => {
    const drawing = context();
    const canvas = canvasRef.current;
    if (!drawing || !canvas) return;
    const snapshot = drawing.getImageData(0, 0, canvas.width, canvas.height);
    setHistory((earlier) => [...earlier.slice(-(MAX_UNDO - 1)), snapshot]);
  };
  const undo = () => {
    const canvas = canvasRef.current;
    const overlay = overlayRef.current;
    const drawing = context();
    const last = history.at(-1);
    if (!canvas || !overlay || !drawing || !last) return;
    canvas.width = overlay.width = last.width;
    canvas.height = overlay.height = last.height;
    drawing.putImageData(last, 0, 0);
    setHistory((earlier) => earlier.slice(0, -1));
  };
  const clearOverlay = () => {
    const overlay = overlayRef.current;
    overlay?.getContext("2d")?.clearRect(0, 0, overlay.width, overlay.height);
  };

  const onDown = (event: PointerEvent<HTMLCanvasElement>) => {
    if (!isReady) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    start.current = pointOf(event);
    remember();
    if (tool === "pen") {
      const drawing = context();
      if (!drawing) return;
      drawing.strokeStyle = tokenColor("--color-danger");
      drawing.lineWidth = strokeWidth();
      drawing.lineCap = "round";
      drawing.lineJoin = "round";
      drawing.beginPath();
      drawing.moveTo(start.current.x, start.current.y);
    }
  };
  const onMove = (event: PointerEvent<HTMLCanvasElement>) => {
    const from = start.current;
    if (!from) return;
    const to = pointOf(event);
    if (tool === "pen") {
      const drawing = context();
      drawing?.lineTo(to.x, to.y);
      drawing?.stroke();
      return;
    }
    // The area being picked shows on the overlay canvas until released.
    const overlay = overlayRef.current?.getContext("2d");
    if (!overlay) return;
    clearOverlay();
    const box = area(from, to);
    overlay.strokeStyle = tokenColor(tool === "box" ? "--color-danger" : "--color-accent");
    overlay.lineWidth = strokeWidth();
    overlay.setLineDash(tool === "box" ? [] : [strokeWidth() * 2, strokeWidth() * 2]);
    overlay.strokeRect(box.x, box.y, box.width, box.height);
  };
  const onUp = (event: PointerEvent<HTMLCanvasElement>) => {
    const from = start.current;
    start.current = null;
    clearOverlay();
    if (!from || tool === "pen") return;
    const box = area(from, pointOf(event));
    const drawing = context();
    const canvas = canvasRef.current;
    const overlay = overlayRef.current;
    if (!drawing || !canvas || !overlay || box.width < MIN_AREA || box.height < MIN_AREA) {
      setHistory((earlier) => earlier.slice(0, -1));
      return;
    }
    if (tool === "box") {
      drawing.strokeStyle = tokenColor("--color-danger");
      drawing.lineWidth = strokeWidth();
      drawing.strokeRect(box.x, box.y, box.width, box.height);
    } else if (tool === "blur") {
      pixelate(drawing, box);
    } else {
      const kept = drawing.getImageData(box.x, box.y, box.width, box.height);
      canvas.width = overlay.width = box.width;
      canvas.height = overlay.height = box.height;
      drawing.putImageData(kept, 0, 0);
    }
  };

  const save = useMutation({
    mutationFn: async () => {
      const canvas = canvasRef.current;
      if (!canvas) throw new Error(t("editor-not-ready"));
      const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
      if (!blob) throw new Error(t("editor-not-ready"));
      return api.saveEditedScreenshot(gameId, new Uint8Array(await blob.arrayBuffer()));
    },
    onSuccess: onSaved,
  });

  const tools: { id: Tool; icon: typeof Crop; label: string }[] = [
    { id: "crop", icon: Crop, label: t("editor-crop") },
    { id: "box", icon: Square, label: t("editor-box") },
    { id: "pen", icon: PenLine, label: t("editor-pen") },
    { id: "blur", icon: Eraser, label: t("editor-blur") },
  ];

  return (
    <Dialog
      isOpen
      size="lg"
      title={t("editor-title")}
      closeLabel={t("action-close")}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("action-cancel")}
          </Button>
          <Button
            variant="secondary"
            icon={Save}
            isLoading={save.isPending}
            disabled={!isReady}
            onClick={() => save.mutate()}
          >
            {t("editor-save")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-3">
        <div role="toolbar" aria-label={t("editor-tools")} className="flex flex-wrap gap-2">
          {tools.map((item) => (
            <Button
              key={item.id}
              variant={tool === item.id ? "secondary" : "ghost"}
              icon={item.icon}
              // A ghost button has no border: without this the tools shift when one is picked.
              className={cx(tool !== item.id && "border border-transparent")}
              aria-pressed={tool === item.id}
              data-autofocus={item.id === "box" ? true : undefined}
              onClick={() => setTool(item.id)}
            >
              {item.label}
            </Button>
          ))}
          <Button variant="ghost" icon={Undo2} disabled={history.length === 0} onClick={undo}>
            {t("editor-undo")}
          </Button>
        </div>
        <p key={tool} className="fade-in text-fg-muted text-sm">
          {t(`editor-hint-${tool}`)}
        </p>
        {/* Until the picture is drawn: an empty canvas has another size. */}
        {!isReady && !picture.isError && <Skeleton className="aspect-video w-full" />}
        {picture.isError && (
          <QueryError error={picture.error} onRetry={() => void picture.refetch()} />
        )}
        <div className={isReady ? "fade-in relative mx-auto w-fit" : "hidden"}>
          <canvas
            ref={canvasRef}
            aria-label={t("editor-canvas")}
            className="block max-h-[60vh] max-w-full rounded-md"
          />
          <canvas
            ref={overlayRef}
            aria-hidden
            onPointerDown={onDown}
            onPointerMove={onMove}
            onPointerUp={onUp}
            className="absolute inset-0 h-full w-full cursor-crosshair touch-none"
          />
        </div>
        {save.isError && (
          <p role="alert" className="text-danger">
            {describeError(t, save.error)}
          </p>
        )}
      </div>
    </Dialog>
  );
}
