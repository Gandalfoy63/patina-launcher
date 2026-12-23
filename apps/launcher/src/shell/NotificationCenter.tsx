import type { Notification } from "@patina/bindings/Notification";
import type { NotificationBody } from "@patina/bindings/NotificationBody";
import { Button, CountBadge, cx, glideList, LEAVE_MS, Skeleton, waitForMotion } from "@patina/ui";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import {
  Bell,
  CalendarClock,
  CalendarRange,
  CheckCheck,
  CircleAlert,
  Download,
  Gamepad2,
  Inbox,
  MessageSquare,
  Save,
  Trash2,
  UserPlus,
  UsersRound,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Link } from "react-router";
import { QueryError } from "../components/ErrorMessage";
import { type Translate, useI18n } from "../i18n/I18nProvider";
import { formatRelativeTime } from "../lib/format";
import { api } from "../lib/ipc";
import { keys, useNotifications } from "../lib/queries";

const SKELETON_ROWS = 3;
/** Above this, the badge shows "9+". */
const MAX_BADGE_COUNT = 9;

function describe(t: Translate, body: NotificationBody): string {
  switch (body.kind) {
    case "request_changed":
      return t(`notification-request-${body.status}`, { title: body.title });
    case "update_available":
      return body.to_version
        ? t("notification-update-version", { title: body.title, version: body.to_version })
        : t("notification-update", { title: body.title });
    case "depot_alert":
      return t(`notification-alert-${body.alert}`);
    case "friend_request":
      return t("notification-friend-request", { name: body.display_name });
    case "chat_message":
      return t("notification-chat-message", { name: body.display_name });
    case "game_invite":
      return t("notification-invite", { name: body.display_name, title: body.title });
    case "app_update":
      return t("notification-app-update", { version: body.version });
    case "group_message":
      return t("notification-group-message", { name: body.name });
    case "group_invite":
      return t("notification-group-invite", { name: body.name });
    case "year_in_review":
      return t("notification-year-in-review", { year: body.year });
    case "save_state_received":
      return t("notification-save-state", { name: body.display_name, title: body.title });
    case "event_reminder":
      return body.is_starting
        ? t(body.is_host ? "notification-event-host" : "notification-event-starting", {
            title: body.title,
          })
        : t("notification-event-soon", { title: body.title });
  }
}

function target(body: NotificationBody): string | null {
  switch (body.kind) {
    case "request_changed":
      return "/requests";
    case "update_available":
      return `/game/${body.game_id}`;
    case "depot_alert":
      return null;
    case "friend_request":
      return "/friends?tab=requests";
    case "chat_message":
      return `/chat/${body.user_id}`;
    case "game_invite":
      return "/friends?tab=activity";
    case "app_update":
      return "/settings?tab=about";
    case "group_message":
    case "group_invite":
      return `/groups/${body.group_id}`;
    case "year_in_review":
      return `/recap/${body.year}`;
    case "save_state_received":
      return body.game_id ? `/game/${body.game_id}` : null;
    case "event_reminder":
      if (!body.game_id) return `/groups/${body.group_id}?tab=events`;
      return body.is_starting && body.is_host
        ? `/game/${body.game_id}?together=1`
        : `/game/${body.game_id}`;
  }
}

function NotificationIcon({ body }: { body: NotificationBody }) {
  if (body.kind === "depot_alert") {
    return <CircleAlert aria-hidden size={16} className="shrink-0 text-warning" />;
  }
  if (body.kind === "update_available") {
    return <Download aria-hidden size={16} className="shrink-0 text-accent" />;
  }
  if (body.kind === "game_invite") {
    return <Gamepad2 aria-hidden size={16} className="shrink-0 text-accent" />;
  }
  if (body.kind === "chat_message") {
    return <MessageSquare aria-hidden size={16} className="shrink-0 text-accent" />;
  }
  if (body.kind === "event_reminder") {
    return <CalendarClock aria-hidden size={16} className="shrink-0 text-accent" />;
  }
  if (body.kind === "group_message" || body.kind === "group_invite") {
    return <UsersRound aria-hidden size={16} className="shrink-0 text-accent" />;
  }
  if (body.kind === "year_in_review") {
    return <CalendarRange aria-hidden size={16} className="shrink-0 text-accent" />;
  }
  if (body.kind === "save_state_received") {
    return <Save aria-hidden size={16} className="shrink-0 text-accent" />;
  }
  if (body.kind === "friend_request") {
    return <UserPlus aria-hidden size={16} className="shrink-0 text-accent" />;
  }
  return <Inbox aria-hidden size={16} className="shrink-0 text-accent" />;
}

const ROW =
  "flex w-full items-start gap-3 rounded-md px-3 py-2 text-left outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus";

function NotificationRow({
  notification,
  onOpen,
}: {
  notification: Notification;
  onOpen: () => void;
}) {
  const { t, locale } = useI18n();
  const content = (
    <>
      <NotificationIcon body={notification.body} />
      <span className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span
          className={cx(
            "text-sm transition-colors duration-(--duration-slow) ease-standard",
            notification.is_read ? "text-fg-muted" : "text-fg",
          )}
        >
          {describe(t, notification.body)}
        </span>
        <span className="text-fg-subtle text-xs">
          {formatRelativeTime(locale, notification.created_at)}
        </span>
      </span>
      {/* Always takes its room, so the text does not rewrap when the dot goes. */}
      <span
        className={cx(
          "mt-1.5 size-2 shrink-0 rounded-full bg-accent transition-[opacity,scale] duration-(--duration-slow) ease-standard",
          notification.is_read && "scale-50 opacity-0",
        )}
      >
        {!notification.is_read && <span className="sr-only">{t("notifications-unread")}</span>}
      </span>
    </>
  );
  const path = target(notification.body);
  if (path) {
    return (
      <Link to={path} className={ROW} onClick={onOpen}>
        {content}
      </Link>
    );
  }
  return <div className={cx(ROW, "hover:bg-transparent")}>{content}</div>;
}

/** A notification that arrives while the list is open pushes the others down. */
function NotificationList({
  notifications,
  isLeaving,
  onOpen,
}: {
  notifications: Notification[];
  isLeaving: boolean;
  onOpen: () => void;
}) {
  return (
    <ul
      ref={glideList}
      className={cx("relative flex flex-col", isLeaving ? "shell-leave-side" : "fade-in")}
    >
      {notifications.map((notification) => (
        <li key={notification.id}>
          <NotificationRow notification={notification} onOpen={onOpen} />
        </li>
      ))}
    </ul>
  );
}

/**
 * The bell in the top bar: what the Depot said, newest first. Opening it
 * marks everything read. Escape, a click outside or moving focus away
 * closes it.
 */
export function NotificationCenter({ size = "md" }: { size?: "md" | "lg" }) {
  const isLarge = size === "lg";
  const { t } = useI18n();
  const client = useQueryClient();
  const notifications = useNotifications();
  const [isOpen, setIsOpen] = useState(false);
  const [isClearing, setIsClearing] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const refresh = () => client.invalidateQueries({ queryKey: keys.notifications });
  const markRead = useMutation({ mutationFn: api.markNotificationsRead, onSuccess: refresh });
  const clear = useMutation({
    mutationFn: api.clearNotifications,
    onSuccess: async () => {
      // The rows leave, then the panel closes.
      setIsClearing(true);
      await waitForMotion(LEAVE_MS);
      await refresh();
      buttonRef.current?.focus();
      setIsOpen(false);
      setIsClearing(false);
    },
  });
  const unread = notifications.data?.filter((notification) => !notification.is_read).length ?? 0;

  useEffect(() => {
    if (!isOpen) return;
    panelRef.current?.querySelector<HTMLElement>("a, button")?.focus();
    const closeOutside = (event: Event) => {
      if (!rootRef.current?.contains(event.target as Node)) setIsOpen(false);
    };
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      setIsOpen(false);
      buttonRef.current?.focus();
    };
    document.addEventListener("pointerdown", closeOutside);
    document.addEventListener("focusin", closeOutside);
    document.addEventListener("keydown", closeOnEscape, true);
    return () => {
      document.removeEventListener("pointerdown", closeOutside);
      document.removeEventListener("focusin", closeOutside);
      document.removeEventListener("keydown", closeOnEscape, true);
    };
  }, [isOpen]);

  const toggle = () => {
    // Read once seen: the dots stay for this opening.
    if (!isOpen && unread > 0) markRead.mutate();
    setIsOpen(!isOpen);
  };
  const label =
    unread > 0 ? t("notifications-button-unread", { count: unread }) : t("notifications-button");

  return (
    <div ref={rootRef} data-focus-scope={isOpen ? "" : undefined} className="relative">
      <button
        ref={buttonRef}
        type="button"
        aria-expanded={isOpen}
        aria-controls="notification-center"
        aria-label={label}
        title={label}
        onClick={toggle}
        className={cx(
          "relative flex items-center justify-center rounded-md text-fg-muted outline-none hover:bg-surface-hover hover:text-fg focus-visible:ring-2 focus-visible:ring-focus",
          isLarge ? "size-14" : "size-9",
        )}
      >
        <Bell aria-hidden size={isLarge ? "1.75rem" : 18} />
        <CountBadge
          count={unread}
          max={MAX_BADGE_COUNT}
          className="absolute top-1 right-1 flex h-4 min-w-4 items-center justify-center rounded-full bg-accent px-1 font-semibold text-xs leading-none text-on-accent tabular-nums"
        />
      </button>
      {isOpen && (
        <div
          id="notification-center"
          ref={panelRef}
          className="pop-in absolute top-full right-0 z-30 origin-top-right mt-2 flex max-h-[28rem] w-96 flex-col rounded-md border border-border bg-surface-raised shadow-overlay"
        >
          <div className="flex items-center justify-between gap-2 border-border border-b px-3 py-2">
            <h2 className="font-semibold text-fg text-sm">{t("notifications-title")}</h2>
            {(notifications.data?.length ?? 0) > 0 && (
              <Button
                variant="ghost"
                size="sm"
                isLoading={clear.isPending}
                icon={Trash2}
                onClick={() => clear.mutate()}
              >
                {t("action-clear-notifications")}
              </Button>
            )}
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto p-1">
            {notifications.isPending ? (
              <div className="flex flex-col gap-2 p-2" aria-busy>
                {Array.from({ length: SKELETON_ROWS }, (_, index) => (
                  // biome-ignore lint/suspicious/noArrayIndexKey: fixed placeholders
                  <Skeleton key={index} className="h-10 w-full" />
                ))}
              </div>
            ) : notifications.isLoadingError ? (
              <div className="p-2">
                <QueryError error={notifications.error} onRetry={() => notifications.refetch()} />
              </div>
            ) : notifications.data.length === 0 ? (
              <div className="fade-in flex flex-col items-center gap-2 px-4 py-8 text-center">
                <CheckCheck aria-hidden size={20} className="text-fg-subtle" />
                <p className="text-fg-muted text-sm">{t("notifications-empty")}</p>
              </div>
            ) : (
              <NotificationList
                notifications={notifications.data}
                isLeaving={isClearing}
                onOpen={() => setIsOpen(false)}
              />
            )}
          </div>
        </div>
      )}
    </div>
  );
}
