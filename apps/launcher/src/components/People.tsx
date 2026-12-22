import type { Friendship } from "@patina/bindings/Friendship";
import type { Person } from "@patina/bindings/Person";
import type { Presence } from "@patina/bindings/Presence";
import { Button, buttonClasses, cx } from "@patina/ui";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Check, MessageSquare, UserMinus, UserPlus, X } from "lucide-react";
import type { ReactNode } from "react";
import { Link } from "react-router";
import { type Translate, useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { describeError } from "./ErrorMessage";
import { useChangeMotion } from "./useChangeMotion";

export function presenceText(t: Translate, presence: Presence | null): string {
  if (!presence) return t("presence-offline");
  if (presence.state === "playing") {
    return presence.game
      ? t("presence-playing", { title: presence.game.title })
      : t("presence-online");
  }
  return t(`presence-${presence.state}`);
}

/**
 * A dot beside the name: the state also shows as text, never colour alone. It
 * lands when someone comes online or starts a game while the page is open.
 */
export function PresenceDot({ presence }: { presence: Presence | null }) {
  const dotRef = useChangeMotion<HTMLSpanElement>(presence?.state, "pop");
  return (
    <span
      ref={dotRef}
      aria-hidden
      className={cx(
        "inline-block size-2.5 shrink-0 rounded-full",
        !presence && "border border-border-strong",
        presence?.state === "playing" && "bg-success",
        presence?.state === "online" && "bg-accent",
        presence?.state === "away" && "bg-warning",
      )}
    />
  );
}

/** What the viewer can do about a person, from their friendship. */
export function FriendActions({ person }: { person: Person }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const refresh = () => client.invalidateQueries({ queryKey: ["social"] });
  const add = useMutation({ mutationFn: () => api.addFriend(person.id), onSuccess: refresh });
  const remove = useMutation({
    mutationFn: () => api.removeFriend(person.id),
    onSuccess: refresh,
  });
  const error = add.error ?? remove.error;
  const actionsRef = useChangeMotion<HTMLDivElement>(person.friendship, "fade");
  const buttons: Record<Friendship, ReactNode> = {
    me: null,
    none: (
      <Button
        size="sm"
        variant="secondary"
        icon={UserPlus}
        isLoading={add.isPending}
        onClick={() => add.mutate()}
      >
        {t("friends-add")}
      </Button>
    ),
    request_sent: (
      <Button
        size="sm"
        variant="secondary"
        icon={X}
        isLoading={remove.isPending}
        onClick={() => remove.mutate()}
      >
        {t("friends-cancel")}
      </Button>
    ),
    request_received: (
      <>
        <Button size="sm" icon={Check} isLoading={add.isPending} onClick={() => add.mutate()}>
          {t("friends-accept")}
        </Button>
        <Button
          size="sm"
          variant="secondary"
          icon={X}
          isLoading={remove.isPending}
          onClick={() => remove.mutate()}
        >
          {t("friends-decline")}
        </Button>
      </>
    ),
    friends: (
      <>
        <Link
          to={`/chat/${person.id}`}
          className={cx(
            buttonClasses("secondary", "sm"),
            "outline-none focus-visible:ring-2 focus-visible:ring-focus",
          )}
        >
          <MessageSquare aria-hidden size={14} />
          {t("friends-message")}
        </Link>
        <Button
          size="sm"
          variant="ghost"
          icon={UserMinus}
          isLoading={remove.isPending}
          onClick={() => remove.mutate()}
        >
          {t("friends-remove")}
        </Button>
      </>
    ),
  };
  return (
    <div ref={actionsRef} className="flex flex-wrap items-center gap-2">
      {buttons[person.friendship]}
      {error && (
        <span role="alert" className="reveal-in text-danger text-sm">
          {describeError(t, error)}
        </span>
      )}
    </div>
  );
}

export function PersonRow({ person }: { person: Person }) {
  const { t } = useI18n();
  const status = `${presenceText(t, person.presence)}${person.status_message && ` · ${person.status_message}`}`;
  const statusRef = useChangeMotion<HTMLParagraphElement>(status, "fade");
  return (
    <li className="flex items-center gap-4 rounded-md px-3 py-3 hover:bg-surface-hover">
      <PresenceDot presence={person.presence} />
      <div className="min-w-0 flex-1">
        <Link
          to={`/people/${person.id}`}
          className="rounded-sm font-semibold text-fg outline-none hover:underline focus-visible:ring-2 focus-visible:ring-focus"
        >
          {person.display_name}
        </Link>
        <p ref={statusRef} className="truncate text-fg-muted text-sm">
          {status}
        </p>
      </div>
      <FriendActions person={person} />
    </li>
  );
}
