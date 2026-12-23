import type { DriveGame } from "@patina/bindings/DriveGame";
import { Badge, Button, Field, Select } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { CircleCheck, Download, FolderOpen, Usb } from "lucide-react";
import { useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { formatBytes } from "../lib/format";
import { api } from "../lib/ipc";
import { platformLabel } from "../lib/labels";
import { keys } from "../lib/queries";
import { describeError } from "./ErrorMessage";

/** Installs a game copied to a USB drive or network share by another PC, checked file by file. */
export function InstallFromDrive() {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const folders = useQuery({ queryKey: keys.folders, queryFn: api.listLibraryFolders });
  const [picked, setPicked] = useState<{ folder: string; game: DriveGame } | null>(null);
  const [target, setTarget] = useState<number | null>(null);
  const choose = useMutation({
    mutationFn: async () => {
      const folder = await open({ directory: true, multiple: false, title: t("drive-choose") });
      if (typeof folder !== "string") return null;
      return { folder, game: await api.inspectDriveGame(folder) };
    },
    onSuccess: (result) => {
      if (result) setPicked(result);
      install.reset();
    },
  });
  const install = useMutation({
    mutationFn: ({ folder, folderId }: { folder: string; folderId: number }) =>
      api.installFromDrive(folder, folderId),
    onSuccess: () => {
      setPicked(null);
      void client.invalidateQueries({ queryKey: keys.games });
      void client.invalidateQueries({ queryKey: keys.folders });
    },
  });
  const available = folders.data?.filter((folder) => folder.is_available) ?? [];
  const chosen = target ?? available[0]?.id ?? null;
  const error = choose.error ?? install.error ?? folders.error;

  return (
    <section aria-labelledby="install-from-drive-heading" className="flex flex-col gap-3">
      <h3 id="install-from-drive-heading" className="font-semibold text-fg">
        {t("drive-heading")}
      </h3>
      <p className="text-fg-muted text-sm">{t("drive-description")}</p>
      <Button
        variant="secondary"
        icon={FolderOpen}
        className="self-start"
        isLoading={choose.isPending}
        disabled={install.isPending}
        onClick={() => choose.mutate()}
      >
        {t("drive-choose")}
      </Button>
      {picked && (
        <div
          key={picked.folder}
          className="reveal-in flex flex-col gap-3 rounded-md border border-border p-3"
        >
          <div className="flex flex-wrap items-center gap-3">
            <Usb aria-hidden size={16} className="text-fg-muted" />
            <span className="font-semibold text-fg">{picked.game.title}</span>
            <span className="text-fg-muted text-sm">
              {platformLabel(t, picked.game.platform)}
              {picked.game.version ? `, ${picked.game.version}` : ""}
            </span>
            <span className="text-fg-muted text-sm tabular-nums">
              {t("drive-files", {
                count: picked.game.files,
                size: formatBytes(locale, picked.game.size_bytes),
              })}
            </span>
            {picked.game.is_installed && (
              <Badge tone="success" icon={CircleCheck}>
                {t("drive-already-installed")}
              </Badge>
            )}
          </div>
          <p className="break-all font-mono text-fg-muted text-xs">{picked.folder}</p>
          {!picked.game.is_installed && available.length > 0 && (
            <form
              className="flex flex-wrap items-end gap-2"
              onSubmit={(event) => {
                event.preventDefault();
                if (chosen !== null) install.mutate({ folder: picked.folder, folderId: chosen });
              }}
            >
              <Field label={t("drive-install-in")} className="min-w-64 flex-1">
                {(id) => (
                  <Select
                    id={id}
                    value={String(chosen)}
                    onChange={(value) => setTarget(Number(value))}
                    options={available.map((folder) => ({
                      value: String(folder.id),
                      label: folder.path,
                    }))}
                  />
                )}
              </Field>
              <Button type="submit" icon={Download} isLoading={install.isPending}>
                {t("action-install")}
              </Button>
            </form>
          )}
          {!picked.game.is_installed && folders.data !== undefined && available.length === 0 && (
            <p className="text-fg-muted">{t("drive-no-library-folder")}</p>
          )}
          {install.isPending && (
            <p role="status" className="reveal-in text-fg-muted text-sm">
              {t("drive-installing")}
            </p>
          )}
        </div>
      )}
      {install.isSuccess && (
        <p role="status" className="reveal-in text-fg-muted text-sm">
          {t("drive-installed")}
        </p>
      )}
      {error && (
        <p role="alert" className="reveal-in text-danger">
          {describeError(t, error)}
        </p>
      )}
    </section>
  );
}
