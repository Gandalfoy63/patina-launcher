import type { DiscoverFeed } from "@patina/bindings/DiscoverFeed";
import { useIsMutating, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { useNavigationType } from "react-router";
import { FEEDBACK_MUTATION } from "../../components/DiscoverCard";
import { api } from "../../lib/ipc";
import {
  CATALOG_CHANGED_EVENT,
  keys,
  LIBRARY_CHANGED_EVENT,
  NO_FILTERS,
  useCatalogRefresh,
} from "../../lib/queries";

/** How often the store is asked again while Discover stays open. The backend skips what is fresh. */
const CHECK_EVERY_MS = 10 * 60_000;
/** Coming back to the window asks too, but not at every switch between two windows. */
const CHECK_GAP_MS = 60_000;
/** A pressed Refresh waits this long for the store to have been read again. */
const REFRESH_LIMIT_MS = 60_000;
/** Reading it changes nothing at times, which is not announced: the date is looked at too. */
const REFRESH_LOOK_MS = 3_000;
/** Changes come in bursts: they are read once. */
const BURST_MS = 1_500;

const FEED_KEY = keys.discover(NO_FILTERS);

/** Which games are where: two feeds with the same one look the same. */
const outline = (feed: DiscoverFeed): string =>
  JSON.stringify(
    feed.rows.map((row) => [row.kind, row.subject, row.items.map((item) => item.key)]),
  );

/**
 * Discover's content, kept up to date without moving under the reader. What a
 * press changes shows at once. What changes on its own waits in `hasNew` until
 * `showNew`, unless it only updates games that stay where they are.
 */
export function useFreshFeed() {
  const client = useQueryClient();
  const isReturn = useNavigationType() === "POP";
  useCatalogRefresh();
  const feed = useQuery({
    queryKey: FEED_KEY,
    queryFn: () => api.getDiscover(NO_FILTERS),
    // Every change is announced, and read again below.
    staleTime: Number.POSITIVE_INFINITY,
  });
  const latest = feed.data;
  // Back finds Discover as it was left; what came meanwhile waits like the rest.
  const [left] = useState(() =>
    isReturn ? client.getQueryData<DiscoverFeed>(keys.leftFeed) : undefined,
  );
  const [shown, setShown] = useState(left ?? latest);
  /** The next change is nobody's press: it waits. */
  const [isHeld, setIsHeld] = useState(left !== undefined);
  const isRating = useIsMutating({ mutationKey: FEEDBACK_MUTATION }) > 0;
  const isSame = !latest || !shown || latest === shown || outline(latest) === outline(shown);
  // With new games waiting already, a thumb shows on its card alone: letting
  // them in would move every row under the pointer that gave it.
  if (isRating && isHeld && isSame) setIsHeld(false);
  // Taken away for another profile: nothing of it stays on screen.
  if (shown && !latest && feed.isPending) setShown(undefined);
  if (latest && latest !== shown && (isSame || !isHeld || !shown?.has_catalog)) setShown(latest);

  const lastShown = useRef(shown);
  useEffect(() => {
    lastShown.current = shown;
  }, [shown]);
  useEffect(
    () => () => {
      if (lastShown.current) client.setQueryData(keys.leftFeed, lastShown.current);
    },
    [client],
  );

  /** Ends the wait of a pressed Refresh; undefined while there is none. */
  const answer = useRef<(() => void) | undefined>(undefined);
  /** Ends it without one: something else found the store out of reach. */
  const stop = useRef<(() => void) | undefined>(undefined);
  const readFeed = useCallback(
    () => client.refetchQueries({ queryKey: FEED_KEY, exact: true }),
    [client],
  );

  useEffect(() => {
    let timer: number | undefined;
    const readSoon = () => {
      // A Refresh on its way reads everything again itself.
      if (answer.current) return;
      setIsHeld(true);
      window.clearTimeout(timer);
      timer = window.setTimeout(() => void readFeed(), BURST_MS);
    };
    // The first change of the store after the press is its answer. The backend goes
    // on reading store pages for a while: what those change waits like the rest.
    const onCatalog = () => (answer.current ? answer.current() : readSoon());
    const stops = [
      listen(CATALOG_CHANGED_EVENT, onCatalog),
      listen(LIBRARY_CHANGED_EVENT, readSoon),
    ];
    return () => {
      window.clearTimeout(timer);
      for (const stop of stops) void stop.then((unlisten) => unlisten());
    };
  }, [readFeed]);

  const refresh = useMutation({
    mutationFn: async () => {
      setIsHeld(false);
      const pressedAt = Date.now();
      const isAnswered = new Promise<"answered" | "stopped">((resolve) => {
        answer.current = () => resolve("answered");
        stop.current = () => resolve("stopped");
      });
      const isRead = () => {
        const readAt = client.getQueryData<DiscoverFeed>(FEED_KEY)?.updated_at ?? 0;
        return readAt * 1000 >= pressedAt - 1000;
      };
      try {
        await api.refreshCatalog(true);
        while (!isRead()) {
          const pause = new Promise((resolve) => window.setTimeout(resolve, REFRESH_LOOK_MS));
          const result = await Promise.race([isAnswered, pause]);
          await readFeed();
          if (result === "answered") break;
          if (result === "stopped") throw new Error("the store is out of reach");
          if (Date.now() - pressedAt > REFRESH_LIMIT_MS)
            throw new Error("the store did not answer");
        }
      } finally {
        answer.current = undefined;
        stop.current = undefined;
      }
      await Promise.all([
        client.invalidateQueries({ queryKey: keys.browseMenu }),
        client.invalidateQueries({ queryKey: keys.storePreview }),
      ]);
    },
  });

  useEffect(() => {
    let checkedAt = Date.now();
    const check = () => {
      if (document.hidden) return;
      checkedAt = Date.now();
      void api.refreshCatalog(false);
      void client.invalidateQueries({ queryKey: keys.browseMenu });
    };
    const checkOnReturn = () => {
      if (Date.now() - checkedAt > CHECK_GAP_MS) check();
    };
    const timer = window.setInterval(check, CHECK_EVERY_MS);
    window.addEventListener("focus", checkOnReturn);
    document.addEventListener("visibilitychange", checkOnReturn);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener("focus", checkOnReturn);
      document.removeEventListener("visibilitychange", checkOnReturn);
    };
  }, [client]);

  return {
    feed,
    shown,
    hasNew: isHeld && !isSame,
    showNew: () => {
      setIsHeld(false);
      setShown(latest);
    },
    refresh: () => refresh.mutate(),
    giveUp: () => stop.current?.(),
    isRefreshing: refresh.isPending,
    hasRefreshFailed: refresh.isError,
  };
}
