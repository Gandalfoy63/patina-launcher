import type { GameSummary } from "@patina/bindings/GameSummary";
import { cx, Kbd } from "@patina/ui";
import { Search } from "lucide-react";
import { type KeyboardEvent, useEffect, useId, useMemo, useRef, useState } from "react";
import { useNavigate } from "react-router";
import { Cover } from "../components/Cover";
import { useT } from "../i18n/I18nProvider";
import { platformLabel } from "../lib/labels";
import { useGames, useSearch } from "../lib/queries";

const MAX_SUGGESTIONS = 8;

/** Instant library search with typo tolerance, opened from anywhere with Ctrl+K. */
export function SearchBox() {
  const t = useT();
  const navigate = useNavigate();
  const listId = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState("");
  const [isOpen, setIsOpen] = useState(false);
  const [activeIndex, setActiveIndex] = useState(0);
  const games = useGames();
  const search = useSearch(query);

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

  const results = useMemo<GameSummary[]>(() => {
    const byId = new Map((games.data ?? []).map((game) => [game.id, game]));
    return (search.data ?? []).flatMap((id) => byId.get(id) ?? []).slice(0, MAX_SUGGESTIONS);
  }, [games.data, search.data]);

  const hasQuery = query.trim().length > 0;
  const isListVisible = isOpen && hasQuery;

  const open = (game: GameSummary) => {
    setIsOpen(false);
    setQuery("");
    navigate(`/game/${game.id}`);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      setActiveIndex((index) =>
        results.length === 0 ? 0 : (index + step + results.length) % results.length,
      );
    } else if (event.key === "Enter") {
      const game = results[activeIndex];
      if (game) open(game);
    } else if (event.key === "Escape") {
      if (isListVisible) event.preventDefault();
      setIsOpen(false);
      inputRef.current?.blur();
    }
  };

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
        aria-activedescendant={
          isListVisible && results[activeIndex] ? `${listId}-${activeIndex}` : undefined
        }
        aria-label={t("search-label")}
        placeholder={t("search-placeholder")}
        value={query}
        onChange={(event) => {
          setQuery(event.target.value);
          setActiveIndex(0);
          setIsOpen(true);
        }}
        onFocus={() => setIsOpen(true)}
        onBlur={() => setIsOpen(false)}
        onKeyDown={onKeyDown}
        className="h-9 w-full rounded-md border border-border bg-surface-raised pr-16 pl-9 text-fg placeholder:text-fg-subtle focus:border-focus focus:outline-none"
      />
      <span className="pointer-events-none absolute top-1/2 right-3 -translate-y-1/2">
        <Kbd>Ctrl K</Kbd>
      </span>
      {isListVisible && (
        <div
          id={listId}
          role="listbox"
          aria-label={t("search-results")}
          className="absolute top-full right-0 left-0 z-20 mt-2 overflow-hidden rounded-lg border border-border bg-surface-raised py-1 shadow-overlay"
        >
          {results.length === 0 && !search.isFetching && (
            <li className="px-4 py-3 text-fg-muted">
              {t("search-no-results", { query: query.trim() })}
            </li>
          )}
          {results.map((game, index) => (
            <div
              key={game.id}
              id={`${listId}-${index}`}
              role="option"
              tabIndex={-1}
              aria-selected={index === activeIndex}
              onMouseDown={(event) => {
                event.preventDefault();
                open(game);
              }}
              onMouseEnter={() => setActiveIndex(index)}
              className={cx(
                "flex cursor-pointer items-center gap-3 px-3 py-2",
                index === activeIndex && "bg-surface-hover",
              )}
            >
              <Cover game={game} isThumbnail className="w-8 shrink-0 rounded-sm" />
              <div className="min-w-0">
                <p className="truncate text-fg">
                  <Highlight text={game.title} query={query.trim()} />
                </p>
                <p className="truncate text-fg-subtle text-xs">{platformLabel(t, game.platform)}</p>
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

/** Marks the part of `text` that matches `query`, when it matches literally. */
function Highlight({ text, query }: { text: string; query: string }) {
  const start = query ? text.toLowerCase().indexOf(query.toLowerCase()) : -1;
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
