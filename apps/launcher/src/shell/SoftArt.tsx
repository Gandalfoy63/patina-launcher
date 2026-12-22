import { useEffect, useState } from "react";

/** The blurred picture's size: the browser stretches it over the window. */
const WIDTH = 320;
const HEIGHT = 180;
/** How small the art gets on the way: fewer pixels, softer picture. */
const SMALLEST = 20;
/** Read back as soon as it is drawn, so it stays off the graphics card. */
const READ_BACK: CanvasRenderingContext2DSettings = { willReadFrequently: true };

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
  const [soft, setSoft] = useState<string | null>(null);
  useEffect(() => {
    let isCurrent = true;
    const image = new Image();
    // Local files come from another origin, whose pixels are only readable this way.
    image.crossOrigin = "anonymous";
    image.src = src;
    image.decode().then(
      () => {
        if (isCurrent) setSoft(soften(image));
      },
      // Unreadable art leaves the plain background, like a game without art.
      () => undefined,
    );
    return () => {
      isCurrent = false;
    };
  }, [src]);
  if (!soft) return null;
  return (
    <img
      src={soft}
      alt=""
      draggable={false}
      onLoad={(event) => onReady(event.currentTarget)}
      className={className}
    />
  );
}
