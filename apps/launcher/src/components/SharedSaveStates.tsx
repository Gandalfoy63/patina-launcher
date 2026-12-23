import type { GameSaveStates } from "@patina/bindings/GameSaveStates";
import type { ReceivedSaveState } from "@patina/bindings/ReceivedSaveState";
import {
  Badge,
  Button,
  EmptyState,
  Field,
  glideList,
  IconButton,
  Input,
  Select,
  Skeleton,
} from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Download, Send, Trash2, TriangleAlert, Users } from "lucide-react";
import { useState } from "react";
import { type Translate, useI18n } from "../i18n/I18nProvider";
import { formatBytes, formatRelativeTime } from "../lib/format";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";

/** The Depot caps the note; the field stops there too. */
const MAX_NOTE_CHARS = 200;

function warnings(t: Translate, received: ReceivedSaveState): string[] {
  const found: string[] = [];
  if (received.is_other_emulator) found.push(t("save-states-other-emulator"));
  if (received.is_other_version) {
    found.push(t("save-states-other-version", { version: received.shared.emulator_version }));
  }
  if (received.is_other_rom) found.push(t("save-states-other-rom"));
  return found;
}

function SendForm({ gameId, states }: { gameId: string; states: GameSaveStates }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const people = useQuery({ queryKey: keys.people, queryFn: api.getPeople });
  const [fileName, setFileName] = useState("");
  const [friendId, setFriendId] = useState("");
  const [note, setNote] = useState("");
  const send = useMutation({
    mutationFn: (chosen: { file: string; friend: number }) =>
      api.sendSaveState(gameId, chosen.file, chosen.friend, note),
    onSuccess: () => {
      setNote("");
      void client.invalidateQueries({ queryKey: keys.gameSaveStates(gameId) });
    },
  });

  if (states.local.length === 0) {
    return <p className="text-fg-muted text-sm">{t("save-states-none-local")}</p>;
  }
  if (people.isPending) return <Skeleton className="h-10 max-w-xl" />;
  if (people.isLoadingError) {
    return <QueryError error={people.error} onRetry={() => void people.refetch()} />;
  }
  if (people.data.friends.length === 0) {
    return <p className="text-fg-muted text-sm">{t("save-states-no-friends")}</p>;
  }
  const chosenFile = fileName || states.local[0]?.file_name || "";
  const chosenFriend = friendId || String(people.data.friends[0]?.id ?? "");
  return (
    <form
      className="fade-in flex flex-col gap-3"
      onSubmit={(event) => {
        event.preventDefault();
        send.mutate({ file: chosenFile, friend: Number(chosenFriend) });
      }}
    >
      <div className="grid gap-3 sm:grid-cols-2">
        <Field label={t("save-states-file")}>
          {(id) => (
            <Select
              id={id}
              value={chosenFile}
              onChange={setFileName}
              options={states.local.map((local) => ({
                value: local.file_name,
                label: `${local.file_name} (${formatBytes(locale, local.size_bytes)})`,
              }))}
            />
          )}
        </Field>
        <Field label={t("save-states-friend")}>
          {(id) => (
            <Select
              id={id}
              value={chosenFriend}
              onChange={setFriendId}
              options={people.data.friends.map((friend) => ({
                value: String(friend.id),
                label: friend.display_name,
              }))}
            />
          )}
        </Field>
      </div>
      <Field label={t("save-states-note")}>
        {(id) => (
          <Input
            id={id}
            value={note}
            maxLength={MAX_NOTE_CHARS}
            placeholder={t("save-states-note-placeholder")}
            onChange={(event) => setNote(event.target.value)}
          />
        )}
      </Field>
      <div className="flex items-center gap-3">
        <Button type="submit" icon={Send} isLoading={send.isPending}>
          {t("save-states-send")}
        </Button>
        {send.isSuccess && (
          <span role="status" className="text-fg-muted text-sm">
            {t("save-states-sent")}
          </span>
        )}
      </div>
      {send.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, send.error)}
        </p>
      )}
    </form>
  );
}

/** Send a save state to a friend, and use the ones friends sent. */
export function SharedSaveStates({ gameId }: { gameId: string }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const states = useQuery({
    queryKey: keys.gameSaveStates(gameId),
    queryFn: () => api.getGameSaveStates(gameId),
  });
  const refresh = () => void client.invalidateQueries({ queryKey: keys.gameSaveStates(gameId) });
  const install = useMutation({
    mutationFn: (stateId: number) => api.installSaveState(gameId, stateId),
    onSuccess: refresh,
  });
  const remove = useMutation({
    mutationFn: (stateId: number) => api.deleteSaveState(stateId),
    onSuccess: refresh,
  });
  const error = install.error ?? remove.error;

  if (states.isPending) return <Skeleton className="h-32 max-w-xl" />;
  if (states.isLoadingError) {
    return <QueryError error={states.error} onRetry={() => void states.refetch()} />;
  }
  if (!states.data.is_supported) {
    return <p className="max-w-xl text-fg-muted text-sm">{t("save-states-unsupported")}</p>;
  }
  return (
    <div className="flex max-w-xl flex-col gap-4">
      <p className="text-fg-muted text-sm">{t("save-states-description")}</p>
      <SendForm gameId={gameId} states={states.data} />
      <h3 className="font-semibold text-fg">{t("save-states-received")}</h3>
      {states.data.received.length === 0 ? (
        <EmptyState icon={Users} title={t("save-states-empty")} />
      ) : (
        <ul
          ref={glideList}
          className="flex flex-col divide-y divide-border rounded-md border border-border"
        >
          {states.data.received.map((received) => {
            const found = warnings(t, received);
            const state = received.shared;
            return (
              <li key={state.id} className="flex flex-col gap-2 p-3">
                <div className="flex items-center gap-3">
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-fg">
                      {t("save-states-from", { name: state.sender.display_name })}
                    </p>
                    <p className="text-fg-subtle text-xs tabular-nums">
                      {formatRelativeTime(locale, state.created_at)} ·{" "}
                      {formatBytes(locale, state.size_bytes)}
                    </p>
                    {state.note && <p className="text-fg-muted text-sm">{state.note}</p>}
                  </div>
                  <Button
                    size="sm"
                    icon={Download}
                    disabled={received.is_other_emulator}
                    isLoading={install.isPending && install.variables === state.id}
                    onClick={() => install.mutate(state.id)}
                  >
                    {t("save-states-use")}
                  </Button>
                  <IconButton
                    icon={Trash2}
                    size="sm"
                    label={t("save-states-delete", { name: state.sender.display_name })}
                    isLoading={remove.isPending && remove.variables === state.id}
                    onClick={() => remove.mutate(state.id)}
                  />
                </div>
                {found.map((warning) => (
                  <Badge key={warning} tone="warning" icon={TriangleAlert}>
                    {warning}
                  </Badge>
                ))}
                {install.isSuccess && install.variables === state.id && (
                  <p role="status" className="text-fg-muted text-sm">
                    {t("save-states-installed", { file: install.data })}
                  </p>
                )}
              </li>
            );
          })}
        </ul>
      )}
      {states.data.sent.length > 0 && (
        <>
          <h3 className="font-semibold text-fg">{t("save-states-sent-list")}</h3>
          <ul
            ref={glideList}
            className="fade-in flex flex-col divide-y divide-border rounded-md border border-border"
          >
            {states.data.sent.map((state) => (
              <li key={state.id} className="flex items-center gap-3 p-3">
                <div className="min-w-0 flex-1">
                  <p className="truncate text-fg">
                    {t("save-states-to", { name: state.recipient.display_name })}
                  </p>
                  <p className="text-fg-subtle text-xs tabular-nums">
                    {formatRelativeTime(locale, state.created_at)}
                  </p>
                </div>
                <IconButton
                  icon={Trash2}
                  size="sm"
                  label={t("save-states-take-back", { name: state.recipient.display_name })}
                  isLoading={remove.isPending && remove.variables === state.id}
                  onClick={() => remove.mutate(state.id)}
                />
              </li>
            ))}
          </ul>
        </>
      )}
      {error && (
        <p role="alert" className="text-danger">
          {describeError(t, error)}
        </p>
      )}
    </div>
  );
}
