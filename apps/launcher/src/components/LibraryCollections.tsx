import type { Collection } from "@patina/bindings/Collection";
import type { SmartFilter } from "@patina/bindings/SmartFilter";
import { Button, Dialog, Field, IconButton, Input, Select } from "@patina/ui";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Folder, ListFilter, Pencil, Save, Trash2 } from "lucide-react";
import { useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import { describeError } from "./ErrorMessage";

const MAX_NAME_LENGTH = 60;

export function isSameFilter(left: SmartFilter, right: SmartFilter): boolean {
  return (
    left.installed === right.installed &&
    left.store === right.store &&
    left.platform === right.platform &&
    (left.query ?? "") === (right.query ?? "")
  );
}

/**
 * The collection picker of the Library filter bar. Choosing a smart
 * collection loads its filters; choosing a manual one shows its games.
 */
export function LibraryCollections({
  collections,
  selected,
  current,
  hasFilters,
  onSelect,
}: {
  collections: Collection[];
  selected: Collection | null;
  current: SmartFilter;
  hasFilters: boolean;
  onSelect: (collection: Collection | null) => void;
}) {
  const { t } = useI18n();
  const client = useQueryClient();
  const [dialog, setDialog] = useState<"save" | "rename" | "delete" | null>(null);
  const [name, setName] = useState("");
  const refresh = () => void client.invalidateQueries({ queryKey: keys.collections });
  const close = () => {
    setDialog(null);
    setName("");
  };
  const save = useMutation({
    mutationFn: () => api.createCollection(name, current),
    onSuccess: close,
    onSettled: refresh,
  });
  const rename = useMutation({
    mutationFn: (id: string) => api.renameCollection(id, name),
    onSuccess: close,
    onSettled: refresh,
  });
  const remove = useMutation({
    mutationFn: (id: string) => api.deleteCollection(id),
    onSuccess: () => {
      close();
      onSelect(null);
    },
    onSettled: refresh,
  });
  const canSave = hasFilters && selected === null;
  const error = save.error ?? rename.error ?? remove.error;
  const nameField = (onEnter: () => void) => (
    <Field label={t("collection-name")}>
      {(id) => (
        <Input
          id={id}
          value={name}
          maxLength={MAX_NAME_LENGTH}
          data-autofocus
          onChange={(event) => setName(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && name.trim()) onEnter();
          }}
        />
      )}
    </Field>
  );
  const errorLine = error && (
    <p role="alert" className="reveal-in mt-4 text-danger">
      {describeError(t, error)}
    </p>
  );

  return (
    <>
      {collections.length > 0 && (
        <Select
          aria-label={t("filter-collection-label")}
          value={selected?.id ?? ""}
          onChange={(value) =>
            onSelect(collections.find((collection) => collection.id === value) ?? null)
          }
          options={[
            { value: "", label: t("filter-all-collections") },
            ...collections.map((collection) => ({
              value: collection.id,
              label: collection.name,
              icon: collection.filter ? (
                <ListFilter aria-hidden size={14} />
              ) : (
                <Folder aria-hidden size={14} />
              ),
            })),
          ]}
        />
      )}
      {canSave && (
        <Button variant="ghost" icon={Save} className="fade-in" onClick={() => setDialog("save")}>
          {t("action-save-filters")}
        </Button>
      )}
      {selected && (
        <>
          <IconButton
            icon={Pencil}
            label={t("action-rename-collection")}
            variant="ghost"
            className="fade-in"
            onClick={() => {
              setName(selected.name);
              setDialog("rename");
            }}
          />
          <IconButton
            icon={Trash2}
            label={t("action-delete-collection")}
            variant="ghost"
            className="fade-in"
            onClick={() => setDialog("delete")}
          />
        </>
      )}

      <Dialog
        isOpen={dialog === "save"}
        title={t("collection-save-title")}
        closeLabel={t("action-cancel")}
        onClose={close}
        footer={
          <>
            <Button variant="ghost" onClick={close}>
              {t("action-cancel")}
            </Button>
            <Button
              isLoading={save.isPending}
              disabled={name.trim().length === 0}
              onClick={() => save.mutate()}
            >
              {t("action-save")}
            </Button>
          </>
        }
      >
        <p className="mb-4 text-fg-muted">{t("collection-save-help")}</p>
        {nameField(() => save.mutate())}
        {errorLine}
      </Dialog>

      <Dialog
        isOpen={dialog === "rename" && selected !== null}
        title={t("action-rename-collection")}
        closeLabel={t("action-cancel")}
        onClose={close}
        footer={
          <>
            <Button variant="ghost" onClick={close}>
              {t("action-cancel")}
            </Button>
            <Button
              isLoading={rename.isPending}
              disabled={name.trim().length === 0}
              onClick={() => selected && rename.mutate(selected.id)}
            >
              {t("action-rename")}
            </Button>
          </>
        }
      >
        {nameField(() => selected && rename.mutate(selected.id))}
        {errorLine}
      </Dialog>

      <Dialog
        isOpen={dialog === "delete" && selected !== null}
        title={t("collection-delete-title", { name: selected?.name ?? "" })}
        closeLabel={t("action-cancel")}
        onClose={close}
        footer={
          <>
            <Button variant="ghost" onClick={close}>
              {t("action-cancel")}
            </Button>
            <Button
              variant="danger"
              icon={Trash2}
              isLoading={remove.isPending}
              onClick={() => selected && remove.mutate(selected.id)}
            >
              {t("action-delete")}
            </Button>
          </>
        }
      >
        <p className="text-fg-muted">{t("collection-delete-help")}</p>
        {errorLine}
      </Dialog>
    </>
  );
}
