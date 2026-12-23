import type { GameSummary } from "@patina/bindings/GameSummary";
import { cx, Skeleton } from "@patina/ui";
import { useVirtualizer } from "@tanstack/react-virtual";
import { ChevronRight, FolderClosed, Gamepad2, LayoutGrid, Search } from "lucide-react";
import { memo, useLayoutEffect, useMemo, useRef, useState } from "react";
import { NavLink, Outlet, useMatch } from "react-router";
import { useT } from "../i18n/I18nProvider";
import { hasArt } from "../lib/art";
import { useBigPicture } from "../lib/bigPicture";
import { fileUrl } from "../lib/ipc";
import { useBootstrap, useGames, usePrefetchGame } from "../lib/queries";
import { useScrollMemory } from "../lib/scrollMemory";

const ROW_HEIGHT = 40;
const SKELETON_ROWS = 12;

/**
 * Library and game pages share Steam's library layout: the game list on the
 * left with an instant name filter, the grid or the open game on the right.
 */
export function LibraryLayout() {
  // Big Picture shows covers only, like a console: no list beside them.
  const isBigPicture = useBigPicture().data?.is_on ?? false;
  const pageRef = useRef<HTMLDivElement>(null);
  useScrollMemory(pageRef, "library");
  return (
    <div className="flex h-full min-h-0">
      {!isBigPicture && <GameListPanel />}
      {/* A layer for good, like the shell's regions: see lib/entrances.ts. */}
      <div
        ref={pageRef}
        data-page="whole"
        className="min-w-0 flex-1 overflow-y-auto will-change-[transform,opacity]"
      >
        <div className="h-full will-change-transform">
          <Outlet />
        </div>
      </div>
    </div>
  );
}

type ListRow = { kind: "game"; game: GameSummary } | { kind: "folder"; count: number };

/** The store's square icon for the game, like Steam's list; a plain mark when there is none. */
function GameIcon({ game }: { game: GameSummary }) {
  const icon = fileUrl(game.icon_path);
  if (!icon) {
    return (
      <span
        aria-hidden
        className="flex size-8 shrink-0 items-center justify-center rounded-sm bg-surface-raised text-fg-subtle"
      >
        <Gamepad2 size={16} />
      </span>
    );
  }
  return (
    <img
      src={icon}
      alt=""
      // Only rows near the view exist, so each is wanted now, with its row.
      decoding="sync"
      // The store's own size: drawn pixel for pixel, never squeezed.
      width={32}
      height={32}
      className="size-8 shrink-0 rounded-sm object-cover"
    />
  );
}

/** One game of the list. Rows around it come and go while scrolling, so it only renders for its own changes. */
const GameLink = memo(function GameLink({ game }: { game: GameSummary }) {
  const prefetch = usePrefetchGame();
  const read = () => prefetch(game);
  return (
    <NavLink
      to={`/game/${game.id}`}
      onPointerEnter={read}
      onFocus={read}
      className={({ isActive }) =>
        cx(
          "flex h-full items-center gap-3 rounded-sm px-2 outline-none transition-colors duration-(--duration-fast) ease-standard focus-visible:ring-2 focus-visible:ring-focus",
          isActive ? "bg-surface-raised text-fg" : "hover:bg-surface-hover",
          !isActive && (game.is_installed ? "text-fg-muted hover:text-fg" : "text-fg-subtle"),
        )
      }
    >
      <GameIcon game={game} />
      <span className="truncate text-base">{game.title}</span>
    </NavLink>
  );
});

/** Where the list was scrolled when it was last on screen. */
let lastListOffset = 0;

function GameListPanel() {
  const t = useT();
  const games = useGames();
  const [filter, setFilter] = useState("");
  const scrollRef = useRef<HTMLDivElement>(null);

  const bootstrap = useBootstrap();
  const hidesMissingArt = bootstrap.data?.settings.hide_games_without_art ?? true;
  const [isFolderOpen, setFolderOpen] = useState(false);

  const visible = useMemo<GameSummary[]>(() => {
    const needle = filter.trim().toLowerCase();
    const all = games.data ?? [];
    const sorted = [...all].sort((left, right) => left.sort_title.localeCompare(right.sort_title));
    return needle ? sorted.filter((game) => game.title.toLowerCase().includes(needle)) : sorted;
  }, [games.data, filter]);

  // Like a Steam collection: games without art in one folder at the end,
  // closed until opened. A filter searches every game.
  const rows = useMemo<ListRow[]>(() => {
    if (!hidesMissingArt || filter.trim()) {
      return visible.map((game) => ({ kind: "game", game }));
    }
    const withArt = visible.filter(hasArt);
    const withoutArt = visible.filter((game) => !hasArt(game));
    const list: ListRow[] = withArt.map((game) => ({ kind: "game", game }));
    if (withoutArt.length > 0) {
      list.push({ kind: "folder", count: withoutArt.length });
      if (isFolderOpen) list.push(...withoutArt.map((game) => ({ kind: "game" as const, game })));
    }
    return list;
  }, [visible, filter, hidesMissingArt, isFolderOpen]);

  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 10,
    initialOffset: () => lastListOffset,
    // Rows may follow the scroll by a frame; the overscan covers it.
    useFlushSync: false,
  });

  // The list comes back where it was, moved only when the open game is out of view.
  const openGameId = useMatch("/game/:gameId")?.params.gameId;
  const hasRows = rows.length > 0;
  // biome-ignore lint/correctness/useExhaustiveDependencies: once, when the rows are there
  useLayoutEffect(() => {
    const region = scrollRef.current;
    if (!region || !hasRows) return;
    region.scrollTop = lastListOffset;
    const index = rows.findIndex((row) => row.kind === "game" && row.game.id === openGameId);
    const top = index * ROW_HEIGHT;
    const isInView =
      top >= lastListOffset && top + ROW_HEIGHT <= lastListOffset + region.clientHeight;
    if (index >= 0 && !isInView) {
      region.scrollTop = top - (region.clientHeight - ROW_HEIGHT) / 2;
    }
  }, [hasRows]);

  return (
    <aside
      aria-label={t("library-list-label")}
      className="hidden w-72 shrink-0 flex-col border-border border-r bg-surface/70 md:flex"
    >
      <div className="relative p-3">
        <Search
          aria-hidden
          size={14}
          className="pointer-events-none absolute top-1/2 left-6 -translate-y-1/2 text-fg-subtle"
        />
        <input
          type="text"
          value={filter}
          onChange={(event) => setFilter(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Escape" && filter) {
              event.preventDefault();
              setFilter("");
            }
          }}
          aria-label={t("library-filter-label")}
          placeholder={t("library-filter-placeholder")}
          className="h-8 w-full rounded-sm border border-border bg-canvas pr-3 pl-8 text-fg text-sm placeholder:text-fg-subtle focus:border-focus focus:outline-none"
        />
      </div>
      <NavLink
        to="/library"
        end
        className={({ isActive }) =>
          cx(
            "mx-2 mb-1 flex items-center gap-2 rounded-sm px-2 py-1.5 font-semibold text-xs tabular-nums outline-none transition-colors duration-(--duration-fast) ease-standard focus-visible:ring-2 focus-visible:ring-focus",
            isActive
              ? "bg-surface-raised text-fg"
              : "text-fg-subtle hover:bg-surface-hover hover:text-fg",
          )
        }
      >
        <LayoutGrid aria-hidden size={14} />
        {t("library-list-heading", { count: visible.length })}
      </NavLink>
      <div
        ref={scrollRef}
        data-still-images
        onScroll={(event) => {
          lastListOffset = event.currentTarget.scrollTop;
        }}
        className="min-h-0 flex-1 overflow-y-auto px-2 pb-3"
      >
        {games.isPending ? (
          <div className="flex flex-col gap-2 px-2" aria-busy="true">
            {Array.from({ length: SKELETON_ROWS }, (_, index) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
              <Skeleton key={index} className="h-6" />
            ))}
          </div>
        ) : visible.length === 0 ? (
          <p className="fade-in px-2 py-4 text-fg-subtle text-sm">{t("library-list-empty")}</p>
        ) : (
          <ul className="fade-in relative" style={{ height: virtualizer.getTotalSize() }}>
            {virtualizer.getVirtualItems().map((item) => {
              const row = rows[item.index];
              if (!row) return null;
              if (row.kind === "folder") {
                return (
                  <li
                    key="no-art-folder"
                    className="absolute right-0 left-0"
                    style={{ top: item.start, height: ROW_HEIGHT }}
                  >
                    <button
                      type="button"
                      aria-expanded={isFolderOpen}
                      onClick={() => setFolderOpen(!isFolderOpen)}
                      className="flex h-full w-full items-center gap-3 rounded-sm px-2 text-fg-subtle text-sm outline-none hover:bg-surface-hover hover:text-fg focus-visible:ring-2 focus-visible:ring-focus"
                    >
                      <ChevronRight
                        aria-hidden
                        size={14}
                        className={cx(
                          "shrink-0 transition-transform duration-(--duration-base) ease-standard",
                          isFolderOpen && "rotate-90",
                        )}
                      />
                      <FolderClosed aria-hidden size={16} className="shrink-0" />
                      <span className="truncate">
                        {t("library-no-art-folder", { count: row.count })}
                      </span>
                    </button>
                  </li>
                );
              }
              const game = row.game;
              return (
                <li
                  key={game.id}
                  className="absolute right-0 left-0"
                  style={{ top: item.start, height: ROW_HEIGHT }}
                >
                  <GameLink game={game} />
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </aside>
  );
}
