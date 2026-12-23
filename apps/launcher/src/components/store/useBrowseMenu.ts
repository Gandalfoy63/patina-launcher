import { useQuery } from "@tanstack/react-query";
import { api } from "../../lib/ipc";
import { keys } from "../../lib/queries";

/** Fests begin and end during a session, so it is asked for again after a while. */
const MENU_FRESH_MS = 10 * 60_000;

export const browseMenuQuery = {
  queryKey: keys.browseMenu,
  queryFn: api.getBrowseMenu,
  staleTime: MENU_FRESH_MS,
};

/** The genres, tags and fests of the store. */
export const useBrowseMenu = () => useQuery(browseMenuQuery);
