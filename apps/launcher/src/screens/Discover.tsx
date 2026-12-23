import { type ReactNode, useRef } from "react";
import { useSearchParams } from "react-router";
import { CategoryBar } from "../components/store/CategoryBar";
import { type HubTab, hubTab } from "../components/store/categories";
import { useT } from "../i18n/I18nProvider";
import { useKeptFocus } from "../lib/keptFocus";
import { useCatalogRefresh } from "../lib/queries";
import { useKeptScroll } from "../lib/scrollMemory";
import { Calendar } from "./discover/Calendar";
import { Hub } from "./discover/Hub";
import { EventsPage } from "./discover/StoreEvents";
import { TasteProfile } from "./discover/TasteProfile";
import { Wishlist } from "./discover/Wishlist";

const PAGES: Record<Exclude<HubTab, "for-you">, () => ReactNode> = {
  events: EventsPage,
  wishlist: Wishlist,
  calendar: Calendar,
  taste: TasteProfile,
};

/** A page of Discover beside the shop window: its title, then its content. */
function HubPage({ tab }: { tab: Exclude<HubTab, "for-you"> }) {
  const t = useT();
  const regionRef = useRef<HTMLDivElement>(null);
  const name = `discover-${tab}`;
  useCatalogRefresh();
  useKeptScroll(regionRef, name, true);
  useKeptFocus(regionRef, name);
  const Page = PAGES[tab];
  return (
    <div ref={regionRef} data-nav-region className="min-h-0 flex-1 overflow-y-auto px-8 py-6">
      <h1 className="mb-6 font-semibold text-2xl text-fg">{t(`store-category-${tab}`)}</h1>
      <Page />
    </div>
  );
}

/** Discover: the shop window, and the pages the category bar leads to. */
export function Discover() {
  const [params] = useSearchParams();
  const tab = hubTab(params.get("tab"));
  return (
    <div className="flex h-full flex-col">
      <CategoryBar />
      {tab === "for-you" ? <Hub /> : <HubPage key={tab} tab={tab} />}
    </div>
  );
}
