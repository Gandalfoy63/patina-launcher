import type { GameSummary } from "@patina/bindings/GameSummary";
import { cx, Kbd } from "@patina/ui";
import { ArrowRight, Search } from "lucide-react";
import { type KeyboardEvent, useEffect, useId, useMemo, useRef, useState } from "react";
import { useNavigate } from "react-router";
import { PlatformIcon, StoreIcon } from "../components/BrandIcon";
import { useI18n } from "../i18n/I18nProvider";
import { useBigPicture } from "../lib/bigPicture";
import { formatPlaytime } from "../lib/format";
import { fileUrl } from "../lib/ipc";
import { platformLabel } from "../lib/labels";
import { useGames, useSearch } from "../lib/queries";
import { useSlidingItems } from "./motion";

const MAX_SUGGESTIONS = 6;

/**
 * Instant library search in the style of Steam's: wide capsule art per result,
 * typo tolerant, and a last row that opens the Library filtered by the query.
 * Ctrl+K focuses it from anywhere.
 */
export function SearchBox() {
  const isBigPicture = useBigPicture().data?.is_on ?? false;
  const { locale, t } = useI18n();
  const navigate = useNavigate();
  const listId = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState("");
  const [isOpen, setIsOpen] = useState(false);
  const [activeIndex, setActiveIndex] = useState(0);
  /** Enter came before the first answer: it opens the result once there is one. */
  const isEnterWaiting = useRef(false);
  const games = useGames();
  const search = useSearch(query);
  const trimmed = query.trim();

  useEffect(() => {
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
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
  const results = matches.slice(0, MAX_SUGGESTIONS);
  // The last option is "see all results", present whenever there is a match.
  const optionCount = results.length > 0 ? results.length + 1 : 0;
  const wantsList = isOpen && trimmed.length > 0;
  // The list opens once, with its first answer in it: never empty, never with
  // the last search's games. After that it stays, and only its rows change.
  const [isListVisible, setIsListVisible] = useState(false);
  const hasAnswer = (search.data !== undefined && !search.isPlaceholderData) || search.isError;
  if (isListVisible !== wantsList && (!wantsList || hasAnswer)) setIsListVisible(wantsList);
  const listRef = useRef<HTMLDivElement>(null);
  useSlidingItems(listRef, isListVisible ? results.map((game) => game.id).join(" ") : "");

  const close = () => {
    setIsOpen(false);
    setQuery("");
    inputRef.current?.blur();
  };
  const openGame = (game: GameSummary) => {
    close();
    navigate(`/game/${game.id}`);
  };
  const openAll = () => {
    close();
    navigate(`/library?q=${encodeURIComponent(trimmed)}`);
  };
  const activate = (index: number) => {
    const game = results[index];
    if (game) openGame(game);
    else if (index === results.length && optionCount > 0) openAll();
  };

  useEffect(() => {
    if (!isEnterWaiting.current || !isListVisible || games.isPending) return;
    isEnterWaiting.current = false;
    activate(activeIndex);
  });

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      if (optionCount === 0) return;
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      setActiveIndex((index) => (index + step + optionCount) % optionCount);
    } else if (event.key === "Enter") {
      // Only what is on screen: before the first answer the results are the last search's.
      if (isListVisible) activate(activeIndex);
      else isEnterWaiting.current = wantsList;
    } else if (event.key === "Escape") {
      if (wantsList) event.preventDefault();
      setIsOpen(false);
      inputRef.current?.blur();
    }
  };

  const optionId = (index: number) => `${listId}-${index}`;

  return (
    <div className="relative max-w-xl flex-1">
      <Search
        aria-hidden
        size={16}
        className="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-fg-subtle"
      />
      <input
        ref={inputRef}
        type="text"
        role="combobox"
        aria-expanded={isListVisible}
        aria-controls={listId}
        aria-autocomplete="list"
        aria-activedescendant={isListVisible && optionCount > 0 ? optionId(activeIndex) : undefined}
        aria-label={t("search-label")}
        placeholder={isBigPicture ? t("search-short") : t("search-placeholder")}
        value={query}
        onChange={(event) => {
          isEnterWaiting.current = false;
          setQuery(event.target.value);
          setActiveIndex(0);
          setIsOpen(true);
        }}
        onFocus={() => setIsOpen(true)}
        onBlur={() => {
          // Escape and leaving the field both end here.
          isEnterWaiting.current = false;
          setIsOpen(false);
        }}
        onKeyDown={onKeyDown}
        className="h-9 w-full rounded-sm border border-border bg-surface-raised pr-16 pl-9 text-fg placeholder:text-fg-subtle focus:border-focus focus:outline-none"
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
          className="pop-in absolute top-full right-0 left-0 origin-top z-30 mt-1 overflow-hidden rounded-sm border border-border bg-surface-raised shadow-overlay"
        >
          {optionCount === 0 && !search.isFetching && (
            <p className="fade-in px-4 py-3 text-fg-muted">
              {t("search-no-results", { query: trimmed })}
            </p>
          )}
          {results.map((game, index) => (
            <div
              key={game.id}
              data-slide={game.id}
              id={optionId(index)}
              role="option"
              tabIndex={-1}
              aria-selected={index === activeIndex}
              onMouseDown={(event) => {
                event.preventDefault();
                openGame(game);
              }}
              onMouseEnter={() => setActiveIndex(index)}
              className={cx(
                "flex cursor-pointer items-center gap-3 border-border border-b px-2 py-2",
                index === activeIndex ? "bg-surface-hover" : undefined,
              )}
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
          {optionCount > 0 && (
            <div
              id={optionId(results.length)}
              role="option"
              tabIndex={-1}
              aria-selected={activeIndex === results.length}
              onMouseDown={(event) => {
                event.preventDefault();
                openAll();
              }}
              onMouseEnter={() => setActiveIndex(results.length)}
              className={cx(
                "flex cursor-pointer items-center justify-between px-4 py-2 text-fg-muted",
                activeIndex === results.length && "bg-surface-hover text-fg",
              )}
            >
              <span>{t("search-see-all", { count: matches.length, query: trimmed })}</span>
              <ArrowRight aria-hidden size={14} />
            </div>
          )}
        </div>
      )}
    </div>
  );
}

/** The wide store capsule, like Steam's search, falling back to hero art, then the cover. */
function Capsule({ game }: { game: GameSummary }) {
  const wide = fileUrl(game.header_path ?? game.hero_path);
  const cover = fileUrl(game.cover_path);
  return (
    <div className="flex h-[45px] w-[120px] shrink-0 items-center justify-center overflow-hidden rounded-sm bg-surface">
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
