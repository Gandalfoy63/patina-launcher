import { useCallback, useEffect, useRef } from "react";

/**
 * Calls `onLoaded` once per picture, when it is loaded. `onLoad` alone misses
 * some: a picture the engine still holds can be loaded before React listens,
 * and WebKit then sends no event, so what waits for it would never show.
 * Spread the result on the `<img>`.
 */
export function useLoadedImage(src: string, onLoaded: (image: HTMLImageElement) => void) {
  const image = useRef<HTMLImageElement>(null);
  const told = useRef<string | null>(null);
  const latest = useRef(onLoaded);
  useEffect(() => {
    latest.current = onLoaded;
  });
  const onLoad = useCallback(() => {
    if (!image.current || told.current === src) return;
    told.current = src;
    latest.current(image.current);
  }, [src]);
  useEffect(() => {
    if (image.current?.complete && image.current.naturalWidth > 0) onLoad();
  }, [onLoad]);
  return { ref: image, onLoad };
}
