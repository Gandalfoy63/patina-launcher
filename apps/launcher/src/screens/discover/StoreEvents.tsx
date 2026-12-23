import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import type { StoreEvent } from "@patina/bindings/StoreEvent";
import type { StoreEventKind } from "@patina/bindings/StoreEventKind";
import { Badge, Button, buttonClasses, cx, EmptyState, Skeleton } from "@patina/ui";
import { ArrowRight, Gamepad2, type LucideIcon, RefreshCw, Tag, Tent } from "lucide-react";
import { Link } from "react-router";
import { QueryError } from "../../components/ErrorMessage";
import { Capsule, ItemLink } from "../../components/store/parts";
import { useBrowseMenu } from "../../components/store/useBrowseMenu";
import { useStorePreview } from "../../components/store/useStorePreview";
import { useI18n, useT } from "../../i18n/I18nProvider";
import { formatDate, formatRelativeTime } from "../../lib/format";
import { storeQueryHref } from "../../lib/storeQuery";

const BANNER_GAMES = 6;
/** Beside the banner on Discover; the rest are on their own page. */
const EVENTS_BESIDE = 3;
const SKELETON_EVENTS = 4;

const EVENT_ICONS: Record<StoreEventKind, LucideIcon> = {
  sale: Tag,
  fest: Tent,
  next_fest: Gamepad2,
};

const eventHref = (event: StoreEvent) => storeQueryHref(event.query, event.id);

function BannerGames({ event }: { event: StoreEvent }) {
  const games = useStorePreview(event.query);
  // The banner says what matters without them, and its page tells what went wrong.
  if (games.isError) return null;
  const items: (DiscoverItem | null)[] =
    games.data?.items.slice(0, BANNER_GAMES) ?? Array.from({ length: BANNER_GAMES }, () => null);
  return (
    <ul className="grid flex-[3] basis-72 grid-cols-3 gap-2 self-center">
      {items.map((item, index) => (
        // The place is the identity: a placeholder becomes the game that comes in it.
        // biome-ignore lint/suspicious/noArrayIndexKey: fixed places
        <li key={index}>
          {item ? (
            <ItemLink
              item={item}
              className="group block rounded-md outline-none focus-visible:ring-2 focus-visible:ring-focus"
            >
              <Capsule
                item={item}
                className="aspect-[460/215] rounded-md border border-border group-hover:border-border-strong"
              />
              <span className="sr-only">{item.title}</span>
            </ItemLink>
          ) : (
            <Skeleton className="aspect-[460/215] w-full" />
          )}
        </li>
      ))}
    </ul>
  );
}

/** A sale or fest that runs now: what it is, until when, and some of its games. */
export function EventBanner({ event }: { event: StoreEvent }) {
  const { locale, t } = useI18n();
  const Icon = EVENT_ICONS[event.kind];
  return (
    <section
      aria-label={event.title}
      className="flex flex-wrap gap-x-6 gap-y-6 rounded-lg border border-accent bg-surface-raised p-6"
    >
      <div className="flex min-w-0 flex-[2] basis-48 flex-col items-start justify-center gap-2">
        <Badge tone="accent" icon={Icon}>
          {t(`store-event-live-${event.kind}`)}
        </Badge>
        <h2 className="text-balance font-semibold text-2xl text-fg 2xl:text-3xl">{event.title}</h2>
        <p className="text-base text-fg-muted">
          {t("store-event-ends", {
            date: formatDate(locale, event.ends_at),
            when: formatRelativeTime(locale, event.ends_at),
          })}
        </p>
        <Link to={eventHref(event)} className={cx(buttonClasses("secondary", "md"), "mt-3")}>
          {t("store-event-open")}
          <ArrowRight aria-hidden size="1rem" />
        </Link>
      </div>
      <BannerGames event={event} />
    </section>
  );
}

/** One line of the list of events: what, and when. */
function EventLine({ event }: { event: StoreEvent }) {
  const { locale, t } = useI18n();
  const Icon = EVENT_ICONS[event.kind];
  const at = event.is_live ? event.ends_at : event.starts_at;
  return (
    <Link
      to={eventHref(event)}
      className="flex h-full items-center gap-3 rounded-md border border-border bg-surface/85 p-3 outline-none transition-colors duration-(--duration-fast) ease-standard hover:border-border-strong hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus"
    >
      <span className="flex size-10 shrink-0 items-center justify-center rounded-sm bg-surface-raised">
        <Icon
          aria-hidden
          size="1.25rem"
          className={event.is_live ? "text-accent" : "text-fg-subtle"}
        />
      </span>
      <span className="flex min-w-0 flex-col">
        <span className="truncate font-semibold text-fg">{event.title}</span>
        <span className="truncate text-fg-muted text-xs tabular-nums">
          {t(event.is_live ? "store-event-ends" : "store-event-starts", {
            date: formatDate(locale, at),
            when: formatRelativeTime(locale, at),
          })}
        </span>
      </span>
    </Link>
  );
}

/** On Discover: what runs now as a banner, and what comes next beside it. */
export function EventsSection({ events }: { events: StoreEvent[] }) {
  const t = useT();
  const live = events.find((event) => event.is_live);
  const others = events.filter((event) => event !== live).slice(0, EVENTS_BESIDE);
  if (!live && others.length === 0) return null;
  const list = others.length > 0 && (
    <section aria-labelledby="events-next" className="flex min-w-0 flex-col gap-2">
      <h2 id="events-next" className="font-semibold text-fg text-lg">
        {t("store-events-next")}
      </h2>
      <ul className={cx("grid flex-1 gap-2", !live && "lg:grid-cols-3")}>
        {others.map((event) => (
          <li key={event.id}>
            <EventLine event={event} />
          </li>
        ))}
      </ul>
    </section>
  );
  if (!live) return list;
  return (
    <div className={cx("grid gap-6", list && "xl:grid-cols-[minmax(0,1fr)_20rem]")}>
      <EventBanner event={live} />
      {list}
    </div>
  );
}

/** The tab with every sale and fest: the ones that run, then the announced ones. */
export function EventsPage() {
  const t = useT();
  const menu = useBrowseMenu();
  if (menu.isPending) {
    return (
      <div className="flex flex-col gap-6" aria-busy="true">
        <Skeleton className="h-64 rounded-lg" />
        <div className="grid gap-3 md:grid-cols-2">
          {Array.from({ length: SKELETON_EVENTS }, (_, index) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
            <Skeleton key={index} className="h-16" />
          ))}
        </div>
      </div>
    );
  }
  if (menu.isLoadingError) {
    return <QueryError error={menu.error} onRetry={() => void menu.refetch()} />;
  }
  const live = menu.data.events.filter((event) => event.is_live);
  const announced = menu.data.events.filter((event) => !event.is_live);
  if (menu.data.events.length === 0) {
    return (
      <EmptyState
        className="mt-16"
        icon={Tent}
        title={t("store-events-empty-title")}
        description={t("store-events-empty-description")}
        action={
          <Button
            variant="secondary"
            icon={RefreshCw}
            isLoading={menu.isFetching}
            onClick={() => void menu.refetch()}
          >
            {t("action-refresh")}
          </Button>
        }
      />
    );
  }
  return (
    <div className="flex flex-col gap-8">
      {live.map((event) => (
        <EventBanner key={event.id} event={event} />
      ))}
      {announced.length > 0 && (
        <section aria-labelledby="events-announced" className="flex flex-col gap-3">
          <h2 id="events-announced" className="font-semibold text-fg text-lg">
            {t("store-events-announced")}
          </h2>
          <ul className="grid gap-3 md:grid-cols-2 xl:grid-cols-3">
            {announced.map((event) => (
              <li key={event.id}>
                <EventLine event={event} />
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}
