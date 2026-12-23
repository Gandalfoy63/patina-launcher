import type { StoreQuery } from "@patina/bindings/StoreQuery";
import type { StoreSort } from "@patina/bindings/StoreSort";
import { Button, Dialog, IconButton, Select, Skeleton } from "@patina/ui";
import {
  CloudOff,
  Grid3x3,
  LayoutGrid,
  List,
  type LucideIcon,
  RefreshCw,
  SlidersHorizontal,
  X,
} from "lucide-react";
import {
  type MouseEvent,
  type ReactNode,
  useEffect,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import { useNavigationType } from "react-router";
import { useI18n } from "../../i18n/I18nProvider";
import { useBigPicture } from "../../lib/bigPicture";
import { useStorePages } from "../../lib/queries";
import { CATALOG_CURRENCY, STORE_SORTS } from "../../lib/storeQuery";
import { describeError } from "../ErrorMessage";
import { type ActiveFilter, activeFilters } from "./filterLabels";
import type { StoreLook } from "./StoreCard";
import { StoreFilters } from "./StoreFilters";
import { StoreResults } from "./StoreResults";
import { useBrowseMenu } from "./useBrowseMenu";
import type { ChangeFilters } from "./useStoreFilters";

const LOOKS: { id: StoreLook; icon: LucideIcon }[] = [
  { id: "comfortable", icon: LayoutGrid },
  { id: "dense", icon: Grid3x3 },
  { id: "list", icon: List },
];
const LOOK_KEY = "patina.store.look";
/** Room for the filters beside at least three covers. */
const WIDE_WINDOW = "(min-width: 1200px)";
/** A list opened again after this long starts over: prices and ranks have moved. */
const FRESH_MS = 10 * 60_000;

function useIsWideWindow(): boolean {
  return useSyncExternalStore(
    (listener) => {
      const media = window.matchMedia(WIDE_WINDOW);
      media.addEventListener("change", listener);
      return () => media.removeEventListener("change", listener);
    },
    () => window.matchMedia(WIDE_WINDOW).matches,
  );
}

function useLook(): [StoreLook, (look: StoreLook) => void] {
  const [look, setLook] = useState<StoreLook>(
    () => LOOKS.find(({ id }) => id === localStorage.getItem(LOOK_KEY))?.id ?? "comfortable",
  );
  return [
    look,
    (next) => {
      localStorage.setItem(LOOK_KEY, next);
      setLook(next);
    },
  ];
}

/** Each filter in use, taken off by a press. Focus goes to its neighbour, never nowhere. */
function FilterChips({ filters, onClear }: { filters: ActiveFilter[]; onClear: () => void }) {
  const { t } = useI18n();
  const passFocusOn = (event: MouseEvent<HTMLButtonElement>) => {
    const chip = event.currentTarget;
    const isLast = chip.parentElement?.querySelectorAll("[data-chip]").length === 1;
    const neighbour = isLast ? null : (chip.nextElementSibling ?? chip.previousElementSibling);
    const target =
      neighbour ??
      chip.closest("[data-store-toolbar]")?.querySelector<HTMLElement>("[data-filters-fallback]");
    if (target instanceof HTMLElement) target.focus();
  };
  return (
    // biome-ignore lint/a11y/useSemanticElements: a list of toggles, not a form group
    <div role="group" aria-label={t("browse-active-filters")} className="flex flex-wrap gap-2">
      {filters.map(({ id, label, remove }) => (
        <Button
          key={id}
          data-chip
          size="sm"
          className="max-w-full"
          aria-label={t("browse-remove-filter", { filter: label })}
          onClick={(event) => {
            passFocusOn(event);
            remove();
          }}
        >
          <span className="truncate">{label}</span>
          <X aria-hidden size="0.875rem" className="shrink-0 text-fg-subtle" />
        </Button>
      ))}
      <Button
        size="sm"
        variant="ghost"
        onClick={(event) => {
          event.currentTarget
            .closest("[data-store-toolbar]")
            ?.querySelector<HTMLElement>("[data-filters-fallback]")
            ?.focus();
          onClear();
        }}
      >
        {t("browse-clear-all")}
      </Button>
    </div>
  );
}

type StoreViewProps = {
  /** Names the scroll position, one per page that shows results. */
  name: string;
  title: ReactNode;
  /** One line under the title. */
  description?: ReactNode;
  query: StoreQuery;
  /** What the page is about: its own part of the query is no filter, and stays on Clear all. */
  base: StoreQuery;
  change: ChangeFilters;
  emptyTitle: string;
  /** Before the games, scrolling with them. */
  header?: ReactNode;
  excluded?: ReadonlySet<string>;
};

/** Store games with everything around them: title, sort, looks, filters and refresh. */
export function StoreView({
  name,
  title,
  description,
  query,
  base,
  change,
  emptyTitle,
  header,
  excluded,
}: StoreViewProps) {
  const { locale, t } = useI18n();
  const isBigPicture = useBigPicture().data?.is_on ?? false;
  const isWide = useIsWideWindow();
  const hasPanel = isWide && !isBigPicture;
  const [look, setLook] = useLook();
  const [isDialogOpen, setIsDialogOpen] = useState(false);
  const regionRef = useRef<HTMLDivElement>(null);
  const menu = useBrowseMenu();
  const { pages, refresh } = useStorePages(query);
  const isReturn = useNavigationType() === "POP";

  // Back shows the list as it was left. Any other visit to an old one starts it over.
  const isOld = !isReturn && pages.data !== undefined && !pages.isPlaceholderData;
  const readAt = pages.dataUpdatedAt;
  const hasChecked = useRef(false);
  useEffect(() => {
    if (hasChecked.current) return;
    hasChecked.current = true;
    if (isOld && Date.now() - readAt > FRESH_MS) refresh.mutate({ wanted: query, isForced: false });
  });

  // Other filters are another list: it starts at its top.
  const shownQuery = useRef(query);
  useEffect(() => {
    if (pages.isPlaceholderData || shownQuery.current === query) return;
    shownQuery.current = query;
    regionRef.current?.scrollTo({ top: 0, behavior: "instant" });
  }, [pages.isPlaceholderData, query]);

  const read = pages.data?.pages;
  const first = pages.isPlaceholderData ? undefined : read?.[0];
  /** Undefined while it is read, null when the store did not count every filter. */
  const total = first && (first.is_total_rough ? null : first.total);
  // A refresh that failed says nothing about the list of other filters.
  const hasRefreshFailed = refresh.isError && refresh.variables?.wanted === query;
  const isStale = read?.some((page) => page.is_stale) ?? false;
  const currency =
    read?.flatMap((page) => page.items).find((item) => item.price)?.price?.currency ??
    CATALOG_CURRENCY;
  const tagName = (id: number) =>
    [...(menu.data?.genres ?? []), ...(menu.data?.tags ?? [])].find((tag) => tag.id === id)?.name ??
    t("browse-unknown-tag", { id: String(id) });
  const active = activeFilters({ query, base, change, tagName, currency, locale, t });
  const clear = () => change({ ...base, text: query.text, sort: query.sort });
  const renew = () =>
    refresh.mutate(
      { wanted: query, isForced: true },
      { onSuccess: () => regionRef.current?.scrollTo({ top: 0, behavior: "instant" }) },
    );

  const filters = (hasSort: boolean) => (
    <StoreFilters query={query} change={change} currency={currency} hasSort={hasSort} />
  );

  return (
    <div className="flex min-h-0 flex-1">
      {hasPanel && (
        <aside
          aria-label={t("browse-filters")}
          className="w-60 shrink-0 overflow-y-auto border-border border-r bg-surface/60 px-4 py-6"
        >
          {filters(false)}
        </aside>
      )}
      {/* One region for arrows and the controller: Down from the title leads to the games, not to the filters beside them. */}
      <div data-nav-region className="flex min-w-0 flex-1 flex-col">
        <div data-store-toolbar className="flex flex-col gap-3 border-border border-b px-8 py-4">
          <div className="flex flex-wrap items-center gap-x-6 gap-y-3">
            <div className="min-w-48 flex-1">
              <h1 className="flex flex-wrap items-baseline gap-x-3 font-semibold text-fg text-xl">
                {title}
                {total === undefined
                  ? !pages.isError && <Skeleton className="h-4 w-20 self-center" />
                  : total !== null && (
                      <span className="fade-in font-normal text-fg-subtle text-sm tabular-nums">
                        {t("browse-total", { count: total })}
                      </span>
                    )}
              </h1>
              {description && <div className="mt-1 text-fg-muted">{description}</div>}
            </div>
            <div className="flex items-center gap-3">
              {!isBigPicture && (
                <Select
                  aria-label={t("sort-label")}
                  value={query.sort}
                  onChange={(value) => change({ sort: value as StoreSort })}
                  options={STORE_SORTS.map((sort) => ({
                    value: sort,
                    label: t(`browse-sort-${sort}`),
                  }))}
                />
              )}
              <fieldset className="flex gap-1">
                <legend className="sr-only">{t("view-label")}</legend>
                {LOOKS.map(({ id, icon }) => (
                  <IconButton
                    key={id}
                    icon={icon}
                    label={t(`browse-look-${id}`)}
                    variant={look === id ? "secondary" : "ghost"}
                    aria-pressed={look === id}
                    onClick={() => setLook(id)}
                  />
                ))}
              </fieldset>
              <IconButton
                icon={RefreshCw}
                label={t("action-refresh")}
                data-filters-fallback={hasPanel ? "" : undefined}
                isLoading={refresh.isPending}
                onClick={renew}
              />
              {!hasPanel && (
                <Button
                  icon={SlidersHorizontal}
                  data-filters-fallback=""
                  aria-haspopup="dialog"
                  onClick={() => setIsDialogOpen(true)}
                >
                  {active.length > 0
                    ? t("browse-filters-active", { count: active.length })
                    : t("browse-filters")}
                </Button>
              )}
            </div>
          </div>
          {active.length > 0 && <FilterChips filters={active} onClear={clear} />}
          {hasRefreshFailed ? (
            <p role="alert" className="flex items-center gap-2 text-fg-muted">
              <CloudOff aria-hidden size="1rem" className="shrink-0 text-warning" />
              {describeError(t, refresh.error)}
            </p>
          ) : (
            isStale && (
              <p role="status" className="flex items-center gap-2 text-fg-muted">
                <CloudOff aria-hidden size="1rem" className="shrink-0 text-warning" />
                {t("browse-stale")}
              </p>
            )
          )}
        </div>
        <StoreResults
          name={name}
          regionRef={regionRef}
          pages={pages}
          look={look}
          header={header}
          excluded={excluded}
          emptyTitle={emptyTitle}
          onClear={active.length > 0 ? clear : undefined}
        />
      </div>
      {!hasPanel && (
        <Dialog
          isOpen={isDialogOpen}
          size="side"
          title={t("browse-filters")}
          closeLabel={t("action-close")}
          onClose={() => setIsDialogOpen(false)}
          footer={
            active.length > 0 && (
              <Button
                variant="ghost"
                onClick={(event) => {
                  // This button goes away with the filters: the first of them takes focus.
                  event.currentTarget
                    .closest("dialog")
                    ?.querySelector<HTMLElement>("button[aria-pressed]")
                    ?.focus();
                  clear();
                }}
              >
                {t("browse-clear-all")}
              </Button>
            )
          }
        >
          {filters(isBigPicture)}
        </Dialog>
      )}
    </div>
  );
}
