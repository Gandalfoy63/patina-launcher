import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import type { GameSummary } from "@patina/bindings/GameSummary";
import { cx, Kbd, Skeleton } from "@patina/ui";
import { ArrowRight, Search } from "lucide-react";
import {
  type FocusEvent,
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
} from "react";
import { flushSync } from "react-dom";
import { useLocation, useNavigate, useSearchParams } from "react-router";
import { PlatformIcon, StoreIcon } from "../components/BrandIcon";
import { itemHref } from "../components/DiscoverCard";
import { describeError } from "../components/ErrorMessage";
import { PriceBlock } from "../components/store/parts";
import { WideArt } from "../components/store/StoreCard";
import { useI18n } from "../i18n/I18nProvider";
import { useBigPicture } from "../lib/bigPicture";
import { formatPlaytime } from "../lib/format";
import { TEXT_ENTRY_EVENT } from "../lib/gamepad";
import { fileUrl } from "../lib/ipc";
import { platformLabel } from "../lib/labels";
import { useGames, useSearch, useStoreSuggestions } from "../lib/queries";
import { EMPTY_STORE_QUERY, SEARCH_PATH, searchHref } from "../lib/storeQuery";
import { useSlidingItems } from "./motion";

const MAX_LIBRARY = 4;
const MAX_STORE = 4;
/** The store is asked once typing pauses this long, and not for a single letter. */
const STORE_PAUSE_MS = 250;
const STORE_MIN_LETTERS = 2;
const STORE_SKELETONS = 2;
const STORE_GENRES = 3;
const SEE_ALL = "see-all";
const NO_ITEMS: DiscoverItem[] = [];

/** `text` once it has stayed the same for a moment; at once when it is emptied. */
function usePausedText(text: string): string {
  const [paused, setPaused] = useState("");
  useEffect(() => {
    const timer = window.setTimeout(() => setPaused(text), text === "" ? 0 : STORE_PAUSE_MS);
    return () => window.clearTimeout(timer);
  }, [text]);
  return text === "" ? "" : paused;
}

/**
 * Search in the style of Steam's: the library's matches at once, then games of
 * the store that are not owned, and a last row for the search page. Enter
 * opens that page too, unless the arrow keys chose a row; a pointer resting on
 * a row chooses nothing. The store part comes when it can and never holds up
 * or moves the library's. On the search page the field shows what was searched.
 * Ctrl+K focuses it from anywhere.
 *
 * In Big Picture it is a button until it is pressed: moving along the top bar
 * passes over it. Pressing it opens the field with the on-screen keyboard, and
 * the results take focus one by one.
 */
export function SearchBox() {
  const isBigPicture = useBigPicture().data?.is_on ?? false;
  const { locale, t } = useI18n();
  const navigate = useNavigate();
  const listId = useId();
  const rootRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const [isEditing, setIsEditing] = useState(false);
  const isButton = isBigPicture && !isEditing;
  const { pathname } = useLocation();
  const [params] = useSearchParams();
  const searched = pathname === SEARCH_PATH ? (params.get("q")?.trim() ?? "") : "";
  const [query, setQuery] = useState(searched);
  const [isOpen, setIsOpen] = useState(false);
  /** The row the arrow keys or focus chose; null until then. By key: rows come and go above it. */
  const [activeKey, setActiveKey] = useState<string | null>(null);
  const games = useGames();
  const search = useSearch(query);
  const trimmed = query.trim();

  useEffect(() => {
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        if (buttonRef.current) {
          buttonRef.current.click();
          return;
        }
        inputRef.current?.focus();
        inputRef.current?.select();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const matches = useMemo<GameSummary[]>(() => {
    const byId = new Map((games.data ?? []).map((game) => [game.id, game]));
    return (search.data ?? []).flatMap((id) => byId.get(id) ?? []);
  }, [games.data, search.data]);
  const results = matches.slice(0, MAX_LIBRARY);

  const paused = usePausedText(isOpen && trimmed.length >= STORE_MIN_LETTERS ? trimmed : "");
  const store = useStoreSuggestions(
    useMemo(() => ({ ...EMPTY_STORE_QUERY, text: paused }), [paused]),
  );
  // Owned games are the part above, whatever the store's page still says.
  const storeItems =
    paused === ""
      ? NO_ITEMS
      : (store.data?.items ?? NO_ITEMS)
          .filter((item) => item.game_id === null && itemHref(item) !== null)
          .slice(0, MAX_STORE);
  const isStoreAwaited =
    trimmed.length >= STORE_MIN_LETTERS && (paused === "" || (store.isPending && !store.isError));
  const hasStorePart = storeItems.length > 0 || isStoreAwaited || (paused !== "" && store.isError);

  const options = [
    ...results.map((game) => ({ key: `library:${game.id}`, href: `/game/${game.id}` })),
    ...storeItems.flatMap((item) => {
      const href = itemHref(item);
      return href ? [{ key: `store:${item.key}`, href }] : [];
    }),
    { key: SEE_ALL, href: searchHref(trimmed) },
  ];
  const activeIndex = options.findIndex(({ key }) => key === activeKey);
  const wantsList = isOpen && trimmed.length > 0;
  // The list opens once, with its first answer in it: never empty, never with
  // the last search's games. After that it stays, and only its rows change.
  const [isListVisible, setIsListVisible] = useState(false);
  const hasAnswer = (search.data !== undefined && !search.isPlaceholderData) || search.isError;
  if (isListVisible !== wantsList && (!wantsList || hasAnswer)) setIsListVisible(wantsList);
  const listRef = useRef<HTMLDivElement>(null);
  useSlidingItems(
    listRef,
    isListVisible
      ? [options.map(({ key }) => key).join(" "), isStoreAwaited, hasStorePart].join(" ")
      : "",
  );

  // Another search page, by Back or a link, shows its own words; other pages leave the field empty.
  useEffect(() => {
    setQuery(searched);
  }, [searched]);

  // The list may be longer than the window: the chosen row stays in sight.
  useEffect(() => {
    if (activeKey === null || isBigPicture) return;
    listRef.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" });
  }, [activeKey, isBigPicture]);

  const close = () => {
    setIsOpen(false);
    setIsEditing(false);
    setActiveKey(null);
    setQuery(searched);
    inputRef.current?.blur();
  };
  const startEditing = () => {
    // The field takes focus only once it is no longer inert.
    flushSync(() => setIsEditing(true));
    const field = inputRef.current;
    if (!field) return;
    field.focus();
    window.dispatchEvent(new CustomEvent(TEXT_ENTRY_EVENT, { detail: field }));
  };
  /** Big Picture: Escape or B goes back to the button, where the cursor was. */
  const stopEditing = () => {
    flushSync(close);
    buttonRef.current?.focus();
  };
  const onBigPictureBlur = (event: FocusEvent) => {
    const next = event.relatedTarget;
    // The keyboard and the results belong to the search; another window does not end it.
    if (!document.hasFocus() || rootRef.current?.contains(next)) return;
    if (next?.closest("dialog")) return;
    close();
  };
  const onBigPictureKeyDown = (event: KeyboardEvent) => {
    if (event.key !== "Escape" || !isEditing) return;
    event.preventDefault();
    event.stopPropagation();
    stopEditing();
  };
  const go = (href: string) => {
    close();
    navigate(href);
  };
  const openSearchPage = () => {
    // Nothing to search: on the search page an emptied field leads to its start.
    if (trimmed === "" && pathname !== SEARCH_PATH) return;
    close();
    // The field keeps the words, also when they are the ones already searched.
    setQuery(trimmed);
    if (trimmed !== searched) navigate(searchHref(trimmed));
  };
  const activate = (option: { key: string; href: string }) => {
    if (option.key === SEE_ALL) openSearchPage();
    else go(option.href);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      // In Big Picture focus itself moves to the results.
      if (!isListVisible || isBigPicture) return;
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      const first = step > 0 ? 0 : options.length - 1;
      const next = activeIndex < 0 ? first : (activeIndex + step + options.length) % options.length;
      setActiveKey(options[next]?.key ?? null);
    } else if (event.key === "Enter") {
      // An input method's Enter ends a word, not the search.
      if (event.nativeEvent.isComposing) return;
      const chosen = isListVisible && !isBigPicture ? options[activeIndex] : undefined;
      if (chosen) activate(chosen);
      else openSearchPage();
    } else if (event.key === "Escape" && !isBigPicture) {
      if (wantsList) event.preventDefault();
      setIsOpen(false);
      inputRef.current?.blur();
    }
  };

  const optionId = (key: string) => `${listId}-${key}`;
  const optionProps = (key: string) => {
    const option = options.find((candidate) => candidate.key === key);
    const press = () => option && activate(option);
    return {
      id: optionId(key),
      role: "option",
      "aria-selected": key === activeKey,
      "data-slide": key,
      tabIndex: isBigPicture ? 0 : -1,
      ...(isBigPicture
        ? {
            onFocus: () => setActiveKey(key),
            onClick: press,
            onKeyDown: (event: KeyboardEvent) => {
              if (event.key === "Enter") press();
            },
          }
        : {
            onMouseDown: (event: MouseEvent) => {
              event.preventDefault();
              if (event.button === 0) press();
            },
          }),
    };
  };
  const optionClasses = (key: string) =>
    cx(
      "flex cursor-pointer items-center gap-3 px-2 py-2 hover:bg-surface-hover",
      key === activeKey && "bg-surface-hover",
    );

  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: it only follows focus and Escape inside it.
    <div
      ref={rootRef}
      data-focus-scope={isBigPicture && isListVisible ? "" : undefined}
      onBlur={isBigPicture ? onBigPictureBlur : undefined}
      onKeyDown={isBigPicture ? onBigPictureKeyDown : undefined}
      className={cx(
        "relative",
        isBigPicture ? "h-14 w-56 min-w-14 shrink-[99]" : "max-w-xl flex-1",
      )}
    >
      {isBigPicture && (
        <button
          ref={buttonRef}
          type="button"
          data-open-search
          aria-label={t("search-label")}
          onClick={startEditing}
          className={cx(
            "flex h-full w-full items-center gap-3 overflow-hidden rounded-md border border-border-strong bg-surface-raised px-4 text-fg-muted outline-none hover:bg-surface-hover hover:text-fg",
            isEditing && "hidden",
          )}
        >
          <Search aria-hidden size="1.5rem" className="shrink-0" />
          <span className="truncate">{searched || t("search-short")}</span>
        </button>
      )}
      {!isButton && (
        <Search
          aria-hidden
          size={isBigPicture ? "1.5rem" : 16}
          className={cx(
            "pointer-events-none absolute top-1/2 -translate-y-1/2 text-fg-subtle",
            isBigPicture ? "left-4" : "left-3",
          )}
        />
      )}
      <input
        inert={isButton}
        ref={inputRef}
        type="text"
        role="combobox"
        aria-expanded={isListVisible}
        aria-controls={listId}
        aria-autocomplete="list"
        aria-activedescendant={
          isListVisible && activeIndex >= 0 && activeKey !== null ? optionId(activeKey) : undefined
        }
        aria-label={t("search-label")}
        placeholder={isBigPicture ? t("search-short") : t("search-placeholder")}
        value={query}
        onChange={(event) => {
          setQuery(event.target.value);
          setActiveKey(null);
          setIsOpen(true);
        }}
        onFocus={() => {
          setActiveKey(null);
          setIsOpen(true);
        }}
        onBlur={() => {
          if (isBigPicture) return;
          setIsOpen(false);
        }}
        onKeyDown={onKeyDown}
        className={cx(
          "w-full border border-border bg-surface-raised text-fg placeholder:text-fg-subtle focus:border-focus focus:outline-none",
          isBigPicture ? "h-full rounded-md pr-4 pl-13" : "h-9 rounded-sm pr-16 pl-9",
          isButton && "hidden",
        )}
      />
      {/* Big Picture shows the controller's Y button in the hint bar instead. */}
      {!isBigPicture && (
        <span className="pointer-events-none absolute top-1/2 right-3 -translate-y-1/2">
          <Kbd>Ctrl K</Kbd>
        </span>
      )}
      {isListVisible && (
        <div
          ref={listRef}
          id={listId}
          role="listbox"
          aria-label={t("search-results")}
          // The headings and the scrollbar are part of the search: pressing them must not end it.
          onMouseDown={isBigPicture ? undefined : (event) => event.preventDefault()}
          className={cx(
            "pop-in absolute top-full right-0 z-30 mt-1 max-h-[calc(100vh-11rem)] origin-top overflow-y-auto rounded-sm border border-border bg-surface-raised shadow-overlay",
            isBigPicture ? "no-scrollbars w-[34rem]" : "left-0",
          )}
        >
          <SectionTitle id={`${listId}-library`}>{t("search-in-library")}</SectionTitle>
          {results.length === 0 && (
            <p className="px-3 pt-1 pb-3 text-fg-muted">
              {search.isError
                ? describeError(t, search.error)
                : t("search-library-none", { query: trimmed })}
            </p>
          )}
          {results.map((game) => (
            <div
              key={game.id}
              {...optionProps(`library:${game.id}`)}
              className={optionClasses(`library:${game.id}`)}
            >
              <Capsule game={game} />
              <div className="min-w-0 flex-1">
                <p className="truncate text-fg">
                  <Highlight text={game.title} query={trimmed} />
                </p>
                <p className="mt-1 flex items-center gap-2 text-fg-subtle text-xs">
                  <PlatformIcon platform={game.platform} size={12} />
                  <span>{platformLabel(t, game.platform)}</span>
                  {game.stores.map((store) => (
                    <StoreIcon key={store} store={store} size={12} />
                  ))}
                </p>
              </div>
              <span className="shrink-0 text-fg-subtle text-xs tabular-nums">
                {game.is_installed
                  ? game.playtime_minutes > 0
                    ? formatPlaytime(locale, game.playtime_minutes)
                    : t("game-installed")
                  : t("game-not-installed")}
              </span>
            </div>
          ))}
          {hasStorePart && (
            <SectionTitle id={`${listId}-store`}>{t("search-in-store")}</SectionTitle>
          )}
          {storeItems.map((item) => (
            <div
              key={item.key}
              {...optionProps(`store:${item.key}`)}
              className={optionClasses(`store:${item.key}`)}
            >
              <WideArt item={item} className="h-[2.8125rem] w-[7.5rem]" />
              <div className="min-w-0 flex-1">
                <p className="truncate text-fg">
                  <Highlight text={item.title} query={trimmed} />
                </p>
                <p className="mt-1 truncate text-fg-subtle text-xs">
                  {item.genres.slice(0, STORE_GENRES).join(", ")}
                </p>
              </div>
              <PriceBlock item={item} compact />
            </div>
          ))}
          {storeItems.length === 0 &&
            isStoreAwaited &&
            Array.from({ length: STORE_SKELETONS }, (_, index) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
              <div key={index} className="flex items-center gap-3 px-2 py-2">
                <Skeleton className="h-[2.8125rem] w-[7.5rem] rounded-sm" />
                <Skeleton className="h-4 w-1/3" />
              </div>
            ))}
          {storeItems.length === 0 && !isStoreAwaited && store.isError && (
            <p className="px-3 pt-1 pb-3 text-fg-muted">{describeError(t, store.error)}</p>
          )}
          <div
            {...optionProps(SEE_ALL)}
            className={cx(
              optionClasses(SEE_ALL),
              "justify-between border-border border-t px-3 hover:text-fg",
              activeKey === SEE_ALL ? "text-fg" : "text-fg-muted",
            )}
          >
            <span className="truncate">{t("search-see-all", { query: trimmed })}</span>
            <ArrowRight aria-hidden size={14} className="shrink-0" />
          </div>
        </div>
      )}
    </div>
  );
}

function SectionTitle({ id, children }: { id: string; children: ReactNode }) {
  return (
    <p
      id={id}
      role="presentation"
      data-slide={id}
      className="px-3 pt-3 pb-1 font-semibold text-fg-subtle text-xs"
    >
      {children}
    </p>
  );
}

/** The wide store capsule, like Steam's search, falling back to hero art, then the cover. */
function Capsule({ game }: { game: GameSummary }) {
  const wide = fileUrl(game.header_path ?? game.hero_path);
  const cover = fileUrl(game.cover_path);
  return (
    <div className="flex h-[2.8125rem] w-[7.5rem] shrink-0 items-center justify-center overflow-hidden rounded-sm bg-surface">
      {wide ? (
        <img
          src={wide}
          alt=""
          loading="lazy"
          className="h-full w-full object-cover"
          draggable={false}
        />
      ) : cover ? (
        <img
          src={cover}
          alt=""
          loading="lazy"
          className="h-full object-contain"
          draggable={false}
        />
      ) : (
        <PlatformIcon platform={game.platform} size={20} className="text-fg-subtle" />
      )}
    </div>
  );
}

/** Where `query` starts in `text`, preferring the start of a word, as search matches words. */
function matchStart(text: string, query: string): number {
  if (!query) return -1;
  const haystack = text.toLowerCase();
  const needle = query.toLowerCase();
  for (
    let index = haystack.indexOf(needle);
    index >= 0;
    index = haystack.indexOf(needle, index + 1)
  ) {
    const previous = haystack[index - 1];
    if (previous === undefined || !/[\p{L}\p{N}]/u.test(previous)) return index;
  }
  return haystack.indexOf(needle);
}

/** Marks the part of `text` that matches `query`, when it matches literally. */
function Highlight({ text, query }: { text: string; query: string }) {
  const start = matchStart(text, query);
  if (start < 0) return <>{text}</>;
  const end = start + query.length;
  return (
    <>
      {text.slice(0, start)}
      <mark className="bg-transparent font-semibold text-accent">{text.slice(start, end)}</mark>
      {text.slice(end)}
    </>
  );
}
