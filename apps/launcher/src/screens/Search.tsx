import type { GameSummary } from "@patina/bindings/GameSummary";
import type { StoreList } from "@patina/bindings/StoreList";
import { cx, EmptyState } from "@patina/ui";
import { CloudOff, Library as LibraryIcon, Search as SearchIcon } from "lucide-react";
import { useMemo, useRef } from "react";
import { Link } from "react-router";
import { PlatformIcon } from "../components/BrandIcon";
import { Cover } from "../components/Cover";
import { describeError } from "../components/ErrorMessage";
import { browseHref, listHref } from "../components/store/categories";
import { StoreView } from "../components/store/StoreView";
import { useBrowseMenu } from "../components/store/useBrowseMenu";
import { usePageId, useStoreFilters } from "../components/store/useStoreFilters";
import { useI18n } from "../i18n/I18nProvider";
import { formatPlaytime } from "../lib/format";
import { platformLabel } from "../lib/labels";
import { useGames, usePrefetchGame, useSearch } from "../lib/queries";
import { EMPTY_STORE_QUERY, storeQueryParams } from "../lib/storeQuery";
import { useLandingFocus } from "../lib/useLandingFocus";

/** Library matches shown above the store's; the rest are one press away. */
const MAX_LIBRARY_MATCHES = 8;
const START_LISTS: StoreList[] = ["top_sellers", "deals", "popular_new", "top_rated", "free"];

const LINK_CLASSES =
  "rounded-md outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus";

function LibraryMatch({ game }: { game: GameSummary }) {
  const { locale, t } = useI18n();
  const prefetch = usePrefetchGame();
  const read = () => prefetch(game);
  const state = !game.is_installed
    ? t("game-not-installed")
    : game.playtime_minutes > 0
      ? formatPlaytime(locale, game.playtime_minutes)
      : t("game-installed");
  return (
    <Link
      to={`/game/${game.id}`}
      onPointerEnter={read}
      onFocus={read}
      className={cx(LINK_CLASSES, "flex items-center gap-3 p-2")}
    >
      <Cover game={game} isThumbnail isEager className="w-10 shrink-0 rounded-sm" />
      <span className="min-w-0 flex-1">
        <span className="block truncate text-fg">{game.title}</span>
        <span className="mt-1 flex items-center gap-2 text-fg-subtle text-xs">
          <PlatformIcon platform={game.platform} size={12} />
          <span className="truncate">{platformLabel(t, game.platform)}</span>
          <span className="shrink-0 tabular-nums">{state}</span>
        </span>
      </span>
    </Link>
  );
}

/** With store filters on, the library's games do not pass them: one line leads there. */
function LibraryLine({ count, text }: { count: number; text: string }) {
  const { t } = useI18n();
  return (
    <p className="mb-6">
      <Link
        to={`/library?q=${encodeURIComponent(text)}`}
        className="inline-flex items-center gap-2 rounded-sm text-fg-muted hover:text-fg focus-visible:outline-2 focus-visible:outline-focus"
      >
        <LibraryIcon aria-hidden size="1rem" className="shrink-0" />
        {t("search-library-count", { count })}
      </Link>
    </p>
  );
}

function LibraryMatches({ matches, text }: { matches: GameSummary[]; text: string }) {
  const { t } = useI18n();
  return (
    <section aria-label={t("search-in-library")} className="mb-8">
      <div className="mb-3 flex items-baseline justify-between gap-4">
        <h2 className="font-semibold text-fg text-lg">{t("search-in-library")}</h2>
        {matches.length > MAX_LIBRARY_MATCHES && (
          <Link
            to={`/library?q=${encodeURIComponent(text)}`}
            className="rounded-sm text-fg-muted text-sm hover:text-fg focus-visible:outline-2 focus-visible:outline-focus"
          >
            {t("search-library-all", { count: matches.length })}
          </Link>
        )}
      </div>
      <ul className="grid grid-cols-[repeat(auto-fill,minmax(15rem,1fr))] gap-2">
        {matches.slice(0, MAX_LIBRARY_MATCHES).map((game) => (
          <li key={game.id}>
            <LibraryMatch game={game} />
          </li>
        ))}
      </ul>
    </section>
  );
}

/** Before anything is searched: what the search finds, and ways into the store. */
function SearchStart() {
  const { t } = useI18n();
  const menu = useBrowseMenu();
  const ref = useRef<HTMLDivElement>(null);
  useLandingFocus(ref, "search-start");
  const links = [
    ...START_LISTS.map((list) => ({ to: listHref(list), label: t(`browse-list-${list}`) })),
    ...(menu.data?.genres ?? []).map((tag) => ({
      to: browseHref({ tags: [tag.id] }),
      label: tag.name,
    })),
  ];
  return (
    <div ref={ref} className="mx-auto flex max-w-3xl flex-col items-center gap-2 p-8">
      <EmptyState
        icon={SearchIcon}
        title={t("search-start-title")}
        description={t("search-start-help")}
      />
      <h2 className="font-semibold text-fg">{t("search-start-browse")}</h2>
      <ul className="mt-2 flex flex-wrap justify-center gap-2">
        {links.map(({ to, label }) => (
          <li key={to}>
            <Link
              to={to}
              className={cx(
                LINK_CLASSES,
                "flex h-10 items-center border border-border bg-surface-raised px-4 text-fg",
              )}
            >
              {label}
            </Link>
          </li>
        ))}
      </ul>
    </div>
  );
}

/** Steam's search page: the library's matches first, then the whole store, without an end. */
export function Search() {
  const { t } = useI18n();
  const pageId = usePageId();
  // Games already owned stay in the results, marked as such.
  const { query, change } = useStoreFilters("all");
  const { text } = query;
  const games = useGames();
  const search = useSearch(text);
  const matches = useMemo(() => {
    const byId = new Map((games.data ?? []).map((game) => [game.id, game]));
    return (search.data ?? []).flatMap((id) => byId.get(id) ?? []);
  }, [games.data, search.data]);
  const matchIds = useMemo(() => new Set(matches.map((game) => game.id)), [matches]);
  const base = useMemo(() => ({ ...EMPTY_STORE_QUERY, ownership: "all" as const, text }), [text]);

  const hidesOwned = query.ownership === "not_owned";
  const isFiltered =
    storeQueryParams({ ...query, text: "", sort: "relevance" }, "all").toString() !== "";
  const showsMatches = matches.length > 0 && !isFiltered;

  if (text === "") return <SearchStart />;
  return (
    <div className="flex h-full flex-col">
      <StoreView
        key={pageId}
        name="search"
        title={t("search-title", { query: text })}
        query={query}
        base={base}
        change={change}
        emptyTitle={t("search-store-none", { query: text })}
        excluded={showsMatches ? matchIds : undefined}
        header={
          <>
            {search.isError ? (
              <p role="alert" className="mb-6 flex items-center gap-2 text-fg-muted">
                <CloudOff aria-hidden size="1rem" className="shrink-0 text-warning" />
                {t("search-library-failed")} {describeError(t, search.error)}
              </p>
            ) : showsMatches ? (
              <LibraryMatches matches={matches} text={text} />
            ) : (
              matches.length > 0 &&
              !hidesOwned && <LibraryLine count={matches.length} text={text} />
            )}
            <h2 className="mb-3 font-semibold text-fg text-lg">{t("search-in-store")}</h2>
          </>
        }
      />
    </div>
  );
}
