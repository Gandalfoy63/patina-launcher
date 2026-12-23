import { Button, Checkbox, Dialog, EmptyState, Field, Input, Skeleton } from "@patina/ui";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { FolderPlus, Plus } from "lucide-react";
import { useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { keys, useCollections } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";

const MAX_NAME_LENGTH = 60;

/** Puts a game in the profile's manual collections or takes it out. */
export function GameCollectionsDialog({
  gameId,
  isOpen,
  onClose,
}: {
  gameId: string;
  isOpen: boolean;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const client = useQueryClient();
  const collections = useCollections();
  const [name, setName] = useState("");
  // Returned to the mutations, so they stay pending until the list shows the change.
  const refresh = () => client.invalidateQueries({ queryKey: keys.collections });
  const toggle = useMutation({
    mutationFn: ({ id, isMember }: { id: string; isMember: boolean }) =>
      api.setCollectionMember(id, gameId, isMember),
    onSettled: refresh,
  });
  const create = useMutation({
    mutationFn: async () => {
      const id = await api.createCollection(name, null);
      await api.setCollectionMember(id, gameId, true);
    },
    onSuccess: () => setName(""),
    onSettled: refresh,
  });
  const manual = (collections.data ?? []).filter((collection) => !collection.filter);
  const error = toggle.error ?? create.error;

  return (
    <Dialog
      isOpen={isOpen}
      title={t("collections-for-game")}
      closeLabel={t("action-close")}
      onClose={onClose}
      footer={
        <Button variant="ghost" onClick={onClose}>
          {t("action-close")}
        </Button>
      }
    >
      <div className="flex flex-col gap-6">
        {collections.isPending && <Skeleton className="h-24" />}
        {collections.isLoadingError && (
          <QueryError error={collections.error} onRetry={() => void collections.refetch()} />
        )}
        {collections.data !== undefined && manual.length === 0 && (
          <EmptyState icon={FolderPlus} title={t("collections-empty")} />
        )}
        {manual.length > 0 && (
          <ul className="list-in flex flex-col gap-3">
            {manual.map((collection) => (
              <li key={collection.id}>
                <Checkbox
                  label={collection.name}
                  // The box answers the press at once; a failure puts it back.
                  checked={
                    toggle.isPending && toggle.variables.id === collection.id
                      ? toggle.variables.isMember
                      : collection.game_ids.includes(gameId)
                  }
                  disabled={toggle.isPending}
                  onChange={(isMember) => toggle.mutate({ id: collection.id, isMember })}
                />
              </li>
            ))}
          </ul>
        )}
        <div className="flex items-end gap-2">
          <Field label={t("collections-new")}>
            {(id) => (
              <Input
                id={id}
                value={name}
                maxLength={MAX_NAME_LENGTH}
                onChange={(event) => setName(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && name.trim()) create.mutate();
                }}
              />
            )}
          </Field>
          <Button
            variant="secondary"
            icon={Plus}
            isLoading={create.isPending}
            disabled={name.trim().length === 0}
            onClick={() => create.mutate()}
          >
            {t("action-create")}
          </Button>
        </div>
        {error && (
          <p role="alert" className="reveal-in text-danger">
            {describeError(t, error)}
          </p>
        )}
      </div>
    </Dialog>
  );
}
