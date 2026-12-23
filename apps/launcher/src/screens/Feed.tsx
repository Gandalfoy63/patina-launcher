import type { Activity } from "@patina/bindings/Activity";
import type { FeedPage } from "@patina/bindings/FeedPage";
import type { Person } from "@patina/bindings/Person";
import type { Platform } from "@patina/bindings/Platform";
import { Button, EmptyState, glideList, Skeleton } from "@patina/ui";
import { type InfiniteData, useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { Newspaper } from "lucide-react";
import { Link } from "react-router";
import { Avatar } from "../components/Avatar";
import { PlatformIcon } from "../components/BrandIcon";
import { describeError, QueryError } from "../components/ErrorMessage";
import { FriendActions, PresenceDot, presenceText } from "../components/People";
import { useI18n } from "../i18n/I18nProvider";
import { formatRelativeTime } from "../lib/format";
import { api } from "../lib/ipc";
import { platformLabel } from "../lib/labels";
import { keys, usePeople } from "../lib/queries";
import { InstallButton } from "./Requests";
import "../components/social.css";

const SKELETON_ROWS = 4;

/** The games that arrived on the Depot, newest first, with everyone on it at the side. */
export function Feed() {
  const { t } = useI18n();
  return (
    <div className="mx-auto flex max-w-6xl flex-col gap-8 p-8">
      <div>
        <h1 className="font-semibold text-2xl text-fg">{t("feed-title")}</h1>
        <p className="text-fg-muted">{t("feed-description")}</p>
      </div>
      <div className="flex flex-col gap-8 lg:flex-row lg:items-start">
        <Arrivals />
        <Everyone />
      </div>
    </div>
  );
}

function Arrivals() {
  const { t } = useI18n();
  const feed = useInfiniteQuery<
    FeedPage,
    Error,
    InfiniteData<FeedPage>,
    typeof keys.feed,
    FeedPage["next_before"]
  >({
    queryKey: keys.feed,
    queryFn: ({ pageParam }) => api.getFeed(pageParam),
    initialPageParam: null,
    getNextPageParam: (page) => page.next_before ?? undefined,
  });
  const arrivals = feed.data?.pages.flatMap((page) => page.items) ?? [];
  return (
    <section aria-label={t("feed-title")} className="flex min-w-0 flex-1 flex-col gap-4">
      {feed.isPending && (
        <div className="flex flex-col gap-3" aria-busy="true">
          {Array.from({ length: SKELETON_ROWS }, (_, index) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
            <Skeleton key={index} className="h-40" />
          ))}
        </div>
      )}
      {feed.isLoadingError && <QueryError error={feed.error} onRetry={() => void feed.refetch()} />}
      {feed.data !== undefined && arrivals.length === 0 && (
        <EmptyState
          icon={Newspaper}
          title={t("feed-empty-title")}
          description={t("feed-empty-description")}
        />
      )}
      {arrivals.length > 0 && (
        <ul ref={glideList} className="list-in flex flex-col gap-3">
          {arrivals.map((activity) => (
            <Arrival key={activity.id} activity={activity} />
          ))}
        </ul>
      )}
      {feed.hasNextPage && (
        <Button
          variant="secondary"
          className="self-center"
          isLoading={feed.isFetchingNextPage}
          onClick={() => void feed.fetchNextPage()}
        >
          {t("feed-load-more")}
        </Button>
      )}
      {feed.isFetchNextPageError && (
        <p role="alert" className="reveal-in text-danger">
          {describeError(t, feed.error)}
        </p>
      )}
    </section>
  );
}

function Arrival({ activity }: { activity: Activity }) {
  const { locale, t } = useI18n();
  const kind = activity.kind;
  // An older Depot sends the other entries too.
  if (kind.kind !== "new_game") return null;
  return (
    <li className="flex gap-5 rounded-lg border border-border bg-surface p-4">
      <DepotCover depotGameId={kind.depot_game_id} />
      <div className="flex min-w-0 flex-1 flex-col items-start gap-1">
        <p className="text-fg-subtle text-sm">
          {t("feed-added", { when: formatRelativeTime(locale, activity.created_at) })}
        </p>
        <h2 className="line-clamp-2 font-semibold text-fg text-lg">{kind.title}</h2>
        <p className="flex items-center gap-2 text-fg-muted text-sm">
          <PlatformIcon platform={kind.platform as Platform} />
          {platformLabel(t, kind.platform as Platform)}
        </p>
        <div className="mt-auto pt-3">
          <InstallButton depotGameId={kind.depot_game_id} />
        </div>
      </div>
    </li>
  );
}

/** The cover the Depot found, or a plain tile: the title stands beside it. */
function DepotCover({ depotGameId }: { depotGameId: string }) {
  const cover = useQuery({
    queryKey: keys.depotCover(depotGameId),
    queryFn: () => api.getDepotCover(depotGameId),
    staleTime: Number.POSITIVE_INFINITY,
  });
  return (
    <div className="aspect-[2/3] w-24 shrink-0 overflow-hidden rounded-md border border-border bg-surface-raised">
      {cover.data && (
        <img src={cover.data} alt="" draggable={false} className="fade-in size-full object-cover" />
      )}
    </div>
  );
}

/** Everyone on the Depot. This is where friends are added. */
function Everyone() {
  const { t } = useI18n();
  const people = usePeople();
  const data = people.data;
  const everyone = data ? [...data.incoming, ...data.community, ...data.outgoing] : [];
  return (
    <aside
      aria-labelledby="everyone-heading"
      className="flex w-full shrink-0 flex-col gap-3 rounded-lg border border-border bg-surface p-4 lg:sticky lg:top-8 lg:w-80"
    >
      <h2 id="everyone-heading" className="font-semibold text-fg">
        {t("feed-everyone")}
      </h2>
      {people.isPending && <Skeleton className="h-48" />}
      {people.isLoadingError && (
        <QueryError error={people.error} onRetry={() => void people.refetch()} />
      )}
      {data && everyone.length + data.friends.length === 0 && (
        <p className="fade-in text-fg-muted text-sm">{t("feed-everyone-empty")}</p>
      )}
      {data && (
        <ul ref={glideList} className="flex flex-col gap-1">
          {[...everyone, ...data.friends].map((person) => (
            <SidePerson key={person.id} person={person} />
          ))}
        </ul>
      )}
    </aside>
  );
}

function SidePerson({ person }: { person: Person }) {
  const { t } = useI18n();
  return (
    <li className="flex flex-col gap-2 rounded-md px-2 py-2">
      <Link
        to={`/people/${person.id}`}
        className="flex min-w-0 items-center gap-3 rounded-md outline-none hover:underline focus-visible:ring-2 focus-visible:ring-focus"
      >
        <Avatar person={person} />
        <span className="min-w-0 flex-1">
          <span className="block truncate font-semibold text-fg">{person.display_name}</span>
          <span className="flex items-center gap-2 text-fg-muted text-sm">
            <PresenceDot presence={person.presence} />
            <span className="truncate">{presenceText(t, person.presence)}</span>
          </span>
        </span>
        {person.friendship === "friends" && (
          <span className="shrink-0 text-fg-subtle text-sm">{t("feed-is-friend")}</span>
        )}
      </Link>
      {person.friendship !== "friends" && <FriendActions person={person} />}
    </li>
  );
}
