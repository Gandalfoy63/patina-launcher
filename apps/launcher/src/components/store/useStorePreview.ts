import type { StoreQuery } from "@patina/bindings/StoreQuery";
import { useQuery } from "@tanstack/react-query";
import { api } from "../../lib/ipc";
import { keys } from "../../lib/queries";

/** The backend keeps a page this long too. */
const PREVIEW_FRESH_MS = 15 * 60_000;

/** The first games of a store page that this profile does not own, for a teaser of it. */
export function useStorePreview(page: StoreQuery) {
  const query = { ...page, ownership: "not_owned" as const };
  return useQuery({
    queryKey: [...keys.storePreview, query],
    queryFn: () => api.browseStore(query, null),
    staleTime: PREVIEW_FRESH_MS,
  });
}
