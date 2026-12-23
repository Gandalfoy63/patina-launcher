import type { BrowseMenu } from "@patina/bindings/BrowseMenu";
import type { DiscoverFeed } from "@patina/bindings/DiscoverFeed";
import type { DiscoverRow } from "@patina/bindings/DiscoverRow";
import type { RowKind } from "@patina/bindings/RowKind";
import type { CardShape } from "../../components/CardRow";
import { browseHref, listHref, tagNamed } from "../../components/store/categories";

/** "Under this price": the same as `LOW_PRICE_CENTS` in the backend. */
export const LOW_PRICE_CENTS = 1_000;

type RowLook = {
  shape: CardShape;
  /** Where See all leads; the genre most of its games share when there is no list for it. */
  href?: (row: DiscoverRow, menu: BrowseMenu | undefined) => string | undefined;
};

/**
 * How each row looks: covers and wide capsules take turns down the page, so
 * its sections do not all read as the same line.
 */
export const ROW_LOOKS: Record<RowKind, RowLook> = {
  recommended: { shape: "cover" },
  free_now: { shape: "wide", href: () => listHref("free") },
  because_you_played: { shape: "cover" },
  new_releases: { shape: "wide", href: () => listHref("new_releases") },
  top_sellers: { shape: "cover", href: () => listHref("top_sellers") },
  upcoming: { shape: "wide", href: () => listHref("upcoming") },
  top_in_genre: { shape: "wide", href: genreHref },
  on_sale: { shape: "wide", href: () => listHref("deals") },
  something_different: { shape: "cover" },
  popular_new: { shape: "cover", href: () => listHref("popular_new") },
  most_played: { shape: "wide", href: () => listHref("most_played") },
  top_rated: { shape: "cover", href: () => listHref("top_rated") },
  free_to_play: { shape: "wide", href: () => listHref("free") },
  under_price: {
    shape: "cover",
    href: () => browseHref({ max_price_cents: LOW_PRICE_CENTS, sort: "reviews" }),
  },
  hidden_gems: { shape: "wide", href: () => browseHref({ min_positive: 90, sort: "reviews" }) },
};

function genreHref(row: DiscoverRow, menu: BrowseMenu | undefined): string | undefined {
  const tag = tagNamed(menu, row.subject ?? "");
  return tag && browseHref({ tags: [tag.id] });
}

/** The genre most games of the row share, as the way to more like them. */
function sharedGenreHref(row: DiscoverRow, menu: BrowseMenu | undefined): string | undefined {
  const counts = new Map<string, number>();
  for (const genre of row.items.flatMap((item) => item.genres)) {
    counts.set(genre, (counts.get(genre) ?? 0) + 1);
  }
  for (const [genre] of [...counts].sort((left, right) => right[1] - left[1])) {
    const tag = tagNamed(menu, genre);
    if (tag) return browseHref({ tags: [tag.id] });
  }
  return undefined;
}

/** Where a row's See all leads. Every row leads somewhere, at least to all games. */
export function rowHref(row: DiscoverRow, menu: BrowseMenu | undefined): string {
  return (ROW_LOOKS[row.kind].href ?? sharedGenreHref)(row, menu) ?? browseHref({});
}

/** The feed without the games of the library, which Discover never shows. */
export function storeRows(feed: DiscoverFeed): DiscoverRow[] {
  return feed.rows.flatMap((row) => {
    const items = row.items.filter((item) => item.game_id === null);
    const more = row.more.filter((item) => item.game_id === null);
    return items.length > 0 ? [{ ...row, items, more }] : [];
  });
}
