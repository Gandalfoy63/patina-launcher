import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import type { GameSummary } from "@patina/bindings/GameSummary";
import type { TasteView } from "@patina/bindings/TasteView";
import {
  Button,
  CARTRIDGE,
  CartridgeMark,
  cx,
  EmptyState,
  isMotionReduced,
  Skeleton,
} from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { Gamepad2 } from "lucide-react";
import { type CSSProperties, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { describeError, QueryError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import { LaunchScene } from "../../launch/LaunchScene";
import { hasArt, isSoftware, onePerTitle } from "../../lib/art";
import { api, fileUrl } from "../../lib/ipc";
import { invalidateDiscover, keys, useGames } from "../../lib/queries";
import { ArrowButton } from "./ArrowButton";
import { type StepProps, useStageLogo } from "./stage";
import "./taste.css";

const CATALOG_CHANGED_EVENT = "catalog-changed";
/** Matches the keyframes in taste.css. */
const TILE_FALL_ANIMATION = "taste-tile-fall";
const FAVOURITE_MUTATION = ["set-favourite"] as const;

/** Space between tiles, in pixels. */
const TILE_GAP = 12;
/** Smaller than this and a cover stops being recognisable; the rest is left out. */
const TILE_MIN_WIDTH = 72;
/** A handful of games stays a row of covers, not a wall of posters. */
const TILE_MAX_WIDTH = 176;
/** Cut corner over width, as on the logo's cartridge (32 of 144). */
const NOTCH_RATIO = 32 / 144;

/** More would slide and fall at once than a Steam Deck draws smoothly. */
const MAX_TILES = 28;
const SKELETON_COUNT = 24;
/** Cartridges drawn beside the count; past that the number says it. */
const PIP_COUNT = 10;
const PIP_STEP = 14;
/** The badge lands sooner than the logo's intro: it answers a click. */
const BADGE_SPEED = 1.6;
/** Covers in the launch scene's box: three full rows, of which it drops the front one. */
const FINALE_COVERS = 36;

type TasteStepProps = StepProps & {
  /** Called once, when the finale is over and the library can show. */
  onFinished: () => void;
};

/** What the finale plays with, frozen so late data cannot move falling tiles. */
type Finale = {
  covers: string[];
  items: DiscoverItem[];
  wasPending: boolean;
  fromRect?: DOMRect;
};

/**
 * Step 5: games to seed recommendations, all on one screen. Leaving drops
 * the tiles into the void and hands over to the launch scene, which fills
 * its box with the same covers and takes the logo.
 */
export function TasteStep({ phase, onFinished }: TasteStepProps) {
  const { t } = useI18n();
  const client = useQueryClient();
  const { setLogo } = useStageLogo();
  const games = useGames();
  const candidates = useQuery({
    queryKey: keys.favouriteCandidates,
    queryFn: api.getFavouriteCandidates,
  });
  const taste = useQuery({ queryKey: keys.taste, queryFn: api.getTaste });
  const refresh = useMutation({ mutationFn: () => api.refreshCatalog(true) });
  const toggle = useToggleFavourite();
  const [finale, setFinale] = useState<Finale | null>(null);
  const [haveTilesFallen, setHaveTilesFallen] = useState(false);
  const hasFinished = useRef(false);
  const [brokenKeys, setBrokenKeys] = useState<ReadonlySet<string>>(new Set());
  const [regionRef, region] = useSize<HTMLDivElement>();

  useEffect(() => {
    setLogo({ placement: "top", form: "patina", motion: "still" });
  }, [setLogo]);

  // Store games arrive while the first catalog refresh runs, so the grid
  // refreshes when the catalog changes.
  const refreshCatalog = refresh.mutate;
  useEffect(() => {
    refreshCatalog();
    const unlisten = listen(CATALOG_CHANGED_EVENT, () => invalidateDiscover(client));
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [client, refreshCatalog]);

  // Games without artwork stay out, as on Home; if none has any, titles beat nothing.
  const offered = useMemo(() => {
    const all = candidates.data ?? [];
    const withArt = all.filter((item) => item.cover_path !== null);
    return withArt.length > 0 ? withArt : all;
  }, [candidates.data]);
  const items = finale?.items ?? offered;
  const isPending = finale ? finale.wasPending : candidates.isPending || taste.isPending;
  const count = isPending ? SKELETON_COUNT : Math.min(items.length, MAX_TILES);
  const fit = useMemo(() => fitGrid(count, region.width, region.height), [count, region]);
  const shown = useMemo(() => items.slice(0, fit.boxes.length), [items, fit]);
  const chosen = new Set(taste.data?.favourites.map((item) => item.key));
  const pickedCount = shown.filter((item) => chosen.has(item.key)).length;

  const startFinale = () => {
    if (finale) return;
    setFinale({
      items,
      wasPending: isPending,
      covers: finaleCovers({ shown, chosen, brokenKeys, games: games.data ?? [] }),
      fromRect: document.querySelector("[data-stage-logo]")?.getBoundingClientRect(),
    });
    // The launch scene draws its own logo from the same spot.
    setLogo({ placement: "hidden" });
  };

  const finish = () => {
    if (hasFinished.current) return;
    hasFinished.current = true;
    onFinished();
  };

  let content = null;
  if (isPending) {
    content = <SkeletonGrid fit={fit} />;
  } else if (candidates.isLoadingError) {
    content = (
      <div className="taste-reveal">
        <QueryError error={candidates.error} onRetry={() => void candidates.refetch()} />
      </div>
    );
  } else if (taste.isLoadingError) {
    content = (
      <div className="taste-reveal">
        <QueryError error={taste.error} onRetry={() => void taste.refetch()} />
      </div>
    );
  } else if (items.length === 0) {
    content = (
      <div className="taste-reveal">
        {refresh.isError ? (
          <QueryError error={refresh.error} onRetry={() => refreshCatalog()} />
        ) : (
          <EmptyState
            icon={Gamepad2}
            title={t("favourites-none-title")}
            description={t("favourites-none-description")}
          />
        )}
      </div>
    );
  } else if (!haveTilesFallen) {
    content = (
      <TileGrid
        items={shown}
        fit={fit}
        chosen={chosen}
        onToggle={(item) => toggle.mutate({ item, isFavourite: !chosen.has(item.key) })}
        onBroken={(key) => setBrokenKeys((current) => new Set(current).add(key))}
        onAllFallen={() => setHaveTilesFallen(true)}
      />
    );
  }

  return (
    <>
      <div
        className="taste-step absolute inset-0 flex flex-col items-center overflow-hidden"
        data-leaving={finale !== null || phase === "exit"}
        inert={finale !== null}
      >
        {/* Room for the stage logo, which sits at 10% of the height. */}
        <div aria-hidden className="taste-logo-room shrink-0" />

        <header className="flex shrink-0 flex-col items-center px-8 text-center">
          <h1 className="taste-reveal font-semibold text-3xl text-fg" style={revealDelays(60, 40)}>
            {t("onboarding-taste-title")}
          </h1>
          <p className="taste-reveal mt-2 text-fg-muted" style={revealDelays(130, 0)}>
            {t("onboarding-taste-body")}
          </p>
        </header>

        <div className="mt-6 flex min-h-0 w-full flex-1 px-8">
          <div
            ref={regionRef}
            className="relative flex min-h-0 min-w-0 flex-1 items-center justify-center"
          >
            {content}
          </div>
        </div>

        <footer
          className="taste-reveal grid w-full shrink-0 grid-cols-[1fr_auto_1fr] items-center gap-4 px-8 pt-6 pb-16"
          style={revealDelays(420, 0)}
        >
          <div>{!isPending && items.length > 0 && <PickCounter count={pickedCount} />}</div>
          <div className="flex items-center gap-3">
            <Button variant="ghost" size="lg" onClick={startFinale}>
              {t("action-skip")}
            </Button>
            <ArrowButton autoFocus onClick={startFinale}>
              {t("action-finish-setup")}
            </ArrowButton>
          </div>
          <div>
            {toggle.isError && (
              <p role="alert" className="text-right text-danger text-sm">
                {describeError(t, toggle.error)}
              </p>
            )}
          </div>
        </footer>
      </div>
      {finale && (
        <LaunchScene
          mode="finale"
          covers={finale.covers}
          fromRect={finale.fromRect}
          onDone={finish}
        />
      )}
    </>
  );
}

/**
 * Saves a pick at once and shows it at once: the marker answers the click,
 * not the round trip. A failed save takes only its own pick back.
 */
function useToggleFavourite() {
  const client = useQueryClient();
  const show = (item: DiscoverItem, isFavourite: boolean) =>
    client.setQueryData<TasteView>(keys.taste, (view) => {
      if (!view) return view;
      const others = view.favourites.filter((favourite) => favourite.key !== item.key);
      return { ...view, favourites: isFavourite ? [...others, item] : others };
    });
  return useMutation({
    mutationKey: FAVOURITE_MUTATION,
    // One at a time, so a quick on and off is saved in that order.
    scope: { id: "set-favourite" },
    mutationFn: ({ item, isFavourite }: { item: DiscoverItem; isFavourite: boolean }) =>
      api.setFavourite({ key: item.key, is_favourite: isFavourite }),
    onMutate: async ({ item, isFavourite }) => {
      show(item, isFavourite);
      // A refetch already on its way would bring the old picks back.
      await client.cancelQueries({ queryKey: keys.taste });
    },
    onError: (_error, { item, isFavourite }) => show(item, !isFavourite),
    onSettled: () => {
      // Only the last of a burst refetches, or it would undo the ones still waiting.
      if (client.isMutating({ mutationKey: FAVOURITE_MUTATION }) === 1) invalidateDiscover(client);
    },
  });
}

type Box = { left: number; top: number; row: number; column: number };
type Fit = { width: number; height: number; rows: number; boxes: Box[] };

/**
 * The largest 2:3 tiles that show `count` games in the area without
 * scrolling. When they would be smaller than the minimum, as many as fit at
 * that size are kept. The block is centred, and so is a last row that is not full.
 */
function fitGrid(count: number, areaWidth: number, areaHeight: number): Fit {
  if (count === 0 || areaWidth <= 0 || areaHeight <= 0) {
    return { width: 0, height: 0, rows: 0, boxes: [] };
  }
  const most = (space: number, tile: number) =>
    Math.max(1, Math.floor((space + TILE_GAP) / (tile + TILE_GAP)));
  const maxColumns = most(areaWidth, TILE_MIN_WIDTH);
  const maxRows = most(areaHeight, TILE_MIN_WIDTH * 1.5);
  const shown = Math.min(count, maxColumns * maxRows);

  let best = { width: 0, columns: 1, rows: 1, holes: Number.POSITIVE_INFINITY };
  for (let columns = 1; columns <= Math.min(shown, maxColumns); columns += 1) {
    const rows = Math.ceil(shown / columns);
    if (rows > maxRows) continue;
    const width = Math.floor(
      Math.min(
        TILE_MAX_WIDTH,
        (areaWidth - TILE_GAP * (columns - 1)) / columns,
        (areaHeight - TILE_GAP * (rows - 1)) / rows / 1.5,
      ),
    );
    const holes = columns * rows - shown;
    if (width > best.width || (width === best.width && holes <= best.holes)) {
      best = { width, columns, rows, holes };
    }
  }

  const width = Math.max(1, best.width);
  const height = Math.floor(width * 1.5);
  const span = (tiles: number, size: number) => tiles * size + (tiles - 1) * TILE_GAP;
  const top = Math.max(0, Math.round((areaHeight - span(best.rows, height)) / 2));
  const boxes = Array.from({ length: shown }, (_, index) => {
    const row = Math.floor(index / best.columns);
    const column = index % best.columns;
    const inRow = Math.min(best.columns, shown - row * best.columns);
    const left = Math.round((areaWidth - span(inRow, width)) / 2);
    return {
      left: left + column * (width + TILE_GAP),
      top: top + row * (height + TILE_GAP),
      row,
      column,
    };
  });
  return { width, height, rows: best.rows, boxes };
}

/** The element's size, known before the first paint and kept up to date. */
function useSize<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [size, setSize] = useState({ width: 0, height: 0 });
  useLayoutEffect(() => {
    const element = ref.current;
    if (!element) return;
    const measure = () => {
      const width = element.clientWidth;
      const height = element.clientHeight;
      setSize((current) =>
        current.width === width && current.height === height ? current : { width, height },
      );
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  return [ref, size] as const;
}

function boxStyle(fit: Fit, box: Box): CSSProperties {
  return { left: box.left, top: box.top, width: fit.width, height: fit.height };
}

function SkeletonGrid({ fit }: { fit: Fit }) {
  return (
    <div className="taste-reveal absolute inset-0" aria-busy="true">
      {fit.boxes.map((box, index) => (
        <Skeleton
          // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
          key={index}
          className="absolute rounded-sm"
          style={boxStyle(fit, box)}
        />
      ))}
    </div>
  );
}

type TileGridProps = {
  items: DiscoverItem[];
  fit: Fit;
  chosen: ReadonlySet<string>;
  onToggle: (item: DiscoverItem) => void;
  onBroken: (key: string) => void;
  /** The finale: the last tile is below the window. */
  onAllFallen: () => void;
};

function TileGrid({ items, fit, chosen, onToggle, onBroken, onAllFallen }: TileGridProps) {
  const { t } = useI18n();
  const listRef = useRef<HTMLUListElement>(null);
  // One Tab stop for the whole grid; the arrow keys move inside it.
  const [activeKey, setActiveKey] = useState<string | null>(null);
  const tabStop = items.some((item) => item.key === activeKey) ? activeKey : items[0]?.key;
  const fallenCount = useRef(0);
  useRefit(listRef, items, fit);

  return (
    <ul
      ref={listRef}
      className="absolute inset-0"
      aria-label={t("onboarding-taste-title")}
      onAnimationEnd={(event) => {
        if (event.animationName !== TILE_FALL_ANIMATION) return;
        fallenCount.current += 1;
        if (fallenCount.current >= items.length) onAllFallen();
      }}
    >
      {items.map((item, index) => {
        const box = fit.boxes[index];
        if (!box) return null;
        // Leans alternate with an uneven rhythm so the rows do not tilt as one.
        const lean = ((index * 7) % 5) - 2;
        const style = {
          "--notch": `${Math.round(fit.width * NOTCH_RATIO)}px`,
          "--taste-wave": box.row + box.column,
          "--taste-drop": box.column * 36 + (fit.rows - 1 - box.row) * 45,
          "--taste-lean": `${lean * 2 + 3}deg`,
          "--taste-tumble": `${(lean || 1) * 11}deg`,
        } as CSSProperties;
        return (
          <li
            key={item.key}
            data-key={item.key}
            className="absolute origin-top-left"
            style={boxStyle(fit, box)}
          >
            <TasteTile
              item={item}
              style={style}
              isChosen={chosen.has(item.key)}
              isTabStop={item.key === tabStop}
              onFocus={() => setActiveKey(item.key)}
              onToggle={() => onToggle(item)}
              onBroken={() => onBroken(item.key)}
            />
          </li>
        );
      })}
    </ul>
  );
}

/**
 * When games are added or removed, tiles that stay glide from their old
 * place and size to the new one. Resizing the window moves them at once.
 */
function useRefit(
  listRef: { readonly current: HTMLUListElement | null },
  items: DiscoverItem[],
  fit: Fit,
) {
  const previous = useRef<{ keys: string[]; fit: Fit } | null>(null);
  useLayoutEffect(() => {
    const before = previous.current;
    const itemKeys = items.map((item) => item.key);
    previous.current = { keys: itemKeys, fit };
    if (!before || before.keys.join("\n") === itemKeys.join("\n") || isMotionReduced()) return;
    for (const slot of listRef.current?.children ?? []) {
      if (!(slot instanceof HTMLElement)) continue;
      const key = slot.dataset.key ?? "";
      const from = before.fit.boxes[before.keys.indexOf(key)];
      const to = fit.boxes[itemKeys.indexOf(key)];
      if (!from || !to) continue;
      const scale = before.fit.width / fit.width;
      if (from.left === to.left && from.top === to.top && scale === 1) continue;
      slot.animate(
        [
          {
            transform: `translate(${from.left - to.left}px, ${from.top - to.top}px) scale(${scale})`,
          },
          { transform: "none" },
        ],
        { duration: 450, easing: "cubic-bezier(0.16, 1, 0.3, 1)" },
      );
    }
  }, [listRef, items, fit]);
}

/** `still` was already picked on arrival; `stamped` and `dropping` answer a press. */
type BadgeState = "none" | "still" | "stamped" | "dropping";

type TasteTileProps = {
  item: DiscoverItem;
  style: CSSProperties;
  isChosen: boolean;
  isTabStop: boolean;
  onFocus: () => void;
  onToggle: () => void;
  onBroken: () => void;
};

/** A cover that turns into a cartridge when picked: cut corner, frame and P badge. */
function TasteTile({
  item,
  style,
  isChosen,
  isTabStop,
  onFocus,
  onToggle,
  onBroken,
}: TasteTileProps) {
  const [hasFailed, setHasFailed] = useState(false);
  const [wasChosen, setWasChosen] = useState(isChosen);
  const [badge, setBadge] = useState<BadgeState>(isChosen ? "still" : "none");
  if (isChosen !== wasChosen) {
    setWasChosen(isChosen);
    setBadge(isChosen ? "stamped" : "dropping");
  }
  const source = hasFailed ? null : fileUrl(item.cover_path);
  return (
    <button
      type="button"
      aria-pressed={isChosen}
      title={item.title}
      tabIndex={isTabStop ? 0 : -1}
      onFocus={onFocus}
      onClick={onToggle}
      style={style}
      className="taste-tile relative block h-full w-full rounded-sm text-left outline-none focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 focus-visible:ring-offset-canvas"
    >
      <span
        data-badge={badge}
        className="taste-shell absolute inset-0 block overflow-hidden rounded-sm bg-surface-raised"
      >
        {source ? (
          <img
            src={source}
            alt=""
            decoding="async"
            draggable={false}
            onError={() => {
              setHasFailed(true);
              onBroken();
            }}
            className="h-full w-full object-cover"
          />
        ) : (
          <span
            aria-hidden
            className="line-clamp-4 break-words p-2 font-semibold text-fg-muted text-xs"
          >
            {item.title}
          </span>
        )}
        {/* The only gradient allowed: a scrim so the badge stays readable over art. */}
        <span
          aria-hidden
          className="taste-scrim absolute inset-0 bg-gradient-to-t from-scrim to-transparent"
        />
        <span aria-hidden className="taste-frame absolute inset-0 bg-brand" />
        {badge !== "none" && (
          <TileBadge
            key={badge === "stamped" ? "stamped" : "resting"}
            state={badge}
            onDropped={() => setBadge("none")}
          />
        )}
      </span>
      {badge === "stamped" && (
        <span
          aria-hidden
          className="taste-chip pointer-events-none absolute top-0 right-0 bg-brand"
        />
      )}
      <span className="sr-only">{item.title}</span>
    </button>
  );
}

function TileBadge({ state, onDropped }: { state: BadgeState; onDropped: () => void }) {
  const ref = useRef<HTMLSpanElement>(null);
  // The mark plays the logo's own intro, only faster.
  useLayoutEffect(() => {
    if (state !== "stamped") return;
    for (const animation of ref.current?.firstElementChild?.getAnimations({ subtree: true }) ??
      []) {
      animation.updatePlaybackRate(BADGE_SPEED);
    }
  }, [state]);
  return (
    <span
      ref={ref}
      aria-hidden
      data-badge={state}
      onAnimationEnd={(event) => {
        if (state === "dropping" && event.target === event.currentTarget) onDropped();
      }}
      className="taste-badge absolute bottom-1.5 left-1.5 flex size-7 items-center justify-center rounded-sm bg-canvas"
    >
      <CartridgeMark size={22} motion={state === "stamped" ? "intro" : "still"} />
    </span>
  );
}

/** How many of the games on screen are picked, with a cartridge for each. */
function PickCounter({ count }: { count: number }) {
  const { t } = useI18n();
  const pips = Math.min(count, PIP_COUNT);
  return (
    <div className="relative flex h-5 items-center">
      {Array.from({ length: PIP_COUNT }, (_, index) => (
        <svg
          // biome-ignore lint/suspicious/noArrayIndexKey: a fixed row of slots
          key={index}
          aria-hidden="true"
          data-on={index < pips}
          viewBox="56 24 144 208"
          height={14}
          width={10}
          className="taste-pip absolute top-[3px]"
          style={{ left: index * PIP_STEP }}
        >
          <path d={CARTRIDGE} className="fill-brand" />
        </svg>
      ))}
      <p
        aria-live="polite"
        className={cx(
          "taste-count whitespace-nowrap text-sm tabular-nums",
          count > 0 ? "text-fg" : "text-fg-subtle",
        )}
        style={{ transform: `translateX(${pips > 0 ? pips * PIP_STEP + 6 : 0}px)` }}
      >
        {t("onboarding-taste-picked", { count })}
      </p>
    </div>
  );
}

/** Real covers for the box: the picks first, then the other games shown, then the library. */
function finaleCovers({
  shown,
  chosen,
  brokenKeys,
  games,
}: {
  shown: DiscoverItem[];
  chosen: ReadonlySet<string>;
  brokenKeys: ReadonlySet<string>;
  games: GameSummary[];
}): string[] {
  const usable = shown.filter((item) => !brokenKeys.has(item.key));
  const inOrder: { title: string; cover_path: string | null }[] = [
    ...usable.filter((item) => chosen.has(item.key)),
    ...usable.filter((item) => !chosen.has(item.key)),
    ...games.filter((game) => hasArt(game) && !isSoftware(game)),
  ];
  const urls = onePerTitle(inOrder.filter((item) => item.cover_path !== null))
    .map((item) => fileUrl(item.cover_path))
    .filter((url) => url !== null);
  return [...new Set(urls)].slice(0, FINALE_COVERS);
}

/** Entrance and leave delays in milliseconds, read by taste.css. */
function revealDelays(enterMs: number, leaveMs: number): CSSProperties {
  return { "--taste-delay": enterMs, "--taste-leave-delay": leaveMs } as CSSProperties;
}
