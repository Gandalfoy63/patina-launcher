import { api } from "./ipc";

/** Covers asked for at once: the rest wait, so a fast scroll does not flood the store. */
const MAX_READING = 6;

type Waiting = { start: () => void };

let reading = 0;
const waiting: Waiting[] = [];

function startNext() {
  while (reading < MAX_READING) {
    // The last one asked for is the one on screen now.
    const next = waiting.pop();
    if (!next) return;
    next.start();
  }
}

/**
 * A store game's cover, in turn. One whose card is gone before its turn
 * (`signal`) is never asked for.
 */
export function readStoreCover(catalogId: string, signal: AbortSignal): Promise<string | null> {
  return new Promise((resolve, reject) => {
    const entry: Waiting = {
      start: () => {
        signal.removeEventListener("abort", leave);
        reading += 1;
        api
          .getStoreCover(catalogId)
          .then(resolve, reject)
          .finally(() => {
            reading -= 1;
            startNext();
          });
      },
    };
    const leave = () => {
      const place = waiting.indexOf(entry);
      if (place >= 0) waiting.splice(place, 1);
      reject(signal.reason);
    };
    if (signal.aborted) {
      reject(signal.reason);
      return;
    }
    signal.addEventListener("abort", leave, { once: true });
    waiting.push(entry);
    startNext();
  });
}
