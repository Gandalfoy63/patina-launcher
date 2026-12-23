import type { BrowseMenu } from "@patina/bindings/BrowseMenu";
import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import type { StoreTag } from "@patina/bindings/StoreTag";
import { cx } from "@patina/ui";
import { useMemo } from "react";
import { Link } from "react-router";
import { browseHref, englishName } from "../../components/store/categories";
import { Capsule } from "../../components/store/parts";
import { useT } from "../../i18n/I18nProvider";
import { SectionHeader } from "./SectionHeader";

const TILE_COUNT = 12;
/** Lines of two and of four both end full. */
const TILES_PER_LINE = 4;
const COVERS_PER_TILE = 3;

type Tile = { genre: StoreTag; games: DiscoverItem[] };

/**
 * The covers of each genre, from the games Discover already has. A game shows
 * on one tile only, so no two tiles look the same.
 */
function fillTiles(menu: BrowseMenu | undefined, items: DiscoverItem[]): Tile[] {
  const used = new Set<string>();
  const tiles = (menu?.genres ?? [])
    .map((genre) => {
      const name = englishName(menu, genre).toLowerCase();
      const games = items
        .filter(
          (item) =>
            item.cover_path !== null &&
            !used.has(item.key) &&
            item.genres.some((candidate) => candidate.toLowerCase() === name),
        )
        .slice(0, COVERS_PER_TILE);
      for (const game of games) used.add(game.key);
      return { genre, games };
    })
    .filter((tile) => tile.games.length === COVERS_PER_TILE)
    .slice(0, TILE_COUNT);
  const isLastLineShort = tiles.length > TILES_PER_LINE;
  return isLastLineShort ? tiles.slice(0, tiles.length - (tiles.length % TILES_PER_LINE)) : tiles;
}

/** The big genres as tiles made of their own games' covers. */
export function GenreTiles({
  menu,
  items,
  isBigPicture,
}: {
  menu: BrowseMenu | undefined;
  items: DiscoverItem[];
  isBigPicture: boolean;
}) {
  const t = useT();
  const tiles = useMemo(() => fillTiles(menu, items), [menu, items]);
  if (tiles.length === 0) return null;
  return (
    <section aria-labelledby="genres-heading" className="flex flex-col gap-3">
      <SectionHeader id="genres-heading" title={t("discover-genres")} />
      <ul
        className={cx(
          "grid gap-4",
          isBigPicture
            ? "grid-cols-4"
            : cx("grid-cols-2 lg:grid-cols-4", tiles.length === TILE_COUNT && "2xl:grid-cols-6"),
        )}
      >
        {tiles.map(({ genre, games }) => (
          <li key={genre.id}>
            <Link
              to={browseHref({ tags: [genre.id] })}
              className="group block overflow-hidden rounded-md border border-border bg-surface-raised outline-none transition-colors duration-(--duration-fast) ease-standard hover:border-border-strong focus-visible:ring-2 focus-visible:ring-focus"
            >
              <span aria-hidden className="grid grid-cols-3">
                {games.map((game) => (
                  <Capsule
                    key={game.key}
                    item={{ ...game, header_path: null }}
                    className="aspect-[2/3]"
                  />
                ))}
              </span>
              <span className="block truncate px-3 py-2 font-semibold text-base text-fg group-hover:text-accent">
                {genre.name}
              </span>
            </Link>
          </li>
        ))}
      </ul>
    </section>
  );
}
