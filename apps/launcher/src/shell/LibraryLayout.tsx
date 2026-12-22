import type { GameSummary } from "@patina/bindings/GameSummary";
import { cx, Skeleton } from "@patina/ui";
import { useVirtualizer } from "@tanstack/react-virtual";
import { Gamepad2, Search } from "lucide-react";
import { useMemo, useRef, useState } from "react";
import { NavLink, Outlet } from "react-router";
import { useT } from "../i18n/I18nProvider";
import { useBigPicture } from "../lib/bigPicture";
import { fileUrl } from "../lib/ipc";
import { useGames } from "../lib/queries";

const ROW_HEIGHT = 40;
const SKELETON_ROWS = 12;

/**
 * Library and game pages share Steam's library layout: the game list on the
 * left with an instant name filter, the grid or the open game on the right.
 */
export function LibraryLayout() {
  // Big Picture shows covers only, like a console: no list beside them.
  const isBigPicture = useBigPicture().data?.is_on ?? false;
  return (
    <div className="flex h-full min-h-0">
      {!isBigPicture && <GameListPanel />}
      <div className="min-w-0 flex-1 overflow-y-auto">
        <Outlet />
      </div>
    </div>
  );
}

/** The store's square icon for the game, like Steam's list; a plain mark when there is none. */
function GameIcon({ game }: { game: GameSummary }) {
  const icon = fileUrl(game.icon_path);
  if (!icon) {
    return (
      <span
        aria-hidden
        className="flex size-7 shrink-0 items-center justify-center rounded-sm bg-surface-raised text-fg-subtle"
      >
        <Gamepad2 size={16} />
      </span>
    );
  }
  return (
    <img
      src={icon}
      alt=""
      loading="lazy"
      width={28}
      height={28}
      className="size-7 shrink-0 rounded-sm object-cover"
    />
  );
}

function GameListPanel() {
  const t = useT();
  const games = useGames();
  const [filter, setFilter] = useState("");
  const scrollRef = useRef<HTMLDivElement>(null);

  const visible = useMemo<GameSummary[]>(() => {
    const needle = filter.trim().toLowerCase();
    const all = games.data ?? [];
    const sorted = [...all].sort((left, right) => left.sort_title.localeCompare(right.sort_title));
    return needle ? sorted.filter((game) => game.title.toLowerCase().includes(needle)) : sorted;
  }, [games.data, filter]);

  const virtualizer = useVirtualizer({
    count: visible.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 10,
  });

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
      <p className="px-4 pb-2 font-semibold text-fg-subtle text-xs tabular-nums">
        {t("library-list-heading", { count: visible.length })}
      </p>
      <div ref={scrollRef} className="min-h-0 flex-1 overflow-y-auto px-2 pb-3">
        {games.isPending ? (
          <div className="flex flex-col gap-2 px-2" aria-busy="true">
            {Array.from({ length: SKELETON_ROWS }, (_, index) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
              <Skeleton key={index} className="h-6" />
            ))}
          </div>
        ) : visible.length === 0 ? (
          <p className="px-2 py-4 text-fg-subtle text-sm">{t("library-list-empty")}</p>
        ) : (
          <ul className="relative" style={{ height: virtualizer.getTotalSize() }}>
            {virtualizer.getVirtualItems().map((item) => {
              const game = visible[item.index];
              if (!game) return null;
              return (
                <li
                  key={game.id}
                  className="absolute right-0 left-0"
                  style={{ top: item.start, height: ROW_HEIGHT }}
                >
                  <NavLink
                    to={`/game/${game.id}`}
                    className={({ isActive }) =>
                      cx(
                        "flex h-full items-center gap-3 rounded-sm px-2 outline-none focus-visible:ring-2 focus-visible:ring-focus",
                        isActive ? "bg-surface-raised text-fg" : "hover:bg-surface-hover",
                        !isActive &&
                          (game.is_installed ? "text-fg-muted hover:text-fg" : "text-fg-subtle"),
                      )
                    }
                  >
                    <GameIcon game={game} />
                    <span className="truncate text-base">{game.title}</span>
                  </NavLink>
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </aside>
  );
}
