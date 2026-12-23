import type { Ownership } from "@patina/bindings/Ownership";
import type { StoreQuery } from "@patina/bindings/StoreQuery";
import { useMemo, useState } from "react";
import { useLocation, useNavigationType, useSearchParams } from "react-router";
import { parseStoreQuery, storeQueryParams } from "../../lib/storeQuery";

/** Changes some filters of a query; the rest stays. */
export type ChangeFilters = (changes: Partial<StoreQuery>) => void;

/** The filters of a browse or search page. They live in the address, so Back and links restore them. */
export function useStoreFilters(defaultOwnership: Ownership) {
  const [params, setParams] = useSearchParams();
  const address = params.toString();
  const query = useMemo(
    () => parseStoreQuery(new URLSearchParams(address), defaultOwnership),
    [address, defaultOwnership],
  );
  const eventId = params.get("event");
  const change: ChangeFilters = (changes) => {
    const next = storeQueryParams({ ...query, ...changes }, defaultOwnership);
    if (eventId !== null) next.set("event", eventId);
    setParams(next, { replace: true });
  };
  return { query, eventId, change };
}

/**
 * Names the page on screen. A link or Back leads to another page, which starts
 * or returns at its own place; a filter replaces the address of the same one.
 */
export function usePageId(): string {
  const { key } = useLocation();
  const isReplaced = useNavigationType() === "REPLACE";
  const [page, setPage] = useState({ key, id: key });
  if (page.key === key) return page.id;
  const id = isReplaced ? page.id : key;
  setPage({ key, id });
  return id;
}
