import { useEffect, useState } from "react";

/** How long something replaced stays mounted to fade out; longer than any such fade. */
const LEAVE_MS = 280;

type Swap<T> = { id: string | null; value: T; leaving: T | null; hasChanged: boolean };

/**
 * What was shown just before the current value, for as long as it needs to
 * fade out. A timer drops it, so it never stays when no animation runs.
 * `hasChanged` is false until the first change: a page's own arrival
 * already moves what it starts with.
 */
export function useLeaving<T>(value: T, id: string | null) {
  const [swap, setSwap] = useState<Swap<T>>({ id, value, leaving: null, hasChanged: false });
  if (swap.id !== id) setSwap({ id, value, leaving: swap.value, hasChanged: true });
  const { leaving, hasChanged } = swap;
  useEffect(() => {
    if (leaving === null) return;
    const timer = setTimeout(() => setSwap((now) => ({ ...now, leaving: null })), LEAVE_MS);
    return () => clearTimeout(timer);
  }, [leaving]);
  return { leaving, hasChanged };
}
