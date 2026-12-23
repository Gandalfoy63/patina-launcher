import type { MyProfile } from "@patina/bindings/MyProfile";
import type { Person } from "@patina/bindings/Person";
import {
  Button,
  buttonClasses,
  cx,
  EmptyState,
  Field,
  glideList,
  glideSections,
  Input,
  Skeleton,
} from "@patina/ui";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { MessageSquare, Pencil, Save, Users } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router";
import { Avatar } from "../components/Avatar";
import { describeError, QueryError } from "../components/ErrorMessage";
import { Invites } from "../components/Invites";
import { FriendActions, PresenceDot, presenceText } from "../components/People";
import { useChangeMotion } from "../components/useChangeMotion";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { useMySocial, usePeople } from "../lib/queries";
import "../components/social.css";

const SKELETON_ROWS = 6;
/** Fewer friends than this need no search. */
const SEARCH_FROM = 8;

/** The friends list, in game first, then online, then offline. */
export function Friends() {
  const { t } = useI18n();
  const people = usePeople();
  const me = useMySocial();
  const [search, setSearch] = useState("");
  const data = people.data;
  const wanted = search.trim().toLocaleLowerCase();
  const shown = (data?.friends ?? []).filter((person) =>
    person.display_name.toLocaleLowerCase().includes(wanted),
  );
  const groups = {
    playing: shown.filter((person) => person.presence?.state === "playing"),
    online: shown.filter((person) => person.presence && person.presence.state !== "playing"),
    offline: shown.filter((person) => !person.presence),
  };

  return (
    <div ref={glideSections} className="mx-auto flex max-w-3xl flex-col gap-6 p-8">
      <h1 className="font-semibold text-2xl text-fg">{t("friends-title")}</h1>
      {me.isPending && <Skeleton className="h-20" />}
      {me.isLoadingError && <QueryError error={me.error} onRetry={() => void me.refetch()} />}
      {me.data && <MyStatus me={me.data} />}
      <Invites />
      {people.isPending && (
        <div className="flex flex-col gap-2" aria-busy="true">
          {Array.from({ length: SKELETON_ROWS }, (_, index) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
            <Skeleton key={index} className="h-14" />
          ))}
        </div>
      )}
      {people.isLoadingError && (
        <QueryError error={people.error} onRetry={() => void people.refetch()} />
      )}
      {data && data.incoming.length > 0 && (
        <Section title={t("friends-incoming")} people={data.incoming} />
      )}
      {data && data.friends.length === 0 && (
        <EmptyState
          icon={Users}
          title={t("friends-empty-title")}
          description={t("friends-empty-description")}
          action={
            <Link
              to="/feed"
              className={cx(
                buttonClasses("secondary", "md"),
                "outline-none focus-visible:ring-2 focus-visible:ring-focus",
              )}
            >
              {t("friends-find")}
            </Link>
          }
        />
      )}
      {data && data.friends.length >= SEARCH_FROM && (
        <Input
          type="search"
          aria-label={t("friends-search")}
          placeholder={t("friends-search")}
          value={search}
          onChange={(event) => setSearch(event.target.value)}
        />
      )}
      {data && data.friends.length > 0 && shown.length === 0 && (
        <p className="fade-in text-fg-muted">{t("friends-search-none")}</p>
      )}
      {(["playing", "online", "offline"] as const).map(
        (group) =>
          groups[group].length > 0 && (
            <Section key={group} title={t(`friends-group-${group}`)} people={groups[group]} />
          ),
      )}
    </div>
  );
}

function Section({ title, people }: { title: string; people: Person[] }) {
  return (
    <section aria-label={title} className="flex flex-col gap-1">
      <h2 className="flex items-baseline gap-2 border-border border-b px-2 pb-1 font-semibold text-fg-muted text-sm">
        {title}
        <span className="text-fg-subtle tabular-nums">{people.length}</span>
      </h2>
      <ul ref={glideList} className="flex flex-col">
        {people.map((person) => (
          <FriendRow key={person.id} person={person} />
        ))}
      </ul>
    </section>
  );
}

function FriendRow({ person }: { person: Person }) {
  const { t } = useI18n();
  const status = [presenceText(t, person.presence), person.status_message]
    .filter(Boolean)
    .join(" · ");
  const statusRef = useChangeMotion<HTMLSpanElement>(status, "fade");
  const isPlaying = person.presence?.state === "playing";
  return (
    <li className="flex items-center gap-2 rounded-md hover:bg-surface-hover">
      <Link
        to={`/people/${person.id}`}
        className="flex min-w-0 flex-1 items-center gap-3 rounded-md px-2 py-2 outline-none focus-visible:ring-2 focus-visible:ring-focus"
      >
        <Avatar person={person} className={cx(!person.presence && "opacity-60")} />
        <span className="min-w-0 flex-1">
          <span
            className={cx(
              "block truncate font-semibold",
              isPlaying ? "text-success" : person.presence ? "text-fg" : "text-fg-muted",
            )}
          >
            {person.display_name}
          </span>
          <span className="flex items-center gap-2 text-fg-muted text-sm">
            <PresenceDot presence={person.presence} />
            <span ref={statusRef} className="truncate">
              {status}
            </span>
          </span>
        </span>
      </Link>
      <div className="shrink-0 pr-2">
        {person.friendship === "friends" ? (
          <Link
            to={`/chat/${person.id}`}
            className={cx(
              buttonClasses("ghost", "sm"),
              "outline-none focus-visible:ring-2 focus-visible:ring-focus",
            )}
          >
            <MessageSquare aria-hidden size={14} />
            {t("friends-message")}
          </Link>
        ) : (
          <FriendActions person={person} />
        )}
      </div>
    </li>
  );
}

/** The viewer: their picture, and the status message friends see beside their name. */
function MyStatus({ me }: { me: MyProfile }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const person = me.profile.person;
  const [isEditing, setIsEditing] = useState(false);
  const [status, setStatus] = useState(person.status_message);
  const save = useMutation({
    mutationFn: () => api.updateSocialProfile({ status_message: status, bio: me.profile.bio }),
    onSuccess: async () => {
      await client.invalidateQueries({ queryKey: ["social"] });
      setIsEditing(false);
    },
  });
  return (
    <section
      aria-label={t("friends-you")}
      className="flex flex-col gap-4 rounded-lg border border-border bg-surface p-4"
    >
      <div className="flex items-center gap-4">
        <Link
          to={`/people/${person.id}`}
          className="flex min-w-0 flex-1 items-center gap-4 rounded-md outline-none hover:underline focus-visible:ring-2 focus-visible:ring-focus"
        >
          <Avatar person={person} className="size-12" />
          <span className="min-w-0">
            <span className="block truncate font-semibold text-fg text-lg">
              {person.display_name}
            </span>
            <span className="block truncate text-fg-muted text-sm">
              {person.status_message || t("friends-see-profile")}
            </span>
          </span>
        </Link>
        {!isEditing && (
          <Button variant="ghost" size="sm" icon={Pencil} onClick={() => setIsEditing(true)}>
            {t("friends-edit-status")}
          </Button>
        )}
      </div>
      {isEditing && (
        <form
          className="reveal-in flex items-end gap-3"
          onSubmit={(event) => {
            event.preventDefault();
            save.mutate();
          }}
        >
          <div className="flex-1">
            <Field label={t("friends-status")}>
              {(id) => (
                <Input
                  id={id}
                  autoFocus
                  value={status}
                  maxLength={120}
                  placeholder={t("friends-status-placeholder")}
                  onChange={(event) => setStatus(event.target.value)}
                />
              )}
            </Field>
          </div>
          <Button type="submit" variant="secondary" icon={Save} isLoading={save.isPending}>
            {t("action-save")}
          </Button>
        </form>
      )}
      {save.isError && (
        <p role="alert" className="reveal-in text-danger">
          {describeError(t, save.error)}
        </p>
      )}
    </section>
  );
}
