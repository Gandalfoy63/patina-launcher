import type { Activity } from "@patina/bindings/Activity";
import type { Comment } from "@patina/bindings/Comment";
import type { FeedPage } from "@patina/bindings/FeedPage";
import type { GameSummary } from "@patina/bindings/GameSummary";
import type { PersonRef } from "@patina/bindings/PersonRef";
import type { PresenceGame } from "@patina/bindings/PresenceGame";
import type { Reaction } from "@patina/bindings/Reaction";
import type { Visibility } from "@patina/bindings/Visibility";
import { Button, cx, EmptyState, IconButton, Select, Skeleton, Textarea } from "@patina/ui";
import {
  type InfiniteData,
  useInfiniteQuery,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import {
  ChevronDown,
  ChevronUp,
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
import { type ReactNode, useId, useState } from "react";
import { Link } from "react-router";
import { type Translate, useI18n } from "../i18n/I18nProvider";
import { formatPlaytime, formatRelativeTime } from "../lib/format";
import { api } from "../lib/ipc";
import { keys, useGames } from "../lib/queries";
import { InstallButton } from "../screens/Requests";
import { describeError, QueryError } from "./ErrorMessage";
import { Invites } from "./Invites";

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
const MAX_COMMENT_CHARACTERS = 500;

type FeedEntry =
  | { type: "single"; activity: Activity }
  | { type: "evening"; author: PersonRef; activities: Activity[] };

/** Joins one person's played entries of the same evening, as the spec's grouping asks. */
export function groupFeed(activities: Activity[]): FeedEntry[] {
  const entries: FeedEntry[] = [];
  for (const activity of activities) {
    const previous = entries.at(-1);
    const author = activity.author;
    const isPlayed = activity.kind.kind === "played" && author;
    if (isPlayed && previous) {
      const last = previous.type === "single" ? previous.activity : previous.activities.at(-1);
      const isSameEvening =
        last?.kind.kind === "played" &&
        last.author?.id === author.id &&
        last.created_at - activity.created_at < EVENING_SECONDS;
      if (isSameEvening && previous.type === "single") {
        entries[entries.length - 1] = {
          type: "evening",
          author,
          activities: [previous.activity, activity],
        };
        continue;
      }
      if (isSameEvening && previous.type === "evening") {
        previous.activities.push(activity);
        continue;
      }
    }
    entries.push({ type: "single", activity });
  }
  return entries;
}

function PersonLink({ person }: { person: PersonRef }) {
  return (
    <Link
      to={`/people/${person.id}`}
      className="rounded-sm font-semibold text-fg outline-none hover:underline focus-visible:ring-2 focus-visible:ring-focus"
    >
      {person.display_name}
    </Link>
  );
}

function names(locale: string, people: PersonRef[]): string {
  return new Intl.ListFormat(locale, { type: "conjunction" }).format(
    people.map((person) => person.display_name),
  );
}

function headline(t: Translate, locale: string, activity: Activity): ReactNode {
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
  return (
    <div className="flex flex-wrap items-center gap-1">
      {REACTIONS.map(({ reaction, icon: Icon }) => {
        const count = activity.reactions.find((item) => item.reaction === reaction);
        const isMine = count?.is_mine ?? false;
        return (
          <button
            key={reaction}
            type="button"
            aria-pressed={isMine}
            aria-label={t(`feed-reaction-${reaction}`)}
            title={t(`feed-reaction-${reaction}`)}
            disabled={react.isPending}
            onClick={() => react.mutate({ reaction, isOn: !isMine })}
            className={cx(
              "flex h-8 items-center gap-1 rounded-md px-2 text-sm outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus",
              isMine ? "bg-surface-raised text-accent" : "text-fg-muted",
            )}
          >
            <Icon aria-hidden size={16} />
            {count && <span className="tabular-nums">{count.count}</span>}
          </button>
        );
      })}
      {react.isError && (
        <span role="alert" className="text-danger text-sm">
          {describeError(t, react.error)}
        </span>
      )}
    </div>
  );
}

function CommentRow({ comment }: { comment: Comment }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const remove = useMutation({
    mutationFn: () => api.deleteComment(comment.id),
    onSuccess: () => client.invalidateQueries({ queryKey: ["feed"] }),
  });
  return (
    <li className="flex items-start gap-3">
      <div className="min-w-0 flex-1">
        <p className="text-sm">
          <PersonLink person={comment.author} />{" "}
          <span className="text-fg-subtle">{formatRelativeTime(locale, comment.created_at)}</span>
        </p>
        <p className="whitespace-pre-line text-fg">{comment.body}</p>
        {remove.isError && (
          <p role="alert" className="text-danger text-sm">
            {describeError(t, remove.error)}
          </p>
        )}
      </div>
      {comment.can_delete && (
        <IconButton
          icon={Trash2}
          label={t("feed-delete-comment")}
          size="sm"
          onClick={() => remove.mutate()}
          disabled={remove.isPending}
        />
      )}
    </li>
  );
}

function Comments({ activityId }: { activityId: number }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const inputId = useId();
  const [draft, setDraft] = useState("");
  const comments = useQuery({
    queryKey: keys.comments(activityId),
    queryFn: () => api.getComments(activityId),
  });
  const add = useMutation({
    mutationFn: () => api.addComment(activityId, draft),
    onSuccess: () => {
      setDraft("");
      return client.invalidateQueries({ queryKey: ["feed"] });
    },
  });
  return (
    <div className="flex flex-col gap-3 border-border border-t pt-3">
      {comments.isPending && <Skeleton className="h-10" />}
      {comments.isError && (
        <QueryError error={comments.error} onRetry={() => void comments.refetch()} />
      )}
      {comments.data && comments.data.length === 0 && (
        <p className="text-fg-muted text-sm">{t("feed-no-comments")}</p>
      )}
      {comments.data && comments.data.length > 0 && (
        <ul className="flex flex-col gap-3">
          {comments.data.map((comment) => (
            <CommentRow key={comment.id} comment={comment} />
          ))}
        </ul>
      )}
      <form
        className="flex items-end gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          if (draft.trim()) add.mutate();
        }}
      >
        <label htmlFor={inputId} className="sr-only">
          {t("feed-comment")}
        </label>
        <Textarea
          id={inputId}
          rows={1}
          value={draft}
          maxLength={MAX_COMMENT_CHARACTERS}
          placeholder={t("feed-comment-placeholder")}
          onChange={(event) => setDraft(event.target.value)}
        />
        <Button
          type="submit"
          icon={Send}
          isLoading={add.isPending}
          disabled={!draft.trim()}
          variant="secondary"
        >
          {t("feed-send")}
        </Button>
      </form>
      {add.isError && (
        <p role="alert" className="text-danger text-sm">
          {describeError(t, add.error)}
        </p>
      )}
    </div>
  );
}

function ActivityCard({ activity, isNested = false }: { activity: Activity; isNested?: boolean }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const [isOpen, setIsOpen] = useState(false);
  const remove = useMutation({
    mutationFn: () => api.removeActivity(activity.id),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.feed }),
  });
  return (
    <article
      className={cx(
        "flex flex-col gap-3",
        !isNested && "rounded-lg border border-border bg-surface p-4",
      )}
    >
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
          onClick={() => setIsOpen(!isOpen)}
        >
          {t("feed-comments", { count: activity.comment_count })}
        </Button>
      </div>
      {remove.isError && (
        <p role="alert" className="text-danger text-sm">
          {describeError(t, remove.error)}
        </p>
      )}
      {isOpen && <Comments activityId={activity.id} />}
    </article>
  );
}

function EveningCard({ author, activities }: { author: PersonRef; activities: Activity[] }) {
  const { locale, t } = useI18n();
  const [isOpen, setIsOpen] = useState(false);
  const minutes = activities.reduce(
    (total, activity) => total + (activity.kind.kind === "played" ? activity.kind.minutes : 0),
    0,
  );
  return (
    <article className="flex flex-col gap-3 rounded-lg border border-border bg-surface p-4">
      <header className="flex items-start gap-3">
        <div className="min-w-0 flex-1">
          <p className="text-fg">
            {t("feed-evening", {
              name: author.display_name,
              count: activities.length,
              duration: formatPlaytime(locale, minutes),
            })}
          </p>
          <p className="text-fg-subtle text-sm">
            {formatRelativeTime(locale, activities[0]?.created_at ?? 0)}
          </p>
        </div>
        <Button
          variant="ghost"
          size="sm"
          icon={isOpen ? ChevronUp : ChevronDown}
          aria-expanded={isOpen}
          onClick={() => setIsOpen(!isOpen)}
        >
          {isOpen ? t("feed-collapse") : t("feed-expand")}
        </Button>
      </header>
      {isOpen && (
        <div className="flex flex-col gap-4 border-border border-l-2 pl-4">
          {activities.map((activity) => (
            <ActivityCard key={activity.id} activity={activity} isNested />
          ))}
        </div>
      )}
    </article>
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
        <p role="alert" className="text-danger">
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
  const activities = feed.data?.pages.flatMap((page) => page.items) ?? [];
  return (
    <div className="flex flex-col gap-4">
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
      {feed.isError && <QueryError error={feed.error} onRetry={() => void feed.refetch()} />}
      {feed.isSuccess && activities.length === 0 && (
        <EmptyState
          icon={Newspaper}
          title={t("feed-empty-title")}
          description={t("feed-empty-description")}
        />
      )}
      {groupFeed(activities).map((entry) =>
        entry.type === "single" ? (
          <ActivityCard key={entry.activity.id} activity={entry.activity} />
        ) : (
          <EveningCard
            key={entry.activities[0]?.id}
            author={entry.author}
            activities={entry.activities}
          />
        ),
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
        <p role="alert" className="text-danger">
          {describeError(t, feed.error)}
        </p>
      )}
    </div>
  );
}
