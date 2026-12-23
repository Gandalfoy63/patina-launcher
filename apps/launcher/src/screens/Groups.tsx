import type { GroupDetail } from "@patina/bindings/GroupDetail";
import type { GroupMember } from "@patina/bindings/GroupMember";
import type { GroupMessage } from "@patina/bindings/GroupMessage";
import type { GroupMessagePage } from "@patina/bindings/GroupMessagePage";
import type { GroupRole } from "@patina/bindings/GroupRole";
import type { GroupSummary } from "@patina/bindings/GroupSummary";
import {
  arriveList,
  Button,
  cx,
  Dialog,
  EmptyState,
  Field,
  glideList,
  IconButton,
  Input,
  Select,
  SelectionMark,
  Skeleton,
  Tabs,
  Textarea,
} from "@patina/ui";
import {
  type InfiniteData,
  useInfiniteQuery,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import {
  Check,
  Flag,
  ImageIcon,
  LogOut,
  Plus,
  Trash2,
  UserMinus,
  UsersRound,
  X,
} from "lucide-react";
import { useEffect, useState } from "react";
import { Link, NavLink, useNavigate, useParams, useSearchParams } from "react-router";
import { ChallengeDialog, ChallengeList } from "../components/Challenges";
import { describeError, QueryError } from "../components/ErrorMessage";
import { toPresenceGame } from "../components/Feed";
import { Leaderboard } from "../components/Leaderboard";
import { useChangeMotion } from "../components/useChangeMotion";
import { useThreadMotion } from "../components/useThreadMotion";
import { useI18n } from "../i18n/I18nProvider";
import { formatRelativeTime } from "../lib/format";
import { api, fileUrl } from "../lib/ipc";
import { keys, useGames } from "../lib/queries";
import { Composer, ThreadSkeleton, UnreadCount } from "./Chat";
import { GroupEvents } from "./GroupEvents";
import "../components/social.css";

const SKELETON_ROWS = 4;
const MAX_NAME_CHARACTERS = 60;
const MAX_DESCRIPTION_CHARACTERS = 1000;
const TABS = [
  "chat",
  "events",
  "challenges",
  "leaderboard",
  "members",
  "games",
  "settings",
] as const;
type Tab = (typeof TABS)[number];
const ROLES: GroupRole[] = ["member", "moderator", "owner"];

const useMe = () => useQuery({ queryKey: keys.mySocial, queryFn: api.getMySocialProfile });

/** Groups: the viewer's groups and invites on the left, the open one on the right. */
export function Groups() {
  const { t } = useI18n();
  const { groupId } = useParams();
  const openId = groupId ? Number(groupId) : null;
  const groups = useQuery({ queryKey: keys.groups, queryFn: api.getGroups });
  const [isCreating, setIsCreating] = useState(false);
  return (
    <div className="mx-auto flex h-full max-w-6xl gap-6 p-8">
      <aside aria-label={t("groups-list")} className="flex w-72 shrink-0 flex-col gap-3">
        <div className="flex items-center gap-2">
          <h1 className="font-semibold text-2xl text-fg">{t("groups-title")}</h1>
          <Button
            variant="secondary"
            size="sm"
            icon={Plus}
            className="ml-auto"
            onClick={() => setIsCreating(true)}
          >
            {t("action-create-group")}
          </Button>
        </div>
        {groups.isPending && (
          <div className="flex flex-col gap-2" aria-busy="true">
            {Array.from({ length: SKELETON_ROWS }, (_, index) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
              <Skeleton key={index} className="h-14" />
            ))}
          </div>
        )}
        {groups.isLoadingError && (
          <QueryError error={groups.error} onRetry={() => void groups.refetch()} />
        )}
        {groups.data && groups.data.length === 0 && (
          <p className="text-fg-muted">{t("groups-none")}</p>
        )}
        {groups.data && groups.data.length > 0 && (
          <ul
            ref={arriveList}
            data-selection-track
            className="relative isolate flex flex-col gap-1 overflow-y-auto"
          >
            {groups.data.map((group) => (
              <GroupLink key={group.id} group={group} />
            ))}
          </ul>
        )}
      </aside>
      <section className="flex min-w-0 flex-1 flex-col rounded-lg border border-border bg-surface">
        {openId ? (
          <GroupView key={openId} groupId={openId} />
        ) : (
          <EmptyState
            className="m-auto"
            icon={UsersRound}
            title={t("groups-pick")}
            description={t("groups-pick-description")}
          />
        )}
      </section>
      <GroupDialog isOpen={isCreating} onClose={() => setIsCreating(false)} />
    </div>
  );
}

function GroupLink({ group }: { group: GroupSummary }) {
  const { t } = useI18n();
  return (
    <li>
      <NavLink
        to={`/groups/${group.id}`}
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
            <div className="min-w-0 flex-1">
              <p className="truncate font-semibold text-fg">{group.name}</p>
              <p className="truncate text-fg-muted text-sm">
                {group.my_role
                  ? t("groups-member-count", { count: group.member_count })
                  : t("groups-invited")}
              </p>
            </div>
            <UnreadCount count={group.unread} />
          </>
        )}
      </NavLink>
    </li>
  );
}

/** Creates a group, or edits one when `group` is given. */
function GroupDialog({
  group,
  isOpen,
  onClose,
}: {
  group?: GroupSummary;
  isOpen: boolean;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const client = useQueryClient();
  const navigate = useNavigate();
  const [name, setName] = useState(group?.name ?? "");
  const [description, setDescription] = useState(group?.description ?? "");
  const save = useMutation({
    mutationFn: async () => {
      const update = {
        name,
        description,
        banner_game_key: group?.banner?.game_key ?? null,
      };
      if (group) {
        await api.updateGroup(group.id, update);
        return group.id;
      }
      return (await api.createGroup(update)).id;
    },
    onSuccess: (groupId) => {
      void client.invalidateQueries({ queryKey: ["groups"] });
      onClose();
      if (!group) {
        setName("");
        setDescription("");
        navigate(`/groups/${groupId}`);
      }
    },
  });
  return (
    <Dialog
      isOpen={isOpen}
      title={group ? t("groups-edit-title") : t("groups-create-title")}
      closeLabel={t("action-cancel")}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("action-cancel")}
          </Button>
          <Button
            variant="secondary"
            isLoading={save.isPending}
            disabled={name.trim() === ""}
            onClick={() => save.mutate()}
          >
            {group ? t("action-save") : t("action-create-group")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <Field label={t("groups-name")}>
          {(id) => (
            <Input
              id={id}
              value={name}
              maxLength={MAX_NAME_CHARACTERS}
              onChange={(event) => setName(event.target.value)}
            />
          )}
        </Field>
        <Field label={t("groups-description")}>
          {(id) => (
            <Textarea
              id={id}
              rows={3}
              value={description}
              maxLength={MAX_DESCRIPTION_CHARACTERS}
              onChange={(event) => setDescription(event.target.value)}
            />
          )}
        </Field>
        {save.isError && (
          <p role="alert" className="reveal-in text-danger">
            {describeError(t, save.error)}
          </p>
        )}
      </div>
    </Dialog>
  );
}

/** The panel's own shape: name and member count, tabs, then the open tab. */
function GroupSkeleton({ isChat }: { isChat: boolean }) {
  return (
    <>
      <div className="flex flex-col gap-1 px-4 py-3">
        <Skeleton className="h-7 w-48" />
        <Skeleton className="h-5 w-24" />
      </div>
      <div className="flex h-10 items-center gap-6 border-border border-b px-4">
        <Skeleton className="h-4 w-16" />
        <Skeleton className="h-4 w-16" />
        <Skeleton className="h-4 w-16" />
      </div>
      <div className="flex min-h-0 flex-1 flex-col p-4">
        {isChat ? <ThreadSkeleton /> : <Skeleton className="h-40" />}
      </div>
    </>
  );
}

function GroupView({ groupId }: { groupId: number }) {
  const { t } = useI18n();
  const detail = useQuery({ queryKey: keys.group(groupId), queryFn: () => api.getGroup(groupId) });
  const [params, setParams] = useSearchParams();
  const role = detail.data?.summary.my_role ?? null;
  const tabs = TABS.filter((id) => id !== "settings" || (role && role !== "member"));
  const requested = params.get("tab") as Tab | null;
  const tab: Tab = requested && tabs.includes(requested) ? requested : "chat";

  if (detail.isPending) return <GroupSkeleton isChat={tab === "chat"} />;
  if (detail.isLoadingError) {
    return (
      <div className="p-4">
        <QueryError error={detail.error} onRetry={() => void detail.refetch()} />
      </div>
    );
  }
  const group = detail.data;
  if (!role) return <InvitePanel group={group} />;
  return (
    <>
      <GroupHeader group={group} />
      <div className="border-border border-b px-4">
        <Tabs
          label={group.summary.name}
          tabs={tabs.map((id) => ({ id, label: t(`groups-tab-${id}`) }))}
          selected={tab}
          onSelect={(id) => setParams({ tab: id }, { replace: true })}
        />
      </div>
      {tab === "chat" && <GroupChat summary={group.summary} />}
      {tab === "events" && <GroupEvents group={group} />}
      {tab === "leaderboard" && (
        <div className="social-panel min-h-0 flex-1 overflow-y-auto p-4">
          <Leaderboard
            queryKey={keys.groupLeaderboard(group.summary.id)}
            load={(metric, period) => api.getGroupLeaderboard(group.summary.id, metric, period)}
          />
        </div>
      )}
      {tab === "challenges" && <GroupChallenges group={group} />}
      {tab === "members" && <GroupMembers group={group} />}
      {tab === "games" && <GroupGames group={group} />}
      {tab === "settings" && <GroupSettings group={group} />}
    </>
  );
}

/** The banner game's hero art, when that game is in this library. */
function GroupHeader({ group }: { group: GroupDetail }) {
  const { t } = useI18n();
  const games = useGames();
  const banner = group.summary.banner;
  const hero = banner
    ? fileUrl(games.data?.find((game) => game.game_key === banner.game_key)?.hero_path ?? null)
    : null;
  return (
    <header className="fade-in relative overflow-hidden rounded-t-lg">
      {hero && (
        <>
          <img src={hero} alt="" className="absolute inset-0 h-full w-full object-cover" />
          {/* The only gradient allowed: a scrim so text stays readable over art. */}
          <div
            aria-hidden
            className="absolute inset-0 bg-gradient-to-t from-surface via-surface/60 to-transparent"
          />
        </>
      )}
      <div className={cx("relative flex flex-col gap-1 px-4", hero ? "pt-16 pb-4" : "py-3")}>
        <h2 className="font-semibold text-fg text-xl">{group.summary.name}</h2>
        {group.summary.description && (
          <p className="whitespace-pre-line text-fg-muted">{group.summary.description}</p>
        )}
        <p className="text-fg-subtle text-sm">
          {t("groups-member-count", { count: group.summary.member_count })}
        </p>
      </div>
    </header>
  );
}

function InvitePanel({ group }: { group: GroupDetail }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const navigate = useNavigate();
  const me = useMe();
  const refresh = () => client.invalidateQueries({ queryKey: ["groups"] });
  const join = useMutation({
    mutationFn: () => api.joinGroup(group.summary.id),
    onSuccess: refresh,
  });
  const decline = useMutation({
    mutationFn: () => api.cancelGroupInvite(group.summary.id, me.data?.profile.person.id ?? 0),
    onSuccess: async () => {
      await refresh();
      navigate("/groups");
    },
  });
  const error = join.error ?? decline.error;
  return (
    <>
      <GroupHeader group={group} />
      <div className="social-panel flex flex-col gap-4 p-4">
        <p className="text-fg">{t("groups-invite-text")}</p>
        <div className="flex gap-2">
          <Button
            variant="secondary"
            icon={Check}
            isLoading={join.isPending}
            onClick={() => join.mutate()}
          >
            {t("action-join-group")}
          </Button>
          <Button
            variant="ghost"
            icon={X}
            isLoading={decline.isPending}
            disabled={!me.data}
            onClick={() => decline.mutate()}
          >
            {t("action-decline")}
          </Button>
        </div>
        <MemberList group={group} />
        {error && (
          <p role="alert" className="reveal-in text-danger">
            {describeError(t, error)}
          </p>
        )}
      </div>
    </>
  );
}

function GroupChat({ summary }: { summary: GroupSummary }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const me = useMe();
  const thread = useInfiniteQuery<
    GroupMessagePage,
    Error,
    InfiniteData<GroupMessagePage>,
    ReturnType<typeof keys.groupMessages>,
    number | null
  >({
    queryKey: keys.groupMessages(summary.id),
    queryFn: ({ pageParam }) => api.getGroupMessages(summary.id, pageParam),
    initialPageParam: null,
    getNextPageParam: (page) => page.next_before ?? undefined,
  });
  const markRead = useMutation({
    mutationFn: () => api.markGroupRead(summary.id),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.groups }),
  });
  const messages = [...(thread.data?.pages ?? [])].reverse().flatMap((page) => page.messages);
  const { boxRef, listRef } = useThreadMotion(
    thread.data !== undefined,
    messages[0]?.id,
    messages.at(-1)?.id,
  );
  const { mutate: markAsRead } = markRead;

  useEffect(() => {
    if (summary.unread > 0 && document.hasFocus()) markAsRead();
  }, [summary.unread, markAsRead]);

  return (
    <>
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
          <p className="fade-in m-auto text-fg-muted">{t("groups-chat-empty")}</p>
        )}
        {thread.data && (
          <ol
            ref={listRef}
            className="fade-in relative mt-auto flex flex-col gap-3"
            aria-label={t("chat-messages")}
          >
            {messages.map((message) => (
              <GroupChatMessage
                key={message.id}
                groupId={summary.id}
                message={message}
                isMine={message.author.id === me.data?.profile.person.id}
                canModerate={summary.my_role !== "member"}
              />
            ))}
          </ol>
        )}
      </div>
      {markRead.isError && (
        <p role="alert" className="reveal-in px-4 text-danger">
          {describeError(t, markRead.error)}
        </p>
      )}
      <Composer
        onSend={async (message) => {
          await api.sendGroupMessage(summary.id, message);
          await client.invalidateQueries({ queryKey: keys.groupMessages(summary.id) });
        }}
      />
    </>
  );
}

function GroupChatMessage({
  groupId,
  message,
  isMine,
  canModerate,
}: {
  groupId: number;
  message: GroupMessage;
  isMine: boolean;
  canModerate: boolean;
}) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const games = useGames();
  const remove = useMutation({
    mutationFn: () => api.deleteGroupMessage(groupId, message.id),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.groupMessages(groupId) }),
  });
  const libraryGame = message.game
    ? games.data?.find((game) => game.game_key === message.game?.game_key)
    : undefined;
  const bodyRef = useChangeMotion<HTMLDivElement>(message.is_deleted, "fade");
  return (
    <li
      data-message-id={message.id}
      data-mine={isMine || undefined}
      className={cx("flex flex-col gap-1", isMine ? "items-end" : "items-start")}
    >
      {!isMine && (
        <Link
          to={`/people/${message.author.id}`}
          className="rounded-sm font-semibold text-fg-muted text-sm outline-none hover:underline focus-visible:ring-2 focus-visible:ring-focus"
        >
          {message.author.display_name || t("groups-former-member")}
        </Link>
      )}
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
        {!message.is_deleted && (isMine || canModerate) && (
          <IconButton
            icon={Trash2}
            label={t("chat-delete")}
            size="sm"
            disabled={remove.isPending}
            onClick={() => remove.mutate()}
          />
        )}
      </div>
      {remove.isError && (
        <p role="alert" className="reveal-in text-danger text-sm">
          {describeError(t, remove.error)}
        </p>
      )}
    </li>
  );
}

function MemberList({ group, onAction }: { group: GroupDetail; onAction?: MemberAction }) {
  const { t } = useI18n();
  return (
    <ul ref={glideList} className="flex flex-col gap-1" aria-label={t("groups-tab-members")}>
      {group.members.map((member) => (
        <li
          key={member.person.id}
          className="flex items-center gap-3 rounded-md px-3 py-2 hover:bg-surface-hover"
        >
          <Link
            to={`/people/${member.person.id}`}
            className="min-w-0 flex-1 truncate rounded-sm text-fg outline-none hover:underline focus-visible:ring-2 focus-visible:ring-focus"
          >
            {member.person.display_name}
          </Link>
          {onAction ? (
            onAction(member)
          ) : (
            <span className="text-fg-subtle text-sm">{t(`groups-role-${member.role}`)}</span>
          )}
        </li>
      ))}
    </ul>
  );
}

type MemberAction = (member: GroupMember) => React.ReactNode;

function GroupMembers({ group }: { group: GroupDetail }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const navigate = useNavigate();
  const me = useMe();
  const people = useQuery({ queryKey: keys.people, queryFn: api.getPeople });
  const [inviteId, setInviteId] = useState("");
  const groupId = group.summary.id;
  const myRole = group.summary.my_role ?? "member";
  const myId = me.data?.profile.person.id;
  const refresh = () => client.invalidateQueries({ queryKey: ["groups"] });
  const remove = useMutation({
    mutationFn: (userId: number) => api.removeGroupMember(groupId, userId),
    onSuccess: async (_data, userId) => {
      await refresh();
      if (userId === myId) navigate("/groups");
    },
  });
  const setRole = useMutation({
    mutationFn: ({ userId, role }: { userId: number; role: GroupRole }) =>
      api.setGroupRole(groupId, userId, role),
    onSuccess: refresh,
  });
  const invite = useMutation({
    mutationFn: (userId: number) => api.inviteToGroup(groupId, userId),
    onSuccess: () => {
      setInviteId("");
      return refresh();
    },
  });
  const cancel = useMutation({
    mutationFn: (userId: number) => api.cancelGroupInvite(groupId, userId),
    onSuccess: refresh,
  });
  const inGroup = new Set([
    ...group.members.map((member) => member.person.id),
    ...group.invited.map((person) => person.id),
  ]);
  const candidates = [...(people.data?.friends ?? []), ...(people.data?.community ?? [])].filter(
    (person) => !inGroup.has(person.id),
  );
  const error = remove.error ?? setRole.error ?? invite.error ?? cancel.error;
  const rank = (role: GroupRole) => ROLES.indexOf(role);

  const action: MemberAction = (member) => {
    const isMe = member.person.id === myId;
    if (myRole === "owner" && !isMe) {
      return (
        <div className="flex items-center gap-1">
          <Select
            aria-label={t("groups-role-for", { name: member.person.display_name })}
            value={member.role}
            disabled={setRole.isPending}
            onChange={(role) =>
              setRole.mutate({ userId: member.person.id, role: role as GroupRole })
            }
            options={ROLES.map((role) => ({ value: role, label: t(`groups-role-${role}`) }))}
          />
          <IconButton
            icon={UserMinus}
            size="sm"
            label={t("groups-remove", { name: member.person.display_name })}
            disabled={remove.isPending}
            onClick={() => remove.mutate(member.person.id)}
          />
        </div>
      );
    }
    return (
      <div className="flex items-center gap-1">
        <span className="text-fg-subtle text-sm">{t(`groups-role-${member.role}`)}</span>
        {!isMe && myRole !== "member" && rank(member.role) < rank(myRole) && (
          <IconButton
            icon={UserMinus}
            size="sm"
            label={t("groups-remove", { name: member.person.display_name })}
            disabled={remove.isPending}
            onClick={() => remove.mutate(member.person.id)}
          />
        )}
      </div>
    );
  };

  return (
    <div className="social-panel flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto p-4">
      <MemberList group={group} onAction={action} />
      {myRole !== "member" && (
        <section aria-labelledby="group-invite" className="flex flex-col gap-2">
          <h3 id="group-invite" className="font-semibold text-fg">
            {t("groups-invite-people")}
          </h3>
          {people.isLoadingError && (
            <QueryError error={people.error} onRetry={() => void people.refetch()} />
          )}
          {people.data !== undefined && candidates.length === 0 && (
            <p className="text-fg-muted">{t("groups-no-one-to-invite")}</p>
          )}
          {candidates.length > 0 && (
            <div className="flex items-center gap-2">
              <Select
                aria-label={t("groups-invite-people")}
                value={inviteId}
                onChange={setInviteId}
                options={[
                  { value: "", label: t("groups-pick-person") },
                  ...candidates.map((person) => ({
                    value: String(person.id),
                    label: person.display_name,
                  })),
                ]}
              />
              <Button
                variant="secondary"
                icon={Plus}
                disabled={inviteId === ""}
                isLoading={invite.isPending}
                onClick={() => invite.mutate(Number(inviteId))}
              >
                {t("action-invite")}
              </Button>
            </div>
          )}
          {group.invited.length > 0 && (
            <ul
              ref={glideList}
              className="flex flex-col gap-1"
              aria-label={t("groups-invited-people")}
            >
              {group.invited.map((person) => (
                <li key={person.id} className="flex items-center gap-3 px-3 py-1">
                  <span className="flex-1 text-fg-muted">{person.display_name}</span>
                  <Button
                    variant="ghost"
                    size="sm"
                    icon={X}
                    disabled={cancel.isPending}
                    onClick={() => cancel.mutate(person.id)}
                  >
                    {t("action-cancel-invite")}
                  </Button>
                </li>
              ))}
            </ul>
          )}
        </section>
      )}
      {myRole !== "owner" && myId !== undefined && (
        <Button
          variant="ghost"
          icon={LogOut}
          className="self-start"
          isLoading={remove.isPending}
          onClick={() => remove.mutate(myId)}
        >
          {t("action-leave-group")}
        </Button>
      )}
      {error && (
        <p role="alert" className="reveal-in text-danger">
          {describeError(t, error)}
        </p>
      )}
    </div>
  );
}

function GroupGames({ group }: { group: GroupDetail }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const games = useGames();
  const me = useMe();
  const [gameId, setGameId] = useState("");
  const groupId = group.summary.id;
  const canModerate = group.summary.my_role !== "member";
  const refresh = () => client.invalidateQueries({ queryKey: keys.group(groupId) });
  const add = useMutation({
    mutationFn: () => {
      const game = games.data?.find((candidate) => candidate.id === gameId);
      if (!game) throw new Error("missing game");
      return api.setGroupGame(groupId, toPresenceGame(game), true);
    },
    onSuccess: () => {
      setGameId("");
      return refresh();
    },
  });
  const remove = useMutation({
    mutationFn: (index: number) => {
      const entry = group.games[index];
      if (!entry) throw new Error("missing game");
      return api.setGroupGame(groupId, entry.game, false);
    },
    onSuccess: refresh,
  });
  const setBanner = useMutation({
    mutationFn: (gameKey: string) =>
      api.updateGroup(groupId, {
        name: group.summary.name,
        description: group.summary.description,
        banner_game_key: gameKey,
      }),
    onSuccess: () => client.invalidateQueries({ queryKey: ["groups"] }),
  });
  const listed = new Set(group.games.map((entry) => entry.game.game_key));
  const addable = (games.data ?? []).filter((game) => !listed.has(game.game_key));
  const error = add.error ?? remove.error ?? setBanner.error;
  return (
    <div className="social-panel flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto p-4">
      <div className="flex items-center gap-2">
        <Select
          aria-label={t("groups-add-game")}
          value={gameId}
          onChange={setGameId}
          options={[
            { value: "", label: t("groups-pick-game") },
            ...addable.map((game) => ({ value: game.id, label: game.title })),
          ]}
        />
        <Button
          variant="secondary"
          icon={Plus}
          disabled={gameId === ""}
          isLoading={add.isPending}
          onClick={() => add.mutate()}
        >
          {t("action-add-game")}
        </Button>
      </div>
      {group.games.length === 0 ? (
        <p className="text-fg-muted">{t("groups-no-games")}</p>
      ) : (
        <ul ref={glideList} className="flex flex-col gap-1" aria-label={t("groups-tab-games")}>
          {group.games.map((entry, index) => {
            const libraryGame = games.data?.find((game) => game.game_key === entry.game.game_key);
            const canRemove = canModerate || entry.added_by.id === me.data?.profile.person.id;
            const isBanner = group.summary.banner?.game_key === entry.game.game_key;
            return (
              <li
                key={entry.game.game_key}
                className="flex items-center gap-3 rounded-md px-3 py-2 hover:bg-surface-hover"
              >
                <div className="min-w-0 flex-1">
                  {libraryGame ? (
                    <Link
                      to={`/game/${libraryGame.id}`}
                      className="truncate rounded-sm text-fg outline-none hover:underline focus-visible:ring-2 focus-visible:ring-focus"
                    >
                      {entry.game.title}
                    </Link>
                  ) : (
                    <p className="truncate text-fg">{entry.game.title}</p>
                  )}
                  <p className="text-fg-subtle text-sm">
                    {t("groups-added-by", { name: entry.added_by.display_name })}
                  </p>
                </div>
                {canModerate && !isBanner && (
                  <IconButton
                    icon={ImageIcon}
                    size="sm"
                    label={t("groups-set-banner", { title: entry.game.title })}
                    disabled={setBanner.isPending}
                    onClick={() => setBanner.mutate(entry.game.game_key)}
                  />
                )}
                {canRemove && (
                  <IconButton
                    icon={Trash2}
                    size="sm"
                    label={t("groups-remove-game", { title: entry.game.title })}
                    disabled={remove.isPending}
                    onClick={() => remove.mutate(index)}
                  />
                )}
              </li>
            );
          })}
        </ul>
      )}
      {error && (
        <p role="alert" className="reveal-in text-danger">
          {describeError(t, error)}
        </p>
      )}
    </div>
  );
}

function GroupSettings({ group }: { group: GroupDetail }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const navigate = useNavigate();
  const [isEditing, setIsEditing] = useState(false);
  const [isConfirming, setIsConfirming] = useState(false);
  const remove = useMutation({
    mutationFn: () => api.deleteGroup(group.summary.id),
    onSuccess: async () => {
      await client.invalidateQueries({ queryKey: ["groups"] });
      navigate("/groups");
    },
  });
  return (
    <div className="social-panel flex flex-col gap-4 p-4">
      <Button variant="secondary" className="self-start" onClick={() => setIsEditing(true)}>
        {t("action-edit-group")}
      </Button>
      {group.summary.my_role === "owner" && (
        <section aria-labelledby="group-delete" className="flex flex-col gap-2">
          <h3 id="group-delete" className="font-semibold text-fg">
            {t("groups-delete-title")}
          </h3>
          <p className="max-w-prose text-fg-muted">{t("groups-delete-help")}</p>
          {isConfirming ? (
            <div className="fade-in flex gap-2">
              <Button
                variant="danger"
                icon={Trash2}
                isLoading={remove.isPending}
                onClick={() => remove.mutate()}
              >
                {t("action-delete-group")}
              </Button>
              <Button variant="ghost" onClick={() => setIsConfirming(false)}>
                {t("action-cancel")}
              </Button>
            </div>
          ) : (
            <Button
              variant="ghost"
              icon={Trash2}
              className="self-start"
              onClick={() => setIsConfirming(true)}
            >
              {t("action-delete-group")}
            </Button>
          )}
          {remove.isError && (
            <p role="alert" className="reveal-in text-danger">
              {describeError(t, remove.error)}
            </p>
          )}
        </section>
      )}
      <GroupDialog
        key={`${group.summary.name}-${group.summary.description}`}
        group={group.summary}
        isOpen={isEditing}
        onClose={() => setIsEditing(false)}
      />
    </div>
  );
}

function GroupChallenges({ group }: { group: GroupDetail }) {
  const { t } = useI18n();
  const [isSetting, setIsSetting] = useState(false);
  const canModerate = group.summary.my_role !== "member";
  return (
    <div className="social-panel flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto p-4">
      {canModerate && (
        <Button
          variant="secondary"
          icon={Flag}
          className="self-start"
          onClick={() => setIsSetting(true)}
        >
          {t("action-set-challenge")}
        </Button>
      )}
      <ChallengeList groupId={group.summary.id} />
      {isSetting && (
        <ChallengeDialog groupId={group.summary.id} onClose={() => setIsSetting(false)} />
      )}
    </div>
  );
}
