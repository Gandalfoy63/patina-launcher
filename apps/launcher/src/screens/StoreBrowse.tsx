import type { BrowseMenu } from "@patina/bindings/BrowseMenu";
import type { StoreEvent } from "@patina/bindings/StoreEvent";
import type { StoreQuery } from "@patina/bindings/StoreQuery";
import { Button, Skeleton } from "@patina/ui";
import { ExternalLink } from "lucide-react";
import { useMemo } from "react";
import { CategoryBar } from "../components/store/CategoryBar";
import { StoreView } from "../components/store/StoreView";
import { useBrowseMenu } from "../components/store/useBrowseMenu";
import { usePageId, useStoreFilters } from "../components/store/useStoreFilters";
import { type Translate, useI18n } from "../i18n/I18nProvider";
import { formatDate } from "../lib/format";
import { api } from "../lib/ipc";
import { EMPTY_STORE_QUERY } from "../lib/storeQuery";

/** The part of the query that is the page itself: its event, its list, or its first tag. */
function pageQuery(query: StoreQuery, event: StoreEvent | undefined): StoreQuery {
  if (event) return { ...EMPTY_STORE_QUERY, ...event.query, ownership: "not_owned" };
  if (query.list) return { ...EMPTY_STORE_QUERY, list: query.list };
  return { ...EMPTY_STORE_QUERY, tags: query.tags.slice(0, 1) };
}

function pageTitle(t: Translate, query: StoreQuery, menu: BrowseMenu | undefined): string | null {
  if (query.list) return t(`browse-list-${query.list}`);
  const [first] = query.tags;
  if (first === undefined) return t("browse-all-games");
  if (!menu) return null;
  const tag = [...menu.genres, ...menu.tags].find(({ id }) => id === first);
  return tag?.name ?? t("browse-unknown-tag", { id: String(first) });
}

function EventLine({ event }: { event: StoreEvent }) {
  const { locale, t } = useI18n();
  const from = formatDate(locale, event.starts_at);
  const to = formatDate(locale, event.ends_at);
  const url = event.store_url;
  return (
    <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
      <span>
        {event.is_live
          ? t("browse-event-live", { from, to })
          : t("browse-event-dates", { from, to })}
      </span>
      {url && (
        <Button
          size="sm"
          variant="ghost"
          icon={ExternalLink}
          onClick={() => void api.openLink(url)}
        >
          {t("action-view-on-store")}
        </Button>
      )}
    </div>
  );
}

/** One endless page of the store: a list, a tag, a sale or a fest, narrowed by its filters. */
export function StoreBrowse() {
  const { t } = useI18n();
  const pageId = usePageId();
  const menu = useBrowseMenu();
  const { query, eventId, change } = useStoreFilters("not_owned");
  const event = menu.data?.events.find(({ id }) => id === eventId);
  const isEventUnknown = eventId !== null && !event;
  // Until the event is known, nothing can be told apart from its own query.
  const isEventAwaited = isEventUnknown && menu.isPending;
  const base = useMemo(
    () => (isEventAwaited ? query : pageQuery(query, event)),
    [isEventAwaited, query, event],
  );
  const title = event
    ? event.title
    : isEventAwaited
      ? null
      : isEventUnknown
        ? t("browse-event-over")
        : pageTitle(t, query, menu.isPending ? undefined : (menu.data ?? NO_MENU));
  const description = event ? (
    <EventLine event={event} />
  ) : isEventAwaited ? (
    <Skeleton className="h-4 w-56" />
  ) : isEventUnknown ? (
    t("browse-event-over-help")
  ) : query.list ? (
    t(`browse-list-${query.list}-help`)
  ) : (
    t("browse-all-games-help")
  );

  return (
    <div className="flex h-full flex-col">
      <CategoryBar />
      <StoreView
        key={pageId}
        name="store-browse"
        title={title ?? <Skeleton className="h-6 w-40 self-center" />}
        description={description}
        query={query}
        base={base}
        change={change}
        emptyTitle={t("discover-filtered-empty")}
      />
    </div>
  );
}

/** When the menu cannot be read, a tag still opens, without its name. */
const NO_MENU: BrowseMenu = { genres: [], tags: [], events: [] };
