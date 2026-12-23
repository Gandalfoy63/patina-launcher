import type { GroupDetail } from "@patina/bindings/GroupDetail";
import type { GroupEvent } from "@patina/bindings/GroupEvent";
import type { Rsvp } from "@patina/bindings/Rsvp";
import { arriveList, Button, cx, Dialog, Field, Input, Select, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CalendarPlus, Pencil, Trash2 } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router";
import { describeError, QueryError } from "../components/ErrorMessage";
import { toPresenceGame } from "../components/Feed";
import { useChangeMotion } from "../components/useChangeMotion";
import { useI18n } from "../i18n/I18nProvider";
import { formatDateTime, formatPlaytime } from "../lib/format";
import { api } from "../lib/ipc";
import { keys, useGames } from "../lib/queries";
import "../components/social.css";

const MAX_TITLE_CHARACTERS = 100;
const DURATIONS = [30, 60, 120, 180, 240, 360] as const;
const DEFAULT_DURATION = 120;
const RSVPS: Rsvp[] = ["going", "maybe", "not_going"];
const MILLISECONDS_PER_SECOND = 1000;

/** `datetime-local` wants local time without a zone: 2026-12-21T20:00. */
function toLocalInput(unixSeconds: number): string {
  const date = new Date(unixSeconds * MILLISECONDS_PER_SECOND);
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

function fromLocalInput(value: string): number | null {
  const time = new Date(value).getTime();
  return Number.isNaN(time) ? null : Math.floor(time / MILLISECONDS_PER_SECOND);
}

/** The next full hour, the usual start of a new event. */
function nextHour(): number {
  const date = new Date();
  date.setHours(date.getHours() + 1, 0, 0, 0);
  return Math.floor(date.getTime() / MILLISECONDS_PER_SECOND);
}

export function GroupEvents({ group }: { group: GroupDetail }) {
  const { t } = useI18n();
  const groupId = group.summary.id;
  const events = useQuery({
    queryKey: keys.groupEvents(groupId),
    queryFn: () => api.getGroupEvents(groupId),
  });
  const [editing, setEditing] = useState<GroupEvent | "new" | null>(null);
  return (
    <div className="social-panel flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto p-4">
      <Button
        variant="secondary"
        icon={CalendarPlus}
        className="self-start"
        onClick={() => setEditing("new")}
      >
        {t("action-plan-event")}
      </Button>
      {events.isPending && <Skeleton className="h-28" />}
      {events.isLoadingError && (
        <QueryError error={events.error} onRetry={() => void events.refetch()} />
      )}
      {events.data && events.data.length === 0 && (
        <p className="fade-in text-fg-muted">{t("events-none")}</p>
      )}
      {events.data && events.data.length > 0 && (
        <ul ref={arriveList} className="flex flex-col gap-3" aria-label={t("groups-tab-events")}>
          {events.data.map((event) => (
            <EventCard key={event.id} event={event} onEdit={() => setEditing(event)} />
          ))}
        </ul>
      )}
      {editing && (
        <EventDialog
          groupId={groupId}
          event={editing === "new" ? undefined : editing}
          onClose={() => setEditing(null)}
        />
      )}
    </div>
  );
}

function EventCard({ event, onEdit }: { event: GroupEvent; onEdit: () => void }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const games = useGames();
  const refresh = () => client.invalidateQueries({ queryKey: ["groups"] });
  const answer = useMutation({
    mutationFn: (rsvp: Rsvp | null) => api.answerGroupEvent(event.id, rsvp),
    onSuccess: refresh,
  });
  const remove = useMutation({
    mutationFn: () => api.deleteGroupEvent(event.id),
    onSuccess: refresh,
  });
  const libraryGame = event.game
    ? games.data?.find((game) => game.game_key === event.game?.game_key)
    : undefined;
  const error = answer.error ?? remove.error;
  const answersRef = useChangeMotion<HTMLParagraphElement>(
    `${event.going.length} ${event.maybe.length} ${event.not_going}`,
    "fade",
  );
  return (
    <li className="flex flex-col gap-3 rounded-lg border border-border p-4">
      <div className="flex items-start gap-3">
        <div className="min-w-0 flex-1">
          <p className="font-semibold text-fg">{event.title}</p>
          <p className="text-fg-muted text-sm">
            {formatDateTime(locale, event.starts_at)}
            {" · "}
            {formatPlaytime(locale, event.duration_minutes)}
          </p>
          {event.game &&
            (libraryGame ? (
              <Link
                to={`/game/${libraryGame.id}`}
                className="rounded-sm text-accent text-sm outline-none hover:underline focus-visible:ring-2 focus-visible:ring-focus"
              >
                {event.game.title}
              </Link>
            ) : (
              <p className="text-fg-muted text-sm">{event.game.title}</p>
            ))}
        </div>
        {event.can_edit && (
          <div className="flex gap-1">
            <Button variant="ghost" size="sm" icon={Pencil} onClick={onEdit}>
              {t("action-edit")}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              icon={Trash2}
              isLoading={remove.isPending}
              onClick={() => remove.mutate()}
            >
              {t("action-cancel-event")}
            </Button>
          </div>
        )}
      </div>
      <p ref={answersRef} className="text-fg-muted text-sm">
        {t("events-answers", {
          going: event.going.length,
          maybe: event.maybe.length,
          notGoing: event.not_going,
        })}
        {event.going.length > 0 &&
          ` · ${event.going.map((person) => person.display_name).join(", ")}`}
      </p>
      <fieldset className="flex flex-wrap gap-2">
        <legend className="sr-only">{t("events-your-answer")}</legend>
        {RSVPS.map((rsvp) => {
          const isChosen = event.my_rsvp === rsvp;
          return (
            <Button
              key={rsvp}
              variant={isChosen ? "secondary" : "ghost"}
              size="sm"
              aria-pressed={isChosen}
              className={cx(
                "relative after:pointer-events-none after:absolute after:-inset-px after:rounded-md after:border after:border-accent",
                "after:transition-[opacity,scale] after:duration-(--duration-slow) after:ease-(--ease-spring)",
                isChosen ? "after:scale-100 after:opacity-100" : "after:scale-90 after:opacity-0",
              )}
              disabled={answer.isPending}
              onClick={() => answer.mutate(isChosen ? null : rsvp)}
            >
              {t(`events-rsvp-${rsvp}`)}
            </Button>
          );
        })}
      </fieldset>
      {error && (
        <p role="alert" className="reveal-in text-danger text-sm">
          {describeError(t, error)}
        </p>
      )}
    </li>
  );
}

function EventDialog({
  groupId,
  event,
  onClose,
}: {
  groupId: number;
  event?: GroupEvent;
  onClose: () => void;
}) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const games = useGames();
  const [title, setTitle] = useState(event?.title ?? "");
  const [start, setStart] = useState(toLocalInput(event?.starts_at ?? nextHour()));
  const [duration, setDuration] = useState(String(event?.duration_minutes ?? DEFAULT_DURATION));
  const [gameKey, setGameKey] = useState(event?.game?.game_key ?? "");
  const startsAt = fromLocalInput(start);
  const save = useMutation({
    mutationFn: () => {
      const libraryGame = games.data?.find((game) => game.game_key === gameKey);
      const game = libraryGame
        ? toPresenceGame(libraryGame)
        : gameKey && event?.game?.game_key === gameKey
          ? event.game
          : null;
      const update = {
        title,
        game,
        starts_at: startsAt ?? 0,
        duration_minutes: Number(duration),
      };
      return event ? api.updateGroupEvent(event.id, update) : api.createGroupEvent(groupId, update);
    },
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: ["groups"] });
      onClose();
    },
  });
  const gameOptions = [
    { value: "", label: t("events-no-game") },
    ...(event?.game && !games.data?.some((game) => game.game_key === event.game?.game_key)
      ? [{ value: event.game.game_key, label: event.game.title }]
      : []),
    ...(games.data ?? []).map((game) => ({ value: game.game_key, label: game.title })),
  ];
  return (
    <Dialog
      isOpen
      title={event ? t("events-edit-title") : t("events-plan-title")}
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
            disabled={title.trim() === "" || startsAt === null}
            onClick={() => save.mutate()}
          >
            {event ? t("action-save") : t("action-plan-event")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <Field label={t("events-title")}>
          {(id) => (
            <Input
              id={id}
              value={title}
              maxLength={MAX_TITLE_CHARACTERS}
              onChange={(change) => setTitle(change.target.value)}
            />
          )}
        </Field>
        <Field label={t("events-start")}>
          {(id) => (
            <Input
              id={id}
              type="datetime-local"
              value={start}
              onChange={(change) => setStart(change.target.value)}
            />
          )}
        </Field>
        <Field label={t("events-length")}>
          {(id) => (
            <Select
              id={id}
              value={duration}
              onChange={setDuration}
              options={DURATIONS.map((minutes) => ({
                value: String(minutes),
                label: formatPlaytime(locale, minutes),
              }))}
            />
          )}
        </Field>
        <Field label={t("events-game")}>
          {(id) => <Select id={id} value={gameKey} onChange={setGameKey} options={gameOptions} />}
        </Field>
        <p className="text-fg-muted text-sm">{t("events-reminder-help")}</p>
        {save.isError && (
          <p role="alert" className="reveal-in text-danger">
            {describeError(t, save.error)}
          </p>
        )}
      </div>
    </Dialog>
  );
}
