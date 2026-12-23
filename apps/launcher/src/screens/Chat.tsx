import type { ChatMessage } from "@patina/bindings/ChatMessage";
import type { ChatPage } from "@patina/bindings/ChatPage";
import type { Conversation } from "@patina/bindings/Conversation";
import type { GameSummary } from "@patina/bindings/GameSummary";
import type { NewChatMessage } from "@patina/bindings/NewChatMessage";
import type { PresenceGame } from "@patina/bindings/PresenceGame";
import {
  arriveList,
  Button,
  CountBadge,
  cx,
  EmptyState,
  IconButton,
  Select,
  SelectionMark,
  Skeleton,
  Textarea,
} from "@patina/ui";
import {
  type InfiniteData,
  useInfiniteQuery,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { Ban, Flag, MessageSquare, Send, ShieldCheck, Trash2 } from "lucide-react";
import { useEffect, useId, useState } from "react";
import { Link, NavLink, useParams } from "react-router";
import { PersonAvatar } from "../components/Avatar";
import { describeError, QueryError } from "../components/ErrorMessage";
import { useChangeMotion } from "../components/useChangeMotion";
import { useThreadMotion } from "../components/useThreadMotion";
import { useI18n } from "../i18n/I18nProvider";
import { formatDate, formatRelativeTime } from "../lib/format";
import { api } from "../lib/ipc";
import { keys, useChatStatus, useGames } from "../lib/queries";
import "../components/social.css";

const SKELETON_ROWS = 5;
const MAX_MESSAGE_CHARACTERS = 2000;

/** Games offered as a message's tag: the most recently played. */
const TAGGABLE_GAMES = 30;

function toPresenceGame(game: GameSummary): PresenceGame {
  return { game_key: game.game_key, title: game.title, platform: game.platform };
}

/** The most recently played games, to tag a message with. */
function useRecentGames(): GameSummary[] {
  const games = useGames();
  return (games.data ?? [])
    .filter((game) => game.last_played !== null)
    .sort((first, second) => (second.last_played ?? 0) - (first.last_played ?? 0))
    .slice(0, TAGGABLE_GAMES);
}

/** Direct messages with friends: conversations on the left, the open one on the right. */
export function Chat() {
  const { t } = useI18n();
  const { userId } = useParams();
  const openId = userId ? Number(userId) : null;
  const conversations = useQuery({ queryKey: keys.conversations, queryFn: api.getConversations });
  const open = conversations.data?.find((conversation) => conversation.person.id === openId);
  return (
    <div className="mx-auto flex h-full max-w-6xl gap-6 p-8">
      <aside aria-label={t("chat-conversations")} className="flex w-72 shrink-0 flex-col gap-3">
        <h1 className="font-semibold text-2xl text-fg">{t("chat-title")}</h1>
        <ChatLimitNotice />
        {conversations.isPending && (
          <div className="flex flex-col gap-2" aria-busy="true">
            {Array.from({ length: SKELETON_ROWS }, (_, index) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
              <Skeleton key={index} className="h-14" />
            ))}
          </div>
        )}
        {conversations.isLoadingError && (
          <QueryError error={conversations.error} onRetry={() => void conversations.refetch()} />
        )}
        {conversations.data && conversations.data.length === 0 && (
          <p className="text-fg-muted">{t("chat-no-friends")}</p>
        )}
        {conversations.data && conversations.data.length > 0 && (
          <ul
            ref={arriveList}
            data-selection-track
            className="relative isolate flex flex-col gap-1 overflow-y-auto"
          >
            {conversations.data.map((conversation) => (
              <ConversationLink key={conversation.person.id} conversation={conversation} />
            ))}
          </ul>
        )}
      </aside>
      <section className="flex min-w-0 flex-1 flex-col rounded-lg border border-border bg-surface">
        {open ? (
          <Thread key={open.person.id} conversation={open} />
        ) : openId && !conversations.data ? (
          // Nobody knows yet whether the person is there. A failure shows beside the list.
          conversations.isPending && (
            <>
              <div className="border-border border-b px-4 py-3">
                <Skeleton className="my-1 h-6 w-40" />
              </div>
              <div className="flex min-h-0 flex-1 flex-col p-4">
                <ThreadSkeleton />
              </div>
            </>
          )
        ) : (
          <EmptyState
            className="m-auto"
            icon={MessageSquare}
            title={openId ? t("chat-missing") : t("chat-pick")}
            description={openId ? undefined : t("chat-pick-description")}
          />
        )}
      </section>
    </div>
  );
}

function ChatLimitNotice() {
  const { locale, t } = useI18n();
  const status = useChatStatus(true);
  const limit = status.data?.limit;
  if (!limit) return null;
  const text =
    limit === "key_disabled"
      ? t("chat-key-disabled")
      : t("chat-muted", { date: formatDate(locale, status.data?.muted_until ?? 0) });
  return (
    <p
      role="status"
      className="reveal-in flex items-start gap-2 rounded-md bg-surface-raised p-3 text-sm"
    >
      <ShieldCheck aria-hidden size={16} className="mt-0.5 shrink-0 text-warning" />
      {text}
    </p>
  );
}

function ConversationLink({ conversation }: { conversation: Conversation }) {
  const { locale, t } = useI18n();
  const last = conversation.last_message;
  const preview = last ? (last.is_deleted ? t("chat-deleted") : last.body) : t("chat-say-hello");
  const previewRef = useChangeMotion<HTMLParagraphElement>(preview, "fade");
  return (
    <li>
      <NavLink
        to={`/chat/${conversation.person.id}`}
        className={({ isActive }) =>
          cx(
            "relative flex items-center gap-3 rounded-md px-3 py-2 outline-none focus-visible:ring-2 focus-visible:ring-focus",
            !isActive && "hover:bg-surface-hover",
          )
        }
      >
        {({ isActive }) => (
          <>
            {isActive && <SelectionMark />}
            <PersonAvatar
              personId={conversation.person.id}
              name={conversation.person.display_name}
            />
            <div className="min-w-0 flex-1">
              <p className="flex items-center gap-2">
                <span className="truncate font-semibold text-fg">
                  {conversation.person.display_name}
                </span>
                {last && (
                  <span className="ml-auto shrink-0 text-fg-subtle text-xs">
                    {formatRelativeTime(locale, last.created_at)}
                  </span>
                )}
              </p>
              <p ref={previewRef} className="truncate text-fg-muted text-sm">
                {preview}
              </p>
            </div>
            <UnreadCount count={conversation.unread} />
          </>
        )}
      </NavLink>
    </li>
  );
}

/** How many messages wait, in a conversation's row. */
function UnreadCount({ count }: { count: number }) {
  const { t } = useI18n();
  return (
    <CountBadge
      count={count}
      label={t("nav-unread", { count })}
      className="rounded-sm bg-accent px-1.5 text-on-accent text-xs tabular-nums"
    />
  );
}

function Message({ message, isMine }: { message: ChatMessage; isMine: boolean }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const games = useGames();
  const [isReported, setIsReported] = useState(false);
  const remove = useMutation({
    mutationFn: () => api.deleteChatMessage(message.id),
    onSuccess: () => client.invalidateQueries({ queryKey: ["chat"] }),
  });
  const report = useMutation({
    mutationFn: () => api.reportChatMessage(message.id),
    onSuccess: () => setIsReported(true),
  });
  const libraryGame = message.game
    ? games.data?.find((game) => game.game_key === message.game?.game_key)
    : undefined;
  const error = remove.error ?? report.error;
  const bodyRef = useChangeMotion<HTMLDivElement>(message.is_deleted, "fade");
  return (
    <li
      data-message-id={message.id}
      data-mine={isMine || undefined}
      className={cx("group flex flex-col gap-1", isMine ? "items-end" : "items-start")}
    >
      <div
        ref={bodyRef}
        className={cx(
          "max-w-[75%] rounded-lg px-3 py-2",
          isMine ? "bg-surface-raised" : "border border-border",
        )}
      >
        {message.is_deleted ? (
          <p className="text-fg-subtle italic">{t("chat-deleted")}</p>
        ) : (
          <p className="whitespace-pre-line break-words text-fg">{message.body}</p>
        )}
        {message.game &&
          (libraryGame ? (
            <Link
              to={`/game/${libraryGame.id}`}
              className="mt-1 block rounded-sm text-accent text-sm outline-none hover:underline focus-visible:ring-2 focus-visible:ring-focus"
            >
              {message.game.title}
            </Link>
          ) : (
            <p className="mt-1 text-fg-muted text-sm">{message.game.title}</p>
          ))}
      </div>
      <div className="flex items-center gap-1 text-fg-subtle text-xs">
        <span>{formatRelativeTime(locale, message.created_at)}</span>
        {!message.is_deleted && isMine && (
          <IconButton
            icon={Trash2}
            label={t("chat-delete")}
            size="sm"
            disabled={remove.isPending}
            onClick={() => remove.mutate()}
          />
        )}
        {!message.is_deleted && !isMine && !isReported && (
          <IconButton
            icon={Flag}
            label={t("chat-report")}
            size="sm"
            disabled={report.isPending}
            onClick={() => report.mutate()}
          />
        )}
        {isReported && (
          <span role="status" className="reveal-in">
            {t("chat-reported")}
          </span>
        )}
      </div>
      {error && (
        <p role="alert" className="reveal-in text-danger text-sm">
          {describeError(t, error)}
        </p>
      )}
    </li>
  );
}

/** Bubbles where the last messages will be, so the thread arrives in place. */
function ThreadSkeleton() {
  return (
    <div className="mt-auto flex flex-col gap-3" aria-busy="true">
      <Skeleton className="h-10 w-1/2" />
      <Skeleton className="h-16 w-3/5" />
      <Skeleton className="h-10 w-2/5 self-end" />
    </div>
  );
}

function Thread({ conversation }: { conversation: Conversation }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const person = conversation.person;
  const thread = useInfiniteQuery<
    ChatPage,
    Error,
    InfiniteData<ChatPage>,
    ReturnType<typeof keys.conversation>,
    number | null
  >({
    queryKey: keys.conversation(person.id),
    queryFn: ({ pageParam }) => api.getConversation(person.id, pageParam),
    initialPageParam: null,
    getNextPageParam: (page) => page.next_before ?? undefined,
  });
  const markRead = useMutation({
    mutationFn: () => api.markConversationRead(person.id),
    onSuccess: () => client.invalidateQueries({ queryKey: ["chat"] }),
  });
  const block = useMutation({
    mutationFn: (isBlocked: boolean) => api.setChatBlocked(person.id, isBlocked),
    onSuccess: () => client.invalidateQueries({ queryKey: ["chat"] }),
  });
  const messages = [...(thread.data?.pages ?? [])].reverse().flatMap((page) => page.messages);
  const { boxRef, listRef } = useThreadMotion(
    thread.data !== undefined,
    messages[0]?.id,
    messages.at(-1)?.id,
  );
  const { mutate: markAsRead } = markRead;

  useEffect(() => {
    if (conversation.unread > 0 && document.hasFocus()) markAsRead();
  }, [conversation.unread, markAsRead]);

  return (
    <>
      <header className="fade-in flex items-center gap-3 border-border border-b px-4 py-3">
        <Link
          to={`/people/${person.id}`}
          className="rounded-sm font-semibold text-fg text-lg outline-none hover:underline focus-visible:ring-2 focus-visible:ring-focus"
        >
          {person.display_name}
        </Link>
        <Button
          variant="ghost"
          size="sm"
          icon={Ban}
          className="ml-auto"
          isLoading={block.isPending}
          onClick={() => block.mutate(!conversation.is_blocked)}
        >
          {conversation.is_blocked ? t("chat-unblock") : t("chat-block")}
        </Button>
      </header>
      <div
        ref={boxRef}
        className="relative flex min-h-0 flex-1 flex-col overflow-y-auto p-4 [overflow-anchor:none]"
      >
        {thread.hasNextPage && (
          <Button
            variant="secondary"
            size="sm"
            className="self-center"
            isLoading={thread.isFetchingNextPage}
            onClick={() => void thread.fetchNextPage()}
          >
            {t("chat-older")}
          </Button>
        )}
        {thread.isPending && <ThreadSkeleton />}
        {thread.isLoadingError && (
          <QueryError error={thread.error} onRetry={() => void thread.refetch()} />
        )}
        {thread.data !== undefined && messages.length === 0 && (
          <p className="fade-in m-auto text-fg-muted">
            {t("chat-empty", { name: person.display_name })}
          </p>
        )}
        {thread.data && (
          <ol
            ref={listRef}
            className="fade-in relative mt-auto flex flex-col gap-3"
            aria-label={t("chat-messages")}
          >
            {messages.map((message) => (
              <Message
                key={message.id}
                message={message}
                isMine={message.from_user_id !== person.id}
              />
            ))}
          </ol>
        )}
      </div>
      {(markRead.isError || block.isError) && (
        <p role="alert" className="reveal-in px-4 text-danger">
          {describeError(t, markRead.error ?? block.error)}
        </p>
      )}
      {conversation.can_send ? (
        <Composer
          onSend={async (message) => {
            await api.sendChatMessage(person.id, message);
            await client.invalidateQueries({ queryKey: ["chat"] });
          }}
        />
      ) : (
        <p className="fade-in border-border border-t p-4 text-fg-muted">
          {conversation.is_blocked ? t("chat-you-blocked") : t("chat-cannot-send")}
        </p>
      )}
    </>
  );
}

/** The message box of a conversation or a group; `onSend` posts and refreshes. */
function Composer({ onSend }: { onSend: (message: NewChatMessage) => Promise<void> }) {
  const { t } = useI18n();
  const bodyId = useId();
  const recent = useRecentGames();
  const isLimited = Boolean(useChatStatus(true).data?.limit);
  const [body, setBody] = useState("");
  const [gameId, setGameId] = useState("");
  const tagged = recent.find((game) => game.id === gameId);
  const send = useMutation({
    mutationFn: () => onSend({ body, game: tagged ? toPresenceGame(tagged) : null }),
    onSuccess: () => {
      setBody("");
      setGameId("");
    },
  });
  const canSend = body.trim() !== "" && !isLimited && !send.isPending;
  return (
    <form
      className="flex flex-col gap-2 border-border border-t p-4"
      onSubmit={(event) => {
        event.preventDefault();
        if (canSend) send.mutate();
      }}
    >
      <label htmlFor={bodyId} className="sr-only">
        {t("chat-message")}
      </label>
      <Textarea
        id={bodyId}
        rows={2}
        value={body}
        maxLength={MAX_MESSAGE_CHARACTERS}
        disabled={isLimited}
        placeholder={t("chat-placeholder")}
        onChange={(event) => setBody(event.target.value)}
        onKeyDown={(event) => {
          if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing) return;
          event.preventDefault();
          if (canSend) send.mutate();
        }}
      />
      <div className="flex flex-wrap items-center gap-3">
        <Select
          aria-label={t("chat-link-game")}
          value={gameId}
          onChange={setGameId}
          disabled={isLimited}
          options={[
            { value: "", label: t("feed-no-game") },
            ...recent.map((game) => ({ value: game.id, label: game.title })),
          ]}
        />
        <span className="text-fg-subtle text-sm">{t("chat-enter-hint")}</span>
        <Button
          type="submit"
          icon={Send}
          className="ml-auto"
          isLoading={send.isPending}
          disabled={!canSend}
        >
          {t("feed-send")}
        </Button>
      </div>
      {send.isError && (
        <p role="alert" className="reveal-in text-danger">
          {describeError(t, send.error)}
        </p>
      )}
    </form>
  );
}
