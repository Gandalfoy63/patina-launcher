/** The engine drops pictures nobody holds; these few large ones open at once. */
const KEPT = 12;
const kept = new Map<string, HTMLImageElement>();

/** Loads a large picture ahead of its page and holds it, newest first. */
export function keepArtReady(source: string | null): void {
  if (!source) return;
  const held = kept.get(source) ?? new Image();
  if (!held.src) held.src = source;
  kept.delete(source);
  kept.set(source, held);
  const oldest = kept.keys().next().value;
  if (kept.size > KEPT && oldest !== undefined) kept.delete(oldest);
}

/** A decode can hang in WebKitGTK: a loaded picture never waits longer for it. */
const DECODE_LIMIT_MS = 500;

/**
 * Resolves once a loaded picture can be drawn without a blank frame. A refused
 * or lost decode still leaves a picture, which is then decoded as it is drawn.
 */
export async function untilDrawable(image: HTMLImageElement): Promise<void> {
  const decoded = image.decode().catch(() => undefined);
  const limit = new Promise((resolve) => setTimeout(resolve, DECODE_LIMIT_MS));
  await Promise.race([decoded, limit]);
}

/** Pictures that have been on screen since the app started. */
const shown = new Set<string>();

/** Whether a page that opens with this picture is a return, so it needs no fade. */
export const hasBeenShown = (source: string) => shown.has(source);

export function noteShown(source: string): void {
  shown.add(source);
  keepArtReady(source);
}
