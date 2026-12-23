import type { Ownership } from "@patina/bindings/Ownership";
import type { StoreList } from "@patina/bindings/StoreList";
import type { StoreQuery } from "@patina/bindings/StoreQuery";
import type { StoreSort } from "@patina/bindings/StoreSort";
import { isPlayMode } from "./multiplayer";

export const BROWSE_PATH = "/discover/browse";
export const SEARCH_PATH = "/search";

export const STORE_LISTS: StoreList[] = [
  "top_sellers",
  "most_played",
  "deals",
  "new_releases",
  "popular_new",
  "upcoming",
  "top_rated",
  "free",
];

export const STORE_SORTS: StoreSort[] = [
  "relevance",
  "released",
  "reviews",
  "price_low",
  "price_high",
  "discount",
  "name",
];

const OWNERSHIPS: Ownership[] = ["all", "owned", "not_owned"];
const MAX_PERCENT = 100;
/** The catalog asks for the US store. */
export const CATALOG_CURRENCY = "USD";

/** Every game of the store this profile does not own: where each browse link starts. */
export const EMPTY_STORE_QUERY: StoreQuery = {
  text: "",
  list: null,
  tags: [],
  players: [],
  max_price_cents: null,
  is_on_sale: false,
  min_discount: null,
  min_positive: null,
  min_year: null,
  max_year: null,
  is_deck_ready: false,
  has_controller: false,
  hides_ai: false,
  ownership: "not_owned",
  sort: "relevance",
};

/** A whole number of the address, or null when it is missing or out of range. */
function wholeNumber(value: string | null, max = Number.MAX_SAFE_INTEGER): number | null {
  if (value === null || !/^\d+$/.test(value)) return null;
  const number = Number(value);
  return number <= max ? number : null;
}

function listed<T extends string>(value: string | null, values: readonly T[]): T | null {
  return values.find((candidate) => candidate === value) ?? null;
}

function parts(value: string | null): string[] {
  return [...new Set((value ?? "").split(",").filter((part) => part !== ""))];
}

/** Reads the query of a browse or search address. What it cannot read filters nothing. */
export function parseStoreQuery(
  params: URLSearchParams,
  defaultOwnership: Ownership = EMPTY_STORE_QUERY.ownership,
): StoreQuery {
  return {
    text: params.get("q")?.trim() ?? "",
    list: listed(params.get("list"), STORE_LISTS),
    tags: parts(params.get("tags")).flatMap((part) => wholeNumber(part) ?? []),
    players: parts(params.get("players")).filter(isPlayMode),
    max_price_cents: wholeNumber(params.get("price")),
    is_on_sale: params.get("sale") === "yes",
    min_discount: wholeNumber(params.get("discount"), MAX_PERCENT),
    min_positive: wholeNumber(params.get("positive"), MAX_PERCENT),
    min_year: wholeNumber(params.get("from")),
    max_year: wholeNumber(params.get("to")),
    is_deck_ready: params.get("deck") === "yes",
    has_controller: params.get("controller") === "yes",
    hides_ai: params.get("ai") === "hide",
    ownership: listed(params.get("owned"), OWNERSHIPS) ?? defaultOwnership,
    sort: listed(params.get("sort"), STORE_SORTS) ?? "relevance",
  };
}

/** The address parameters of a query, without what filters nothing. */
export function storeQueryParams(
  query: StoreQuery,
  defaultOwnership: Ownership = EMPTY_STORE_QUERY.ownership,
): URLSearchParams {
  const params = new URLSearchParams();
  const set = (name: string, value: string | number | null) => {
    if (value !== null && value !== "") params.set(name, String(value));
  };
  set("q", query.text);
  set("list", query.list);
  set("tags", query.tags.join(","));
  set("players", query.players.join(","));
  set("price", query.max_price_cents);
  set("sale", query.is_on_sale ? "yes" : null);
  set("discount", query.min_discount);
  set("positive", query.min_positive);
  set("from", query.min_year);
  set("to", query.max_year);
  set("deck", query.is_deck_ready ? "yes" : null);
  set("controller", query.has_controller ? "yes" : null);
  set("ai", query.hides_ai ? "hide" : null);
  set("owned", query.ownership === defaultOwnership ? null : query.ownership);
  set("sort", query.sort === "relevance" ? null : query.sort);
  return params;
}

/**
 * The browse page of a query. An event's own query says nothing about what the
 * profile owns, so its page hides owned games like the others.
 */
export function storeQueryHref(query: StoreQuery, eventId?: string): string {
  const isEventDefault = eventId !== undefined && query.ownership === "all";
  const params = storeQueryParams(isEventDefault ? { ...query, ownership: "not_owned" } : query);
  if (eventId !== undefined) params.set("event", eventId);
  const search = params.toString();
  return search ? `${BROWSE_PATH}?${search}` : BROWSE_PATH;
}

/** The search page for `text`; its start page when there is none. */
export function searchHref(text: string): string {
  const trimmed = text.trim();
  return trimmed ? `${SEARCH_PATH}?${new URLSearchParams({ q: trimmed })}` : SEARCH_PATH;
}
