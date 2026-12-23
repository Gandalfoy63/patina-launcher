import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import type { StorePage } from "@patina/bindings/StorePage";
import { Button, cx, EmptyState } from "@patina/ui";
import { useVirtualizer } from "@tanstack/react-virtual";
import { FilterX, RotateCw, Search } from "lucide-react";
import {
  type ReactNode,
  type RefObject,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useNavigationType } from "react-router";
import { useI18n } from "../../i18n/I18nProvider";
import { useKeptFocus } from "../../lib/keptFocus";
import type { useStorePages } from "../../lib/queries";
import { useKeptScroll } from "../../lib/scrollMemory";
import { describeError, QueryError } from "../ErrorMessage";
import { StoreCard, StoreCardSkeleton, type StoreLook, StoreRow } from "./StoreCard";

/** Sizes in rem: Big Picture sets a larger one, and the grid follows. */
const CARD_MIN_WIDTH: Record<StoreLook, number> = {
  comfortable: 8.25,
  dense: 6.5,
  list: Number.POSITIVE_INFINITY,
};
const COLUMN_GAP = 1;
/** Title, price and reviews under a cover, as StoreCard sets them, then the gap to the next row. */
const CAPTION_HEIGHT = { comfortable: 4, dense: 2.75 } as const;
const GRID_ROW_GAP = 1.25;
const LIST_ROW_HEIGHT = 5.5;
/** The next page is asked for this many screens before the end of what is there. */
const SCREENS_AHEAD = 2;
/** Rows of placeholders after the last game, while there are more to come. */
const SKELETON_ROWS = 2;
/**
 * Pages in a row in which everything is owned or hidden. Past this the reader
 * is asked, instead of reading the whole store for a few games.
 */
const EMPTY_PAGES_LIMIT = 8;

/** Every game once, in the order of the pages, and how many pages at the end added none. */
function collect(pages: StorePage[] | undefined, excluded: ReadonlySet<string> | undefined) {
  const seen = new Set<string>();
  const items: DiscoverItem[] = [];
  let emptyPages = 0;
  for (const page of pages ?? []) {
    const before = items.length;
    for (const item of page.items) {
      if (seen.has(item.key) || (item.game_id !== null && excluded?.has(item.game_id))) continue;
      seen.add(item.key);
      items.push(item);
    }
    emptyPages = items.length === before ? emptyPages + 1 : 0;
  }
  return { items, emptyPages };
}

/** The width of the grid, the size of a rem, and how far down the region the grid begins. */
function useGridFrame(
  listRef: RefObject<HTMLElement | null>,
  headerRef: RefObject<HTMLElement | null>,
) {
  const [frame, setFrame] = useState({ width: 0, rem: 16, top: 0 });
  useLayoutEffect(() => {
    const list = listRef.current;
    const header = headerRef.current;
    if (!list || !header) return;
    const measure = () => {
      const width = list.getBoundingClientRect().width;
      // Zero means hidden: keep the last layout for when it shows again.
      if (width === 0) return;
      const rem = Number.parseFloat(getComputedStyle(document.documentElement).fontSize);
      const top = list.offsetTop;
      setFrame((last) =>
        last.width === width && last.rem === rem && last.top === top ? last : { width, rem, top },
      );
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(list);
    observer.observe(header);
    return () => observer.disconnect();
  }, [listRef, headerRef]);
  return frame;
}

const isFocusNowhere = () => !document.activeElement || document.activeElement === document.body;

/**
 * Where focus goes when a button under the list has done its work and is gone:
 * to the last game above it, else to the filters. `state` names what is under
 * the list. Returns what to call as such a button is pressed.
 */
function useFooterFocus(regionRef: RefObject<HTMLElement | null>, state: string | null) {
  const pressed = useRef<{ state: string | null; lastGame: HTMLElement | undefined } | null>(null);
  useLayoutEffect(() => {
    const press = pressed.current;
    if (!press || press.state === state) return;
    pressed.current = null;
    if (!isFocusNowhere()) return;
    const target = press.lastGame?.isConnected ? press.lastGame : filtersControl(regionRef.current);
    target?.focus({ preventScroll: true });
  }, [regionRef, state]);
  return () => {
    const games = regionRef.current?.querySelectorAll<HTMLElement>("ul a[href]");
    pressed.current = { state, lastGame: games?.[games.length - 1] };
  };
}

/** The control that stays when the filters change, else the first of the page. */
function filtersControl(region: HTMLElement | null): HTMLElement | null | undefined {
  return (
    region?.parentElement?.querySelector<HTMLElement>("[data-filters-fallback]") ??
    region?.querySelector<HTMLElement>("a[href], button")
  );
}

type StoreResultsProps = {
  /** Names the scroll position, one per page that shows results. */
  name: string;
  regionRef: RefObject<HTMLDivElement | null>;
  pages: ReturnType<typeof useStorePages>["pages"];
  look: StoreLook;
  /** What comes before the games and scrolls away with them. */
  header?: ReactNode;
  /** Library games shown in the header already. */
  excluded?: ReadonlySet<string>;
  emptyTitle: string;
  /** Takes the filters off again; undefined when there are none. */
  onClear?: () => void;
};

/**
 * Store games without an end: only the rows near the view exist, the next page
 * is there before the last one is reached, and placeholders hold its place.
 */
export function StoreResults({
  name,
  regionRef,
  pages,
  look,
  header,
  excluded,
  emptyTitle,
  onClear,
}: StoreResultsProps) {
  const { t } = useI18n();
  const headerRef = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const isReturn = useNavigationType() === "POP";
  const { width, rem, top } = useGridFrame(listRef, headerRef);
  /** How many times the reader asked to look on. */
  const [patience, setPatience] = useState(1);

  const read = pages.data?.pages;
  const { items, emptyPages } = useMemo(() => collect(read, excluded), [read, excluded]);
  const isSparse = read?.at(-1)?.is_sparse ?? false;
  const isPaused = pages.hasNextPage && (isSparse || emptyPages >= EMPTY_PAGES_LIMIT * patience);
  const hasFailed = pages.isFetchNextPageError;
  // An empty list is no stand-in for the next one: it would say that nothing matches.
  const isLoading = pages.isPending || (pages.isPlaceholderData && items.length === 0);
  const isWaiting =
    isLoading || (pages.hasNextPage && !isPaused && !hasFailed && !pages.isPlaceholderData);

  const gap = COLUMN_GAP * rem;
  const columns = Math.max(1, Math.floor((width + gap) / (CARD_MIN_WIDTH[look] * rem + gap)));
  const cardWidth = (width - gap * (columns - 1)) / columns;
  const rowHeight =
    look === "list"
      ? LIST_ROW_HEIGHT * rem
      : (cardWidth * 3) / 2 + (CAPTION_HEIGHT[look] + GRID_ROW_GAP) * rem;
  const itemRows = Math.ceil(items.length / columns);
  const screenRows = width > 0 ? Math.ceil(window.innerHeight / rowHeight) : 0;
  const rowCount =
    width === 0
      ? 0
      : isLoading
        ? screenRows
        : itemRows + (isWaiting ? Math.max(SKELETON_ROWS, screenRows - itemRows) : 0);

  const startOffset = useKeptScroll(regionRef, name, rowCount > 0);
  useKeptFocus(regionRef, name);
  const virtualizer = useVirtualizer({
    count: rowCount,
    getScrollElement: () => regionRef.current,
    estimateSize: () => rowHeight,
    overscan: 3,
    initialOffset: startOffset,
    scrollMargin: top,
    // Rows may follow the scroll by a frame; the overscan covers it.
    useFlushSync: false,
  });

  // Another width or look keeps the game at the top of the view where it is.
  const layout = useRef<{ columns: number; rowHeight: number; top: number } | null>(null);
  useLayoutEffect(() => {
    const last = layout.current;
    layout.current = width > 0 ? { columns, rowHeight, top } : last;
    virtualizer.measure();
    if (!last || width === 0) return;
    if (last.columns === columns && last.rowHeight === rowHeight) return;
    const row = Math.floor(((virtualizer.scrollOffset ?? 0) - last.top) / last.rowHeight);
    if (row <= 0) return;
    const nextRow = Math.floor((row * last.columns) / columns);
    regionRef.current?.scrollTo({ top: top + nextRow * rowHeight, behavior: "instant" });
  }, [virtualizer, regionRef, width, columns, rowHeight, top]);

  const rows = virtualizer.getVirtualItems();
  const lastRow = rows.at(-1)?.index ?? 0;
  const { fetchNextPage } = pages;
  const isNextDue =
    isWaiting &&
    !pages.isFetching &&
    rowCount > 0 &&
    lastRow >= itemRows - screenRows * SCREENS_AHEAD;
  useEffect(() => {
    if (isNextDue) void fetchNextPage();
  }, [isNextDue, fetchNextPage]);

  // A page opened from the search field or a link that is gone leaves focus
  // nowhere: it goes to the first game, so arrows and a controller start there.
  const hasLanded = useRef(isReturn);
  const hasLinks = !isLoading && rowCount > 0;
  useEffect(() => {
    if (hasLanded.current || !hasLinks) return;
    hasLanded.current = true;
    if (!isFocusNowhere()) return;
    regionRef.current
      ?.querySelector<HTMLAnchorElement>("ul a[href]")
      ?.focus({ preventScroll: true });
  }, [regionRef, hasLinks]);

  const footerState = pages.isLoadingError
    ? "unread"
    : hasFailed
      ? "failed"
      : isPaused
        ? "paused"
        : items.length === 0 && !isWaiting
          ? "empty"
          : null;
  const notePress = useFooterFocus(regionRef, footerState);
  const goOn = () => {
    notePress();
    void fetchNextPage();
  };
  const footer = pages.isLoadingError ? (
    <QueryError
      error={pages.error}
      onRetry={() => {
        notePress();
        void pages.refetch();
      }}
    />
  ) : hasFailed ? (
    <div role="alert" className="flex flex-wrap items-center justify-center gap-4 py-8">
      <p className="text-fg-muted">{describeError(t, pages.error)}</p>
      <Button icon={RotateCw} isLoading={pages.isFetchingNextPage} onClick={goOn}>
        {t("action-retry")}
      </Button>
    </div>
  ) : isPaused ? (
    <div className="flex flex-wrap items-center justify-center gap-4 py-8">
      <p className="text-fg-muted">{t("browse-few-left")}</p>
      <Button
        icon={Search}
        isLoading={pages.isFetchingNextPage}
        onClick={() => {
          if (!isSparse) setPatience(patience + 1);
          goOn();
        }}
      >
        {t("browse-look-on")}
      </Button>
    </div>
  ) : footerState === "empty" ? (
    <EmptyState
      icon={FilterX}
      title={emptyTitle}
      description={onClear && t("browse-empty-help")}
      action={
        onClear && (
          <Button
            icon={FilterX}
            onClick={() => {
              notePress();
              onClear();
            }}
          >
            {t("action-clear-filters")}
          </Button>
        )
      }
    />
  ) : !isWaiting && !pages.isPlaceholderData ? (
    <p className="py-8 text-center text-fg-subtle">{t("browse-end")}</p>
  ) : null;

  return (
    // The scrollbar keeps its place, so short and long results share the same columns.
    <div
      ref={regionRef}
      data-still-images
      aria-busy={isLoading || pages.isPlaceholderData}
      className="relative min-h-0 flex-1 overflow-y-auto px-8 py-6 [scrollbar-gutter:stable]"
    >
      <div ref={headerRef} className="flow-root">
        {header}
      </div>
      <ul
        ref={listRef}
        className={cx(
          "relative w-full transition-opacity duration-(--duration-base) ease-standard",
          pages.isPlaceholderData && !isLoading && "opacity-60 delay-150",
        )}
        style={{ height: virtualizer.getTotalSize() }}
      >
        {rows.map((row) => (
          <li
            key={row.key}
            className="absolute right-0 left-0 grid"
            style={{
              top: row.start - top,
              height: look === "list" ? rowHeight : undefined,
              gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`,
              columnGap: gap,
            }}
          >
            {Array.from({ length: columns }, (_, column) => {
              const item = items[row.index * columns + column];
              if (item) {
                return look === "list" ? (
                  <StoreRow key={item.key} item={item} />
                ) : (
                  <StoreCard key={item.key} item={item} isDense={look === "dense"} />
                );
              }
              return isWaiting ? (
                // biome-ignore lint/suspicious/noArrayIndexKey: a placeholder is its place
                <StoreCardSkeleton key={column} look={look} />
              ) : null;
            })}
          </li>
        ))}
      </ul>
      {footer}
    </div>
  );
}
