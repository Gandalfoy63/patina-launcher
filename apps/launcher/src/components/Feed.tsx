import type { Activity } from "@patina/bindings/Activity";
import type { FeedPage } from "@patina/bindings/FeedPage";
import type { GameSummary } from "@patina/bindings/GameSummary";
import type { PersonRef } from "@patina/bindings/PersonRef";
import type { PresenceGame } from "@patina/bindings/PresenceGame";
import type { Reaction } from "@patina/bindings/Reaction";
import type { Visibility } from "@patina/bindings/Visibility";
import {
  Button,
  cx,
  EmptyState,
  glideList,
  IconButton,
  Select,
  Skeleton,
  Textarea,
} from "@patina/ui";
import {
  type InfiniteData,
  useInfiniteQuery,
  useMutation,
  useQueryClient,
} from "@tanstack/react-query";
import {
  ChevronDown,
  Laugh,
  type LucideIcon,
  MessageSquare,
  Newspaper,
  Send,
  Sparkles,
  ThumbsUp,
  Trash2,
  Trophy,
} from "lucide-react";
import { type ReactNode, useId, useRef, useState } from "react";
import { type Translate, useI18n } from "../i18n/I18nProvider";
import { formatPlaytime, formatRelativeTime } from "../lib/format";
import { api } from "../lib/ipc";
import { keys, useGames } from "../lib/queries";
import { InstallButton } from "../screens/Requests";
import { CommentThread, PersonLink } from "./CommentThread";
import { describeError, QueryError } from "./ErrorMessage";
import { Invites } from "./Invites";
import { useChangeMotion } from "./useChangeMotion";
import "./social.css";

const SKELETON_ROWS = 4;
const REACTIONS: { reaction: Reaction; icon: LucideIcon }[] = [
  { reaction: "like", icon: ThumbsUp },
  { reaction: "gg", icon: Trophy },
  { reaction: "wow", icon: Sparkles },
  { reaction: "laugh", icon: Laugh },
];
/** Played entries closer than this, by one person, show as one evening. */
const EVENING_SECONDS = 6 * 60 * 60;
/** Games offered as a post's tag: the most recently played. */
const TAGGABLE_GAMES = 30;
const MAX_POST_CHARACTERS = 2000;

/** One person's played entries of the same evening, newest first, or any other entry alone. */
type FeedEntry = [Activity, ...Activity[]];

/** Joins one person's played entries of the same evening, as the spec's grouping asks. */
function groupFeed(activities: Activity[]): FeedEntry[] {
  const entries: FeedEntry[] = [];
  for (const activity of activities) {
    const previous = entries.at(-1);
    const last = previous?.at(-1);
    const isSameEvening =
      activity.kind.kind === "played" &&
      activity.author &&
      last?.kind.kind === "played" &&
      last.author?.id === activity.author.id &&
      last.created_at - activity.created_at < EVENING_SECONDS;
    if (previous && isSameEvening) previous.push(activity);
    else entries.push([activity]);
  }
  return entries;
}

/**
 * A React key per entry that lasts while it grows at either end, so its card
 * keeps its open comments and never leaves and arrives again. An entry takes
 * the key any of its activities had before.
 */
function useEntryKeys(entries: FeedEntry[]): number[] {
  const known = useRef(new Map<number, number>());
  const lastKey = useRef(0);
  const taken = new Set<number>();
  return entries.map((entry) => {
    let key = entry
      .map(({ id }) => known.current.get(id))
      .find((old) => old !== undefined && !taken.has(old));
    if (key === undefined) {
      lastKey.current += 1;
      key = lastKey.current;
    }
    taken.add(key);
    for (const { id } of entry) known.current.set(id, key);
    return key;
  });
}

function names(locale: string, people: PersonRef[]): string {
  return new Intl.ListFormat(locale, { type: "conjunction" }).format(
    people.map((person) => person.display_name),
  );
}

export function headline(t: Translate, locale: string, activity: Activity): ReactNode {
  const kind = activity.kind;
  const author = activity.author;
  switch (kind.kind) {
    case "played":
      return t("feed-played", {
        name: author?.display_name ?? "",
        title: kind.game.title,
        duration: formatPlaytime(locale, kind.minutes),
      });
    case "played_together":
      return t("feed-played-together", {
        names: names(locale, kind.people),
        title: kind.game.title,
        duration: formatPlaytime(locale, kind.minutes),
      });
    case "new_game":
      return t("feed-new-game", { title: kind.title });
    case "request_fulfilled":
      return t("feed-request-fulfilled", {
        name: author?.display_name ?? "",
        title: kind.title,
      });
    case "post":
      return author ? <PersonLink person={author} /> : null;
  }
}

function ActivityBody({ activity }: { activity: Activity }) {
  const { t } = useI18n();
  const kind = activity.kind;
  if (kind.kind === "post") {
    return (
      <div className="flex flex-col gap-2">
        <p className="whitespace-pre-line text-fg">{kind.body}</p>
        {kind.game && <p className="text-fg-muted text-sm">{kind.game.title}</p>}
        {kind.visibility === "friends" && (
          <p className="text-fg-subtle text-sm">{t("feed-friends-only")}</p>
        )}
      </div>
    );
  }
  if (kind.kind === "new_game" || kind.kind === "request_fulfilled") {
    return (
      <div className="flex flex-wrap items-center gap-3">
        <InstallButton depotGameId={kind.depot_game_id} />
      </div>
    );
  }
  return null;
}

function Reactions({ activity }: { activity: Activity }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const react = useMutation({
    mutationFn: ({ reaction, isOn }: { reaction: Reaction; isOn: boolean }) =>
      api.reactToActivity(activity.id, { reaction, is_on: isOn }),
    onSettled: () => client.invalidateQueries({ queryKey: keys.feed }),
  });
  // Shown as pressed at once; a failure puts it back beside its error.
  const sent = react.isPending ? react.variables : null;
  return (
    <div className="flex flex-wrap items-center gap-1">
      {REACTIONS.map(({ reaction, icon }) => {
        const stored = activity.reactions.find((item) => item.reaction === reaction);
        const wasMine = stored?.is_mine ?? false;
        const isMine = sent?.reaction === reaction ? sent.isOn : wasMine;
        return (
          <ReactionButton
            key={reaction}
            icon={icon}
            label={t(`feed-reaction-${reaction}`)}
            isMine={isMine}
            count={(stored?.count ?? 0) + Number(isMine) - Number(wasMine)}
            disabled={react.isPending}
            onToggle={() => react.mutate({ reaction, isOn: !isMine })}
          />
        );
      })}
      {react.isError && (
        <span role="alert" className="reveal-in text-danger text-sm">
          {describeError(t, react.error)}
        </span>
      )}
    </div>
  );
}

function ReactionButton({
  icon: Icon,
  label,
  isMine,
  count,
  disabled,
  onToggle,
}: {
  icon: LucideIcon;
  label: string;
  isMine: boolean;
  count: number;
  disabled: boolean;
  onToggle: () => void;
}) {
  const iconRef = useChangeMotion<SVGSVGElement>(isMine, "pop");
  const countRef = useChangeMotion<HTMLSpanElement>(count, "count");
  return (
    <button
      type="button"
      aria-pressed={isMine}
      aria-label={label}
      title={label}
      disabled={disabled}
      onClick={onToggle}
      className={cx(
        "flex h-8 items-center gap-1 rounded-md px-2 text-sm outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus",
        "transition-[color,background-color,scale] duration-(--duration-fast) ease-standard active:scale-[0.94]",
        isMine ? "bg-surface-raised text-accent" : "text-fg-muted",
      )}
    >
      <Icon ref={iconRef} aria-hidden size={16} />
      {count > 0 && (
        <span ref={countRef} className="inline-block tabular-nums">
          {count}
        </span>
      )}
    </button>
  );
}

function Comments({ activityId }: { activityId: number }) {
  return (
    <CommentThread
      source={{
        queryKey: keys.comments(activityId),
        invalidateKey: ["feed"],
        load: () => api.getComments(activityId),
        add: (body) => api.addComment(activityId, body),
        remove: (commentId) => api.deleteComment(commentId),
      }}
    />
  );
}

function ActivityCard({
  activity,
  onToggleComments,
}: {
  activity: Activity;
  onToggleComments?: (isOpen: boolean) => void;
}) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const [isOpen, setIsOpen] = useState(false);
  const remove = useMutation({
    mutationFn: () => api.removeActivity(activity.id),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.feed }),
  });
  const commentsRef = useChangeMotion<HTMLSpanElement>(activity.comment_count, "count");
  return (
    <article className="flex flex-col gap-3">
      <header className="flex items-start gap-3">
        <div className="min-w-0 flex-1">
          <p className="text-fg">{headline(t, locale, activity)}</p>
          <p className="text-fg-subtle text-sm">
            {formatRelativeTime(locale, activity.created_at)}
          </p>
        </div>
        {activity.can_remove && (
          <IconButton
            icon={Trash2}
            label={t("feed-remove")}
            size="sm"
            onClick={() => remove.mutate()}
            disabled={remove.isPending}
          />
        )}
      </header>
      <ActivityBody activity={activity} />
      <div className="flex flex-wrap items-center gap-2">
        <Reactions activity={activity} />
        <Button
          variant="ghost"
          size="sm"
          icon={MessageSquare}
          aria-expanded={isOpen}
          onClick={() => {
            setIsOpen(!isOpen);
            onToggleComments?.(!isOpen);
          }}
        >
          <span ref={commentsRef} className="inline-block">
            {t("feed-comments", { count: activity.comment_count })}
          </span>
        </Button>
      </div>
      {remove.isError && (
        <p role="alert" className="reveal-in text-danger text-sm">
          {describeError(t, remove.error)}
        </p>
      )}
      {isOpen && (
        <div className="reveal-in">
          <Comments activityId={activity.id} />
        </div>
      )}
    </article>
  );
}

/**
 * A card of the feed. Loading more or a new session can turn one entry into an
 * evening while it is on screen, so both are this component and the entries
 * stay in the same place inside it.
 */
function FeedCard({ activities }: { activities: FeedEntry }) {
  const { locale, t } = useI18n();
  // Open comments keep an entry in sight when others join it.
  const [isOpen, setIsOpen] = useState(false);
  const [wasExpanded, setWasExpanded] = useState(false);
  const [newest] = activities;
  const isEvening = activities.length > 1;
  const minutes = activities.reduce(
    (total, activity) => total + (activity.kind.kind === "played" ? activity.kind.minutes : 0),
    0,
  );
  return (
    <div
      // A lone entry is an article itself. A role, because another element would start the card over.
      role={isEvening ? "article" : undefined}
      className="flex flex-col gap-3 rounded-lg border border-border bg-surface p-4"
    >
      {isEvening && (
        <header className="flex items-start gap-3">
          <div className="min-w-0 flex-1">
            <p className="text-fg">
              {t("feed-evening", {
                name: newest.author?.display_name ?? "",
                count: activities.length,
                duration: formatPlaytime(locale, minutes),
              })}
            </p>
            <p className="text-fg-subtle text-sm">
              {formatRelativeTime(locale, newest.created_at)}
            </p>
          </div>
          <Button
            variant="ghost"
            size="sm"
            icon={ChevronDown}
            className="social-disclosure"
            aria-expanded={isOpen}
            onClick={() => {
              setIsOpen(!isOpen);
              setWasExpanded(true);
            }}
          >
            {isOpen ? t("feed-collapse") : t("feed-expand")}
          </Button>
        </header>
      )}
      {(isOpen || !isEvening) && (
        <div
          ref={glideList}
          className={cx(
            "flex flex-col gap-4",
            isEvening && "border-border border-l-2 pl-4",
            isEvening && wasExpanded && "reveal-in",
          )}
        >
          {activities.map((activity) => (
            <ActivityCard
              key={activity.id}
              activity={activity}
              onToggleComments={isEvening ? undefined : setIsOpen}
            />
          ))}
        </div>
      )}
    </div>
  );
}

export function toPresenceGame(game: GameSummary): PresenceGame {
  return { game_key: game.game_key, title: game.title, platform: game.platform };
}

/** The most recently played games, to tag a post or a message with. */
export function useRecentGames(): GameSummary[] {
  const games = useGames();
  return (games.data ?? [])
    .filter((game) => game.last_played !== null)
    .sort((first, second) => (second.last_played ?? 0) - (first.last_played ?? 0))
    .slice(0, TAGGABLE_GAMES);
}

function Composer() {
  const { t } = useI18n();
  const client = useQueryClient();
  const bodyId = useId();
  const recent = useRecentGames();
  const [body, setBody] = useState("");
  const [gameId, setGameId] = useState("");
  const [visibility, setVisibility] = useState<Visibility>("friends");
  const tagged = recent.find((game) => game.id === gameId);
  const post = useMutation({
    mutationFn: () =>
      api.createPost({
        body,
        game: tagged ? toPresenceGame(tagged) : null,
        visibility,
      }),
    onSuccess: () => {
      setBody("");
      setGameId("");
      return client.invalidateQueries({ queryKey: keys.feed });
    },
  });
  return (
    <form
      className="flex flex-col gap-3 rounded-lg border border-border bg-surface p-4"
      onSubmit={(event) => {
        event.preventDefault();
        if (body.trim()) post.mutate();
      }}
    >
      <label htmlFor={bodyId} className="font-semibold">
        {t("feed-post-label")}
      </label>
      <Textarea
        id={bodyId}
        value={body}
        maxLength={MAX_POST_CHARACTERS}
        placeholder={t("feed-post-placeholder")}
        onChange={(event) => setBody(event.target.value)}
      />
      <div className="flex flex-wrap items-center gap-3">
        <Select
          aria-label={t("feed-tag-game")}
          value={gameId}
          onChange={setGameId}
          options={[
            { value: "", label: t("feed-no-game") },
            ...recent.map((game) => ({ value: game.id, label: game.title })),
          ]}
        />
        <Select
          aria-label={t("feed-audience")}
          value={visibility}
          onChange={(value) => setVisibility(value as Visibility)}
          options={[
            { value: "friends", label: t("privacy-visibility-friends") },
            { value: "community", label: t("privacy-visibility-community") },
          ]}
        />
        <Button
          type="submit"
          icon={Send}
          className="ml-auto"
          isLoading={post.isPending}
          disabled={!body.trim()}
        >
          {t("feed-post")}
        </Button>
      </div>
      {post.isError && (
        <p role="alert" className="reveal-in text-danger">
          {describeError(t, post.error)}
        </p>
      )}
    </form>
  );
}

/** The Depot's activity feed, with a composer on top. */
export function ActivityFeed() {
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
  const entries = groupFeed(feed.data?.pages.flatMap((page) => page.items) ?? []);
  const entryKeys = useEntryKeys(entries);
  return (
    <div ref={glideList} className="flex flex-col gap-4">
      <Invites />
      <Composer />
      {feed.isPending && (
        <div className="flex flex-col gap-3" aria-busy="true">
          {Array.from({ length: SKELETON_ROWS }, (_, index) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
            <Skeleton key={index} className="h-24" />
          ))}
        </div>
      )}
      {feed.isLoadingError && <QueryError error={feed.error} onRetry={() => void feed.refetch()} />}
      {feed.data !== undefined && entries.length === 0 && (
        <EmptyState
          icon={Newspaper}
          title={t("feed-empty-title")}
          description={t("feed-empty-description")}
        />
      )}
      {entries.map((entry, index) => (
        <FeedCard key={entryKeys[index]} activities={entry} />
      ))}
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
    </div>
  );
}
