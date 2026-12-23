import type { BrowseMenu } from "@patina/bindings/BrowseMenu";
import type { StoreList } from "@patina/bindings/StoreList";
import type { StoreQuery } from "@patina/bindings/StoreQuery";
import type { StoreTag } from "@patina/bindings/StoreTag";
import { EMPTY_STORE_QUERY, storeQueryHref } from "../../lib/storeQuery";

/** The browse page of `changes`, over every game this profile does not own. */
export const browseHref = (changes: Partial<StoreQuery>): string =>
  storeQueryHref({ ...EMPTY_STORE_QUERY, ...changes });

export const listHref = (list: StoreList): string => browseHref({ list });

/** The parts of Discover that are not a list of the store. */
export const HUB_TABS = ["for-you", "events", "wishlist", "calendar", "taste"] as const;
export type HubTab = (typeof HUB_TABS)[number];

export function hubTab(value: string | null): HubTab {
  return HUB_TABS.find((tab) => tab === value) ?? "for-you";
}

export const tabHref = (tab: HubTab): string =>
  tab === "for-you" ? "/discover" : `/discover?tab=${tab}`;

/** The name games and rows give a tag: in English, whatever the language of the menu. */
export const englishName = (menu: BrowseMenu | undefined, tag: StoreTag): string =>
  menu?.english_names?.[tag.id] ?? tag.name;

/** The tag of a genre by the name games give it. */
export function tagNamed(menu: BrowseMenu | undefined, name: string): StoreTag | undefined {
  const wanted = name.trim().toLowerCase();
  return [...(menu?.genres ?? []), ...(menu?.tags ?? [])].find(
    (tag) => englishName(menu, tag).toLowerCase() === wanted,
  );
}
