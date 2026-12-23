import type { BrowseMenu } from "@patina/bindings/BrowseMenu";
import type { DiscoverRow } from "@patina/bindings/DiscoverRow";
import type { RowKind } from "@patina/bindings/RowKind";
import type { StoreList } from "@patina/bindings/StoreList";
import { Button, buttonClasses, EmptyState, Skeleton } from "@patina/ui";
import {
  ChevronDown,
  ChevronUp,
  Compass,
  Fingerprint,
  RefreshCw,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
} from "lucide-react";
import {
  Fragment,
  type ReactNode,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { Link, useNavigationType } from "react-router";
import { CardRow, CardRowSkeleton } from "../../components/CardRow";
import { DiscoverCard } from "../../components/DiscoverCard";
import { SPOTLIGHT_SIZE, Spotlight, SpotlightSkeleton } from "../../components/DiscoverSpotlight";
import { QueryError } from "../../components/ErrorMessage";
import { browseHref, tabHref, tagNamed } from "../../components/store/categories";
import { StoreResults } from "../../components/store/StoreResults";
import { useBrowseMenu } from "../../components/store/useBrowseMenu";
import { WideCard } from "../../components/store/WideCard";
import { type Translate, useI18n, useT } from "../../i18n/I18nProvider";
import { useBigPicture } from "../../lib/bigPicture";
import { formatRelativeTime, formatWholePrice } from "../../lib/format";
import { useGamepadAction } from "../../lib/gamepadActions";
import { inputMode } from "../../lib/inputMode";
import { useStorePages } from "../../lib/queries";
import { CATALOG_CURRENCY, EMPTY_STORE_QUERY } from "../../lib/storeQuery";
import { Deals } from "./Deals";
import { FeaturedRow } from "./FeaturedRow";
import { FreeGames } from "./FreeGames";
import { GenreTiles } from "./GenreTiles";
import { COLUMN_SIZE, RankedColumns } from "./RankedColumns";
import { LOW_PRICE_CENTS, ROW_LOOKS, rowHref, storeRows } from "./rows";
import { SectionHeader } from "./SectionHeader";
import { EventsSection } from "./StoreEvents";
import { useFreshFeed } from "./useFreshFeed";

const SCROLL_NAME = "discover";
const SKELETON_ROWS = 2;
/** Rows between two blocks of another kind, so neither fills the page. */
const ROWS_BETWEEN = 2;
/** The endless list is read again on a visit this long after the last. */
const MORE_FRESH_MS = 10 * 60_000;
/** Fewer cards than this leave a hole at the end of the row. */
const SHORT_ROW = 12;
const CLOCK_TICK_MS = 30_000;

/** The lists shown side by side as charts, which take the place of the rows of the same kind. */
const COLUMNS: { kind: RowKind; list: StoreList }[] = [
  { kind: "top_sellers", list: "top_sellers" },
  { kind: "most_played", list: "most_played" },
  { kind: "popular_new", list: "popular_new" },
];
const DEALS_KIND: RowKind = "on_sale";

const rowKey = (row: DiscoverRow) => `${row.kind}-${row.subject ?? ""}`;

function rowTitle(
  t: Translate,
  locale: string,
  row: DiscoverRow,
  menu: BrowseMenu | undefined,
): string {
  if (row.kind === "under_price") {
    const subject = formatWholePrice(locale, LOW_PRICE_CENTS, CATALOG_CURRENCY);
    return t("discover-row-under_price", { subject });
  }
  // Rows name a genre in English; the menu has it in the language of the interface.
  const tag = row.kind === "top_in_genre" ? tagNamed(menu, row.subject ?? "") : undefined;
  return t(`discover-row-${row.kind}`, { subject: tag?.name ?? row.subject ?? "" });
}

/**
 * A Discover row. Poorly reviewed games and those with too few points
 * wait behind More, which adds them at the end of the row.
 */
function HubRow({ row: read, menu }: { row: DiscoverRow; menu: BrowseMenu | undefined }) {
  const { locale, t } = useI18n();
  // A row that would not fill the window has nothing to hold back.
  const row =
    read.items.length < SHORT_ROW
      ? { ...read, items: [...read.items, ...read.more], more: [] }
      : read;
  const [isShowingMore, setShowingMore] = useState(false);
  const { shape } = ROW_LOOKS[row.kind];
  return (
    <CardRow
      title={rowTitle(t, locale, row, menu)}
      shape={shape}
      items={isShowingMore ? [...row.items, ...row.more] : row.items}
      getKey={(item) => item.key}
      renderItem={(item) =>
        shape === "wide" ? <WideCard item={item} /> : <DiscoverCard item={item} />
      }
      seeAllHref={rowHref(row, menu)}
      action={
        row.more.length > 0 ? (
          <Button
            variant="ghost"
            size="sm"
            icon={isShowingMore ? ChevronUp : ChevronDown}
            aria-expanded={isShowingMore}
            onClick={() => setShowingMore(!isShowingMore)}
          >
            {isShowingMore
              ? t("discover-show-less")
              : t("discover-show-more", { count: row.more.length })}
          </Button>
        ) : undefined
      }
    />
  );
}

/** Puts rows between the blocks, two at a time, and the rest after the last block. */
function weave(blocks: { id: string; content: ReactNode }[], rows: ReactNode[]): ReactNode {
  const after = blocks.length * ROWS_BETWEEN;
  return (
    <>
      {blocks.map(({ id, content }, index) => (
        <Fragment key={id}>
          {content}
          {rows.slice(index * ROWS_BETWEEN, (index + 1) * ROWS_BETWEEN)}
        </Fragment>
      ))}
      {rows.slice(after)}
    </>
  );
}

function TastePrompt() {
  const t = useT();
  return (
    <div className="flex flex-wrap items-center gap-4 rounded-lg border border-border bg-surface/85 p-4">
      <Fingerprint aria-hidden size="1.25rem" className="text-accent" />
      <div className="min-w-0 flex-1">
        <p className="font-semibold text-fg">{t("discover-taste-prompt-title")}</p>
        <p className="text-fg-muted">{t("discover-taste-prompt-body")}</p>
      </div>
      <Link to={tabHref("taste")} className={buttonClasses("secondary", "md")}>
        {t("action-pick-favourites")}
      </Link>
    </div>
  );
}

/**
 * The shop window. On the desktop: a spotlight, what is on now, charts, large
 * deals and genres, with rows between them. In Big Picture everything is a
 * line of large cards, one step of the stick apart, led by the picks.
 */
function ShopWindow({ rows, hasTaste }: { rows: DiscoverRow[]; hasTaste: boolean }) {
  const isBigPicture = useBigPicture().data?.is_on ?? false;
  const menu = useBrowseMenu().data;
  const find = (kind: RowKind) => rows.find((row) => row.kind === kind);

  // Before there is a taste, what sells leads.
  const lead = find("recommended") ?? find("top_sellers") ?? rows[0];
  const picks = lead?.items.slice(0, SPOTLIGHT_SIZE) ?? [];
  const charts = isBigPicture ? [] : COLUMNS.map(({ list }) => list);
  const free = find("free_now")?.items ?? [];
  const deals = isBigPicture ? [] : (find(DEALS_KIND)?.items ?? []);

  const shownApart = new Set<RowKind>(["free_now"]);
  if (!isBigPicture) for (const { kind } of COLUMNS) shownApart.add(kind);
  if (deals.length > 0) shownApart.add(DEALS_KIND);
  const others = rows.flatMap((row) => {
    if (shownApart.has(row.kind)) return [];
    if (row !== lead) return [row];
    const items = row.items.slice(SPOTLIGHT_SIZE);
    return items.length > 0 ? [{ ...row, items }] : [];
  });
  const everyItem = useMemo(() => rows.flatMap((row) => row.items), [rows]);

  return (
    <>
      {isBigPicture ? <FeaturedRow items={picks} /> : <Spotlight items={picks} />}
      {!hasTaste && <TastePrompt />}
      {weave(
        [
          { id: "events", content: <EventsSection events={menu?.events ?? []} /> },
          { id: "charts", content: <RankedColumns lists={charts} /> },
          { id: "deals", content: <Deals items={deals} /> },
          {
            id: "genres",
            content: <GenreTiles menu={menu} items={everyItem} isBigPicture={isBigPicture} />,
          },
          { id: "free", content: <FreeGames items={free} /> },
        ],
        others.map((row) => <HubRow key={rowKey(row)} row={row} menu={menu} />),
      )}
    </>
  );
}

function HubSkeleton() {
  const isBigPicture = useBigPicture().data?.is_on ?? false;
  return (
    <div className="flex flex-col gap-10" aria-busy="true">
      <Skeleton className="h-10 w-48" />
      {!isBigPicture && <SpotlightSkeleton />}
      {Array.from({ length: SKELETON_ROWS }, (_, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
        <CardRowSkeleton key={index} shape={index % 2 === 0 ? "cover" : "wide"} />
      ))}
      {!isBigPicture && (
        <div className="grid gap-4 xl:grid-cols-3">
          {COLUMNS.map(({ kind }) => (
            <Skeleton key={kind} style={{ height: `${COLUMN_SIZE * 5}rem` }} />
          ))}
        </div>
      )}
    </div>
  );
}

/** "5 minutes ago" stays true while the page is open. */
function useClock() {
  const [, tick] = useState(0);
  useEffect(() => {
    const timer = window.setInterval(() => tick((count) => count + 1), CLOCK_TICK_MS);
    return () => window.clearInterval(timer);
  }, []);
}

type Fresh = ReturnType<typeof useFreshFeed>;

/** When the store was last read, and the button that reads it now. */
function FreshStatus({
  updatedAt,
  isRefreshing,
  hasFailed,
  onRefresh,
}: {
  updatedAt: number | null;
  isRefreshing: boolean;
  hasFailed: boolean;
  onRefresh: () => void;
}) {
  const { locale, t } = useI18n();
  useClock();
  return (
    <div className="flex items-center gap-3">
      <p role="status" className="text-fg-subtle tabular-nums">
        {hasFailed
          ? t("discover-refresh-failed")
          : updatedAt !== null &&
            t("discover-updated", { when: formatRelativeTime(locale, updatedAt) })}
      </p>
      <Button data-discover-refresh icon={RefreshCw} isLoading={isRefreshing} onClick={onRefresh}>
        {t("action-refresh")}
      </Button>
    </div>
  );
}

function HubHeader({ children }: { children?: ReactNode }) {
  const t = useT();
  return (
    <div className="flex flex-wrap items-center gap-x-6 gap-y-3">
      <h1 className="mr-auto font-semibold text-2xl text-fg">{t("nav-discover")}</h1>
      {children}
    </div>
  );
}

/** The window with its content, going on into the whole store after the last row. */
function OpenHub({ fresh }: { fresh: Fresh }) {
  const t = useT();
  const { shown, hasNew } = fresh;
  const regionRef = useRef<HTMLDivElement>(null);
  const { pages, refresh: renewMore } = useStorePages(EMPTY_STORE_QUERY);
  const isReturn = useNavigationType() === "POP";
  const rows = useMemo(() => (shown ? storeRows(shown) : []), [shown]);

  // Back finds the endless list as it was left; another visit starts it over when it is old.
  const readAt = pages.dataUpdatedAt;
  const hasChecked = useRef(false);
  useEffect(() => {
    if (hasChecked.current) return;
    hasChecked.current = true;
    if (isReturn || readAt === 0 || Date.now() - readAt < MORE_FRESH_MS) return;
    renewMore.mutate({ wanted: EMPTY_STORE_QUERY, isForced: false });
  });

  // Opened with focus nowhere: a controller starts on the picks, a keyboard at the top.
  useLayoutEffect(() => {
    if (isReturn || (document.activeElement && document.activeElement !== document.body)) return;
    const first = inputMode() === undefined ? "a[href]" : "[data-card-list] a[href]";
    regionRef.current?.querySelector<HTMLElement>(first)?.focus({ preventScroll: true });
  }, [isReturn]);

  const toTop = () => {
    const region = regionRef.current;
    region?.scrollTo({ top: 0, behavior: "instant" });
    // The button pressed goes away: focus stays at the top of what it brought.
    region?.querySelector<HTMLElement>("[data-discover-refresh]")?.focus({ preventScroll: true });
  };
  const showNew = () => {
    fresh.showNew();
    toTop();
  };
  const refreshAll = () => {
    fresh.refresh();
    renewMore.mutate(
      { wanted: EMPTY_STORE_QUERY, isForced: true },
      {
        onSettled: (page, error) => {
          if (error || page?.is_stale) fresh.giveUp();
        },
      },
    );
  };
  useGamepadAction("x", t("discover-new-ready"), showNew, hasNew);

  return (
    <div data-nav-region className="relative flex min-h-0 flex-1 flex-col">
      {hasNew && (
        // Over the content and outside its flow: nothing moves when it comes.
        <div className="pointer-events-none absolute inset-x-0 top-3 z-20 flex justify-center">
          <Button
            variant="accent"
            icon={Sparkles}
            className="pop-in pointer-events-auto shadow-overlay"
            onClick={showNew}
          >
            {t("discover-new-ready")}
          </Button>
        </div>
      )}
      <StoreResults
        name={SCROLL_NAME}
        regionRef={regionRef}
        pages={pages}
        look="comfortable"
        emptyTitle={t("discover-filtered-empty")}
        header={
          <div className="flex flex-col gap-10 pb-3">
            {/* Nearer to the spotlight than sections are to each other. */}
            <div className="-mb-4">
              <HubHeader>
                <Link to={browseHref({})} className={buttonClasses("ghost", "md")}>
                  <SlidersHorizontal aria-hidden size="1rem" />
                  {t("discover-browse-all")}
                </Link>
                <FreshStatus
                  updatedAt={shown?.updated_at ?? null}
                  isRefreshing={fresh.isRefreshing || renewMore.isPending}
                  // The endless list is asked for directly, so it knows when the store is out of reach.
                  hasFailed={
                    fresh.hasRefreshFailed ||
                    renewMore.isError ||
                    (renewMore.data?.is_stale ?? false)
                  }
                  onRefresh={refreshAll}
                />
              </HubHeader>
            </div>
            <ShopWindow rows={rows} hasTaste={shown?.has_taste ?? true} />
            <SectionHeader
              id="more-heading"
              icon={Compass}
              title={t("discover-more-to-explore")}
              href={browseHref({})}
            />
          </div>
        }
      />
    </div>
  );
}

/** Discover's first page: the shop window over the whole store. */
export function Hub() {
  const t = useT();
  const fresh = useFreshFeed();
  const { feed, shown } = fresh;
  if (shown?.has_catalog && !shown.is_hidden_by_limits) return <OpenHub fresh={fresh} />;

  return (
    <div data-nav-region className="flex min-h-0 flex-1 flex-col gap-6 overflow-y-auto px-8 py-6">
      {feed.isLoadingError ? (
        <>
          <HubHeader />
          <QueryError error={feed.error} onRetry={() => void feed.refetch()} />
        </>
      ) : !shown ? (
        <HubSkeleton />
      ) : shown.is_hidden_by_limits ? (
        <>
          <HubHeader />
          <EmptyState
            className="mt-16"
            icon={ShieldCheck}
            title={t("discover-limited-title")}
            description={t("discover-limited-description")}
          />
        </>
      ) : (
        <>
          <HubHeader />
          <EmptyState
            className="mt-16"
            icon={Compass}
            title={t("discover-empty-title")}
            description={t("discover-empty-description")}
            action={
              <Button icon={RefreshCw} isLoading={fresh.isRefreshing} onClick={fresh.refresh}>
                {t("action-refresh")}
              </Button>
            }
          />
        </>
      )}
    </div>
  );
}
