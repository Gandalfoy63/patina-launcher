import type { GameSummary } from "@patina/bindings/GameSummary";
import type { Store } from "@patina/bindings/Store";
import type { SystemScan } from "@patina/bindings/SystemScan";
import { Button, CARTRIDGE, isMotionReduced, waitForMotion } from "@patina/ui";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { RotateCw } from "lucide-react";
import {
  type CSSProperties,
  type RefObject,
  useEffect,
  useEffectEvent,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { StoreIcon } from "../../components/BrandIcon";
import { QueryError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import { hasArt, isSoftware } from "../../lib/art";
import { api, fileUrl } from "../../lib/ipc";
import { storeLabel } from "../../lib/labels";
import { keys } from "../../lib/queries";
import { ArrowButton } from "./ArrowButton";
import { PLACEMENTS, type StepProps, TIMING, useStageLogo } from "./stage";
import "./gather.css";

const LIBRARY_CHANGED_EVENT = "library-changed";
/** The first import, kept so that coming back from the Depot step does not run it again. */
const FIRST_IMPORT_KEY = ["onboarding", "first-import"] as const;

/** A quick computer finds everything at once; the logo still gets a turn or two. */
const MIN_SPIN_MS = 1500;
/** The stores are out and seated before the first cover leaves one. */
const RING_LEAD_MS = 750;
const STORE_STAGGER_MS = 70;
const COUNT_UP_MS = 1100;
/** Everything is pulled into the cartridge, then the logo leaves for the top. */
const PULL_IN_MS = 440;

export function Gather({ phase, onNext }: StepProps) {
  const { t, locale } = useI18n();
  const { setLogo, waitForSpinEnd } = useStageLogo();
  const {
    outcome,
    error,
    retry,
    games,
    stores: detected,
    unreadStores,
    retryImport,
    isImporting,
  } = useFoundGames();
  // Already gathered (back from the Depot step): nothing to spin for.
  const [hasSpun, setHasSpun] = useState(outcome === "found" || outcome === "none");
  const [act, setAct] = useState<"waiting" | "ring" | "stream">("waiting");
  const [isPulledIn, setIsPulledIn] = useState(false);
  const isLeaving = isPulledIn || phase === "exit";
  const isScanning = outcome === "pending" || !hasSpun;
  const isFound = !isScanning && outcome === "found";

  const { ref: stageRef, size } = useSize();
  const { stores, covers, gameCount } = useMemo(
    () => arrangeLibrary(detected, games),
    [detected, games],
  );
  const hasUnread = unreadStores.length > 0;
  const spots = useMemo(
    () => ringSpots(stores.length, size, hasUnread),
    [stores.length, size, hasUnread],
  );

  const hasSpunLogo = useRef(false);
  const showScanning = useEffectEvent((isSpinning: boolean) => {
    if (isSpinning) hasSpunLogo.current = true;
    setLogo({ placement: "center", form: "patina", motion: isSpinning ? "spin" : "still" });
  });
  useEffect(() => showScanning(isScanning), [isScanning]);

  useEffect(() => {
    let isCurrent = true;
    void waitForMotion(MIN_SPIN_MS).then(() => {
      if (isCurrent) setHasSpun(true);
    });
    return () => {
      isCurrent = false;
    };
  }, []);

  useEffect(() => {
    if (!isFound) return;
    let isCurrent = true;
    const play = async () => {
      // The stores come out on the hit that ends the spin. Back from the Depot
      // step there is none: they wait for the logo to be in the middle.
      await (hasSpunLogo.current ? waitForSpinEnd() : waitForMotion(TIMING.logoMove));
      if (!isCurrent) return;
      setAct("ring");
      await waitForMotion(RING_LEAD_MS);
      if (isCurrent) setAct("stream");
    };
    void play();
    return () => {
      isCurrent = false;
      setAct("waiting");
    };
  }, [isFound, waitForSpinEnd]);

  const streamRef = useRef<HTMLDivElement>(null);
  const ringRef = useRef<HTMLUListElement>(null);
  const rippleRef = useRef<SVGSVGElement>(null);
  useCoverStream({
    isRunning: act === "stream" && !isLeaving,
    covers,
    spots,
    streamRef,
    onLaunch: (storeIndex) => nudge(ringRef.current?.children[storeIndex]?.firstElementChild, 1.07),
    onArrive: () => swallow(rippleRef.current),
  });

  const hasLeft = useRef(false);
  const leave = async () => {
    if (hasLeft.current) return;
    hasLeft.current = true;
    setIsPulledIn(true);
    await waitForMotion(PULL_IN_MS);
    setLogo({ placement: "top", form: "depot", motion: "still" });
    onNext();
  };

  const storesWithGames = stores.filter((store) => store.gameCount > 0).length;
  const storesLine = t("onboarding-gather-stores", { count: storesWithGames });
  const unreadLine = hasUnread
    ? t("onboarding-gather-unread", {
        stores: new Intl.ListFormat(locale, { type: "conjunction" }).format(
          unreadStores.map((store) => storeLabel(t, store)),
        ),
      })
    : null;
  const unreadNotice = unreadLine && (
    <div className="mt-2 flex flex-wrap items-center justify-center gap-2 text-sm text-warning">
      <span aria-hidden>{unreadLine}</span>
      <Button
        variant="ghost"
        size="sm"
        icon={RotateCw}
        isLoading={isImporting}
        onClick={retryImport}
      >
        {t("action-retry")}
      </Button>
    </div>
  );
  const isRingOut = act !== "waiting";
  const isContinueShown = !isScanning && (outcome !== "found" || act === "stream");

  return (
    <div
      ref={stageRef}
      className="gather absolute inset-0 overflow-hidden"
      data-leaving={isLeaving || undefined}
      style={
        {
          "--gather-x": `${PLACEMENTS.center.x * 100}%`,
          "--gather-y": `${PLACEMENTS.center.y * 100}%`,
        } as CSSProperties
      }
    >
      {/* Outside the status: the error block announces itself. */}
      {!isScanning && outcome === "error" && (
        <h1 className="sr-only">{t("onboarding-gather-title")}</h1>
      )}
      {/* The result once, for screen readers: the visible count runs through every number. */}
      <div role="status" className="sr-only">
        {isScanning && <h1>{t("onboarding-gather-scanning")}</h1>}
        {isFound && (
          <>
            <h1>{t("onboarding-gather-found", { count: gameCount })}</h1>
            <p>{storesLine}</p>
          </>
        )}
        {!isScanning && outcome === "none" && <h1>{t("onboarding-gather-none")}</h1>}
        {!isScanning && outcome !== "error" && unreadLine && <p>{unreadLine}</p>}
      </div>

      <div ref={streamRef} aria-hidden className="gather-stream">
        <svg
          ref={rippleRef}
          aria-hidden
          viewBox={CARTRIDGE_BOX}
          width={CARTRIDGE_WIDTH}
          height={PLACEMENTS.center.size}
          overflow="visible"
          className="gather-ripple"
        >
          <path d={CARTRIDGE} className="fill-none stroke-brand" strokeWidth={5} />
        </svg>
        {isFound && FLIGHT_IDS.map((id) => <Flight key={id} />)}
      </div>

      {isFound && size && (
        <ul
          ref={ringRef}
          aria-label={storesLine}
          aria-hidden={!isRingOut || undefined}
          className="gather-ring"
          data-out={isRingOut || undefined}
        >
          {stores.map((store, index) => (
            <StoreTile
              key={store.store}
              store={store}
              spot={spots[index] ?? CENTER_SPOT}
              delayMs={index * STORE_STAGGER_MS}
            />
          ))}
        </ul>
      )}

      <div className="gather-caption">
        {(isScanning || (isFound && !isRingOut)) && (
          <div aria-hidden className="gather-scanning" data-done={!isScanning || undefined}>
            <div className="gather-rise">
              <p className="gather-breathe text-fg-muted text-lg">
                {t("onboarding-gather-scanning")}
              </p>
            </div>
          </div>
        )}
        {isFound && isRingOut && (
          <div className="gather-rise">
            <div aria-hidden>
              <FoundCount total={gameCount} />
              <p className="mt-1 text-fg-muted text-sm tabular-nums">{storesLine}</p>
            </div>
            {unreadNotice}
          </div>
        )}
        {!isScanning && outcome === "none" && (
          <div className="gather-rise max-w-md">
            <p aria-hidden className="text-fg-muted">
              {t("onboarding-gather-none")}
            </p>
            {unreadNotice}
          </div>
        )}
        {!isScanning && outcome === "error" && (
          <div className="gather-rise gather-error">
            <QueryError error={error} onRetry={retry} />
          </div>
        )}
      </div>

      {isContinueShown && (
        <div className="gather-continue">
          <div className="gather-rise">
            <ArrowButton autoFocus onClick={() => void leave()}>
              {t("action-continue")}
            </ArrowButton>
          </div>
        </div>
      )}
    </div>
  );
}

/* What was found */

type Outcome = "pending" | "error" | "none" | "found";

const NO_GAMES: GameSummary[] = [];
const NO_STORES: SystemScan["stores"] = [];

/** Looks for the stores and imports their games, once, so the covers exist. */
function useFoundGames() {
  const client = useQueryClient();
  const scan = useQuery({ queryKey: keys.system, queryFn: api.scanSystem });
  const firstImport = useQuery({
    queryKey: FIRST_IMPORT_KEY,
    queryFn: async () => {
      const report = await api.importLibrary();
      // Read here, so the list below is never one cached before the import. Its
      // failure is not the import's: the library query below has it, and retries.
      await client
        .fetchQuery({ queryKey: keys.games, queryFn: api.listGames, staleTime: 0 })
        .catch(() => undefined);
      return report;
    },
    staleTime: Number.POSITIVE_INFINITY,
    // Nothing watches it during the next steps, however long they take.
    gcTime: Number.POSITIVE_INFINITY,
  });
  const library = useQuery({
    queryKey: keys.games,
    queryFn: api.listGames,
    enabled: firstImport.isSuccess,
  });

  // Some covers are fetched after the import; they join the stream as they land.
  useEffect(() => {
    const unlisten = listen(LIBRARY_CHANGED_EVENT, () => {
      void client.invalidateQueries({ queryKey: keys.games });
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [client]);

  // A failed refresh of data already on screen is not an error here.
  const failed = [scan, firstImport, library].filter(
    (query) => query.data === undefined && query.isError,
  );
  const games = firstImport.data ? library.data : undefined;
  const isEmpty = games?.length === 0;

  let outcome: Outcome = "pending";
  if (failed.some((query) => !query.isFetching)) outcome = "error";
  else if (scan.data && games) outcome = isEmpty ? "none" : "found";

  return {
    outcome,
    error: failed[0]?.error,
    retry: () => {
      for (const query of failed) void query.refetch();
    },
    // A store that cannot be read does not fail the import: its report says so.
    unreadStores: [
      ...new Set(
        firstImport.data?.sources
          .filter((source) => source.error !== null)
          .map((source) => source.store),
      ),
    ],
    retryImport: () => void firstImport.refetch(),
    isImporting: firstImport.isFetching,
    games: games ?? NO_GAMES,
    stores: scan.data?.stores ?? NO_STORES,
  };
}

type FoundStore = { store: Store; gameCount: number };
type Cover = { url: string; storeIndex: number };

/**
 * The stores around the logo, and the covers in flying order: each store in
 * turn, its most recently played games first. Every store found gets a
 * tile, and so does any other source the library already has games from.
 */
function arrangeLibrary(detected: SystemScan["stores"], games: GameSummary[]) {
  const counts = new Map<Store, number>(detected.map((found) => [found.store, 0]));
  for (const game of games) {
    for (const store of new Set(game.stores)) counts.set(store, (counts.get(store) ?? 0) + 1);
  }
  const stores: FoundStore[] = [...counts].map(([store, gameCount]) => ({ store, gameCount }));

  const queues: Cover[][] = stores.map(() => []);
  const recent = games
    .filter((game) => hasArt(game) && !isSoftware(game))
    .sort((left, right) => (right.last_played ?? 0) - (left.last_played ?? 0));
  for (const game of recent) {
    const storeIndex = stores.findIndex((found) => found.store === game.stores[0]);
    const url = fileUrl(game.cover_path);
    if (url) queues[storeIndex]?.push({ url, storeIndex });
  }
  const covers: Cover[] = [];
  const longest = Math.max(0, ...queues.map((queue) => queue.length));
  for (let turn = 0; turn < longest; turn += 1) {
    for (const queue of queues) {
      const cover = queue[turn];
      if (cover) covers.push(cover);
    }
  }
  return { stores, covers, gameCount: games.length };
}

/* The ring of stores */

type Size = { width: number; height: number };
/** Pixels from the logo's centre. */
type Point = { x: number; y: number };
type Spot = Point & { isLabelAbove: boolean };

const CENTER_SPOT: Spot = { x: 0, y: 0, isLabelAbove: false };
const RING_RADIUS_VMIN = 0.34;
/** From a tile's centre to the far end of its name and count. */
const TILE_REACH = 78;
/** The Continue button, the progress pips and the space around them. */
const FOOTER_ROOM = 128;
const EDGE_ROOM = 12;
/** Below this, a store straight under the logo would sit on the count. */
const TIGHT_RADIUS = 212;
/** The line under the count about stores that could not be read. */
const UNREAD_ROOM = 40;
/** The count's half width and where it sits, for covers to fly around it. */
const COUNT_HALF_WIDTH = 150;
const COUNT_Y = 120;

function useSize() {
  const ref = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState<Size | null>(null);
  useLayoutEffect(() => {
    const element = ref.current;
    if (!element) return;
    const measure = () => setSize({ width: element.clientWidth, height: element.clientHeight });
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  return { ref, size };
}

/**
 * Evenly spaced on a circle, the first one on top. A low window gets a wide
 * ellipse instead, turned half a step when a tile would land on the count.
 */
function ringSpots(count: number, size: Size | null, hasUnread: boolean): Spot[] {
  if (!size || count === 0) return [];
  const centerY = size.height * PLACEMENTS.center.y;
  const radius = Math.min(size.width, size.height) * RING_RADIUS_VMIN;
  const radiusY = Math.min(
    radius,
    centerY - TILE_REACH - EDGE_ROOM,
    size.height - centerY - FOOTER_ROOM - TILE_REACH,
  );
  const isTight = radiusY < TIGHT_RADIUS + (hasUnread ? UNREAD_ROOM : 0);
  const radiusX = isTight ? Math.max(radius, size.width * 0.33) : radiusY;
  const step = (2 * Math.PI) / count;
  const start = isTight && count % 2 === 0 ? step / 2 : 0;
  return Array.from({ length: count }, (_, index) => {
    const angle = start + index * step;
    const y = -Math.cos(angle) * radiusY;
    // Names point away from the logo, so covers never fly across them.
    return { x: Math.sin(angle) * radiusX, y, isLabelAbove: y < -1 };
  });
}

function StoreTile({ store, spot, delayMs }: { store: FoundStore; spot: Spot; delayMs: number }) {
  const { t } = useI18n();
  return (
    <li
      className="gather-store"
      style={
        {
          "--x": `${spot.x}px`,
          "--y": `${spot.y}px`,
          "--delay": `${delayMs}ms`,
        } as CSSProperties
      }
    >
      <span className="gather-tile">
        {/* A small cartridge label: the logo's 45-degree cut on the top right. */}
        <svg aria-hidden viewBox="0 0 60 60" className="absolute inset-0 size-full">
          <path
            d="M7 1 H43 L59 17 V53 A6 6 0 0 1 53 59 H7 A6 6 0 0 1 1 53 V7 A6 6 0 0 1 7 1 Z"
            className="fill-surface-raised stroke-border-strong"
            strokeWidth={1.5}
          />
        </svg>
        <StoreIcon store={store.store} size={28} className="relative text-fg" />
      </span>
      <span className="gather-store-name" data-above={spot.isLabelAbove || undefined}>
        <span className="font-semibold text-fg text-sm">{storeLabel(t, store.store)}</span>
        {store.gameCount > 0 && (
          <span className="text-fg-muted text-xs tabular-nums">
            {t("game-count", { count: store.gameCount })}
          </span>
        )}
      </span>
    </li>
  );
}

/** Runs up to the total, and on from there if more games turn up. */
function FoundCount({ total }: { total: number }) {
  const { t } = useI18n();
  // From two, so the sentence stays plural until it is done.
  const [shown, setShown] = useState(() => (isMotionReduced() ? total : Math.min(2, total)));
  const shownRef = useRef(shown);
  useEffect(() => {
    const from = shownRef.current;
    if (from === total) return;
    let frame = 0;
    const startedAt = performance.now();
    const run = (now: number) => {
      const progress = isMotionReduced() ? 1 : clamp01((now - startedAt) / COUNT_UP_MS);
      const next = Math.round(from + (total - from) * (1 - (1 - progress) ** 3));
      shownRef.current = next;
      setShown(next);
      if (progress < 1) frame = window.requestAnimationFrame(run);
    };
    frame = window.requestAnimationFrame(run);
    return () => window.cancelAnimationFrame(frame);
  }, [total]);
  return (
    <p className="font-semibold text-3xl text-fg tabular-nums">
      {t("onboarding-gather-found", { count: shown })}
    </p>
  );
}

/* The stream of covers */

/**
 * Two moving nodes per flight (cover and trail), so a full pool stays
 * within what a Steam Deck composites without dropping frames.
 */
const FLIGHT_IDS = Array.from({ length: 15 }, (_, index) => index);
const FLIGHT_MS = 1250;
const FLIGHT_STEPS = 18;
/** One pass over the library, then a slow trickle for as long as the step stays. */
const PASS_LIMIT = 60;
const PASS_INTERVAL_MS = 105;
const TRICKLE_INTERVAL_MS = 900;
/** The middle of the cartridge's P, from the cartridge's centre. */
const LETTER_CENTER: Point = { x: -6, y: -6 };
const COVER_END_SCALE = 0.14;

/** The cartridge's own box in the logo's grid. */
const CARTRIDGE_BOX = "56 24 144 208";
const CARTRIDGE_WIDTH = (PLACEMENTS.center.size * 144) / 208;

/** A cover and, behind it, the logo's own three speed streaks. */
function Flight() {
  return (
    <div className="gather-flight">
      <div className="gather-trail">
        <span className="bg-brand" />
        <span className="bg-brand" />
        <span className="bg-brand" />
      </div>
      <img
        alt=""
        decoding="async"
        draggable={false}
        className="gather-cover rounded-sm bg-surface-raised"
      />
    </div>
  );
}

function useCoverStream({
  isRunning,
  covers,
  spots,
  streamRef,
  onLaunch,
  onArrive,
}: {
  isRunning: boolean;
  covers: Cover[];
  spots: Spot[];
  streamRef: RefObject<HTMLDivElement | null>;
  onLaunch: (storeIndex: number) => void;
  onArrive: () => void;
}) {
  // Always the latest covers and spots: art still arriving, a resized window.
  const passLength = useEffectEvent(() => Math.min(PASS_LIMIT, covers.length));
  const coverAt = useEffectEvent((turn: number) => covers[turn % covers.length]);
  const spotOf = useEffectEvent((cover: Cover) => spots[cover.storeIndex]);
  const launched = useEffectEvent(onLaunch);
  const arrived = useEffectEvent(onArrive);

  useEffect(() => {
    const layer = streamRef.current;
    if (!isRunning || !layer || isMotionReduced()) return;
    const free = Array.from(layer.querySelectorAll<HTMLElement>(".gather-flight"));
    // Covers in the air when this ends keep flying: the layer carries them in.
    let isStopped = false;
    let timer = 0;
    let turn = 0;

    const fly = async (flight: HTMLElement, cover: Cover, seed: number) => {
      const image = flight.querySelector("img");
      const trail = flight.querySelector<HTMLElement>(".gather-trail");
      if (!image || !trail) return;
      image.src = cover.url;
      // Decoded first, so a cover never pops in halfway. A broken file just does not fly.
      const isReady = await image.decode().then(
        () => true,
        () => false,
      );
      const spot = spotOf(cover);
      if (isStopped) return;
      if (isReady && spot) {
        const frames = flightFrames(spot, seed);
        launched(cover.storeIndex);
        trail.animate(frames.trail, FLIGHT_MS);
        const flown = image.animate(frames.cover, FLIGHT_MS);
        const hasLanded = await flown.finished.then(
          () => true,
          () => false,
        );
        if (isStopped) return;
        if (hasLanded) arrived();
      }
      free.push(flight);
    };

    const tick = () => {
      const isPassing = turn < passLength();
      const cover = coverAt(turn);
      if (cover && document.visibilityState === "visible") {
        const flight = free.shift();
        if (flight) {
          void fly(flight, cover, turn);
          turn += 1;
        }
      }
      timer = window.setTimeout(tick, isPassing ? PASS_INTERVAL_MS : TRICKLE_INTERVAL_MS);
    };
    tick();
    return () => {
      isStopped = true;
      window.clearTimeout(timer);
    };
  }, [isRunning, streamRef]);
}

/**
 * One flight from a store to the P: grows out from behind the tile, bends
 * along a curve, speeds up and shrinks into the letter. Sampled into
 * keyframes so the compositor runs it alone.
 */
function flightFrames(from: Spot, seed: number): { cover: Keyframe[]; trail: Keyframe[] } {
  const control = flightControl(from, seed);
  // A slight lean, different for each cover and gone by the time it lands.
  const lean = (pseudoRandom(seed) - 0.5) * 24;
  const cover: Keyframe[] = [];
  const trail: Keyframe[] = [];
  let heading = 0;
  for (let step = 0; step <= FLIGHT_STEPS; step += 1) {
    const time = step / FLIGHT_STEPS;
    const along = 0.35 * time + 0.65 * time ** 3;
    const speed = (0.35 + 1.95 * time ** 2) / 2.3;
    const x = bezier(from.x, control.x, LETTER_CENTER.x, along);
    const y = bezier(from.y, control.y, LETTER_CENTER.y, along);
    const angle = headingAt(from, control, along);
    // Unwrapped: a turn past 180 degrees must not spin the trail back around.
    heading = step === 0 ? angle : heading + shortestTurn(angle - heading);

    const grown = 0.4 + 0.6 * smooth(time / 0.2);
    const scale = grown * (1 - (1 - COVER_END_SCALE) * smooth((along - 0.55) / 0.45));
    const position = `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px)`;
    cover.push({
      transform: `${position} rotate(${(lean * (1 - along)).toFixed(2)}deg) scale(${scale.toFixed(3)})`,
      opacity: smooth(time / 0.1) * (1 - smooth((time - 0.94) / 0.06)),
    });
    trail.push({
      transform: `${position} rotate(${heading.toFixed(2)}deg) scale(${(scale * (0.25 + speed)).toFixed(3)}, ${scale.toFixed(3)})`,
      opacity: smooth((time - 0.12) / 0.25) * (1 - smooth((time - 0.92) / 0.08)),
    });
  }
  return { cover, trail };
}

/** The curve's middle point. Covers from below go around the count, not across it. */
function flightControl(from: Spot, seed: number): Point {
  const side = seed % 2 === 0 ? 1 : -1;
  const isUnderCount = from.y > COUNT_Y && Math.abs(from.x) < COUNT_HALF_WIDTH + 40;
  if (isUnderCount) {
    const way = Math.abs(from.x) < 1 ? side : Math.sign(from.x);
    return { x: way * COUNT_HALF_WIDTH * 2, y: COUNT_Y };
  }
  const bend = 0.14 + 0.16 * pseudoRandom(seed + 0.5);
  // Lower stores always bend upwards, over the count; the others to both sides.
  const way = from.y > 0 ? (from.x > 0 ? 1 : -1) : side;
  return {
    x: from.x / 2 + from.y * bend * way,
    y: from.y / 2 - from.x * bend * way,
  };
}

function bezier(from: number, control: number, to: number, at: number): number {
  const rest = 1 - at;
  return rest * rest * from + 2 * rest * at * control + at * at * to;
}

/** The direction of travel in degrees, from the curve's derivative. */
function headingAt(from: Point, control: Point, at: number): number {
  const x = (1 - at) * (control.x - from.x) + at * (LETTER_CENTER.x - control.x);
  const y = (1 - at) * (control.y - from.y) + at * (LETTER_CENTER.y - control.y);
  return (Math.atan2(y, x) * 180) / Math.PI;
}

function shortestTurn(degrees: number): number {
  return ((((degrees + 180) % 360) + 360) % 360) - 180;
}

function clamp01(value: number): number {
  return Math.min(1, Math.max(0, value));
}

function smooth(value: number): number {
  const at = clamp01(value);
  return at * at * (3 - 2 * at);
}

/** Between 0 and 1, the same for the same seed. */
function pseudoRandom(seed: number): number {
  const value = Math.sin((seed + 1) * 12.9898) * 43758.5453;
  return value - Math.floor(value);
}

/* Small reactions */

/** A quick tick up and back. One already ticking is left alone, so it never stutters. */
function nudge(element: Element | null | undefined, scale: number) {
  if (!element || element.getAnimations().some((running) => running.id === "nudge")) return;
  // The `scale` property, so the element keeps whatever transform it has.
  element.animate([{ scale: 1 }, { scale, offset: 0.35 }, { scale: 1 }], {
    id: "nudge",
    duration: 220,
    easing: "ease-out",
  });
}

/** A cover landed in the P: the cartridge swells a touch and an outline leaves it. */
function swallow(ripple: SVGSVGElement | null) {
  for (const drawing of document.querySelectorAll("[data-stage-logo] svg")) nudge(drawing, 1.035);
  if (!ripple || ripple.getAnimations().length > 0) return;
  ripple.animate(
    [
      { transform: "scale(1)", opacity: 0.55 },
      { transform: "scale(1.32)", opacity: 0 },
    ],
    { duration: 520, easing: "cubic-bezier(0.16, 1, 0.3, 1)" },
  );
}
