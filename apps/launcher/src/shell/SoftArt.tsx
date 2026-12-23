import { useEffect, useState } from "react";
import { untilDrawable } from "../lib/artMemory";
import { useLoadedImage } from "../lib/useLoadedImage";

/** The blurred picture's size: the browser stretches it over the window. */
const WIDTH = 320;
const HEIGHT = 180;
/** How small the art gets on the way: fewer pixels, softer picture. */
const SMALLEST = 20;
/** Read back as soon as it is drawn, so it stays off the graphics card. */
const READ_BACK: CanvasRenderingContext2DSettings = { willReadFrequently: true };

/** Softened pictures by their source, newest last: known art shows at once. */
const softened = new Map<string, string>();
const MAX_SOFTENED = 50;
/** New art waits until the page's own entrance is over, so it never holds that up. */
const SOFTEN_AFTER_MS = 400;

function remember(src: string, picture: string) {
  softened.set(src, picture);
  const oldest = softened.keys().next().value;
  if (softened.size > MAX_SOFTENED && oldest !== undefined) softened.delete(oldest);
}

/** `image` cropped to 16:9 and blurred, by shrinking it and growing it back in steps. */
function soften(image: HTMLImageElement): string | null {
  const [canvas, scratch] = [document.createElement("canvas"), document.createElement("canvas")];
  for (const surface of [canvas, scratch]) {
    surface.width = WIDTH;
    surface.height = HEIGHT;
  }
  const target = canvas.getContext("2d", READ_BACK);
  const step = scratch.getContext("2d", READ_BACK);
  if (!target || !step) return null;
  target.imageSmoothingQuality = "high";
  step.imageSmoothingQuality = "high";
  const scale = Math.max(WIDTH / image.naturalWidth, HEIGHT / image.naturalHeight);
  const width = WIDTH / scale;
  const height = HEIGHT / scale;
  const left = (image.naturalWidth - width) / 2;
  const top = (image.naturalHeight - height) / 2;
  target.drawImage(image, left, top, width, height, 0, 0, WIDTH, HEIGHT);
  // Each pass halves or doubles the picture, so every pixel mixes with its neighbours.
  const resize = (from: number, to: number) => {
    const ratio = HEIGHT / WIDTH;
    step.clearRect(0, 0, WIDTH, HEIGHT);
    step.drawImage(canvas, 0, 0, from, from * ratio, 0, 0, to, to * ratio);
    target.clearRect(0, 0, WIDTH, HEIGHT);
    target.drawImage(scratch, 0, 0, to, to * ratio, 0, 0, to, to * ratio);
  };
  let size = WIDTH;
  for (; size > SMALLEST; size /= 2) resize(size, size / 2);
  for (; size < WIDTH; size *= 2) resize(size, size * 2);
  return canvas.toDataURL("image/png");
}

/** The softened picture of `src`, or null when it cannot be read. */
export async function softPicture(src: string): Promise<string | null> {
  const known = softened.get(src);
  if (known) return known;
  const image = new Image();
  // Local files come from another origin, whose pixels are only readable this way.
  image.crossOrigin = "anonymous";
  const hasLoaded = await new Promise<boolean>((resolve) => {
    image.onload = () => resolve(true);
    image.onerror = () => resolve(false);
    image.src = src;
  });
  if (!hasLoaded) return null;
  await untilDrawable(image);
  const picture = soften(image);
  if (picture) remember(src, picture);
  return picture;
}

/**
 * Game art, blurred once into a small picture. A CSS blur looks the same but
 * is drawn again for the whole window on every frame something moves, which
 * took a full processor core in the AppImage's web engine. A picture and not
 * a canvas on the page: that engine loses some of those.
 */
export function SoftArt({
  src,
  className,
  onReady,
}: {
  src: string;
  className: string;
  onReady: (picture: HTMLImageElement) => void;
}) {
  const [soft, setSoft] = useState<string | null>(() => softened.get(src) ?? null);
  useEffect(() => {
    if (softened.has(src)) return;
    let isCurrent = true;
    let timer: number | undefined;
    const image = new Image();
    // Local files come from another origin, whose pixels are only readable this way.
    image.crossOrigin = "anonymous";
    // Unreadable art never gets here: it leaves the plain background, like a game without art.
    image.onload = async () => {
      await untilDrawable(image);
      if (!isCurrent) return;
      timer = window.setTimeout(() => {
        const picture = soften(image);
        if (picture) remember(src, picture);
        setSoft(picture);
      }, SOFTEN_AFTER_MS);
    };
    image.src = src;
    return () => {
      isCurrent = false;
      window.clearTimeout(timer);
    };
  }, [src]);
  const loaded = useLoadedImage(soft ?? "", onReady);
  if (!soft) return null;
  return <img {...loaded} src={soft} alt="" draggable={false} className={className} />;
}
