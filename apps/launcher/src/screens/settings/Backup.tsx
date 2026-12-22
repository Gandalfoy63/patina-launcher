import { Button } from "@patina/ui";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { open, save } from "@tauri-apps/plugin-dialog";
import { CircleCheck, FileDown, FileUp } from "lucide-react";
import { useI18n } from "../../i18n/I18nProvider";
import { api } from "../../lib/ipc";
import { ErrorLine, Reveal } from "./motion";

/** Export everything that is not a key to one file, and bring it back. */
export function Backup() {
  const { t } = useI18n();
  const client = useQueryClient();
  const exportBackup = useMutation({
    mutationFn: async () => {
      const day = new Date().toISOString().slice(0, 10);
      const path = await save({
        title: t("backup-export"),
        defaultPath: `patina-backup-${day}.zip`,
        filters: [{ name: t("backup-files"), extensions: ["zip"] }],
      });
      if (!path) return false;
      await api.exportBackup(path);
      return true;
    },
  });
  const importBackup = useMutation({
    mutationFn: async () => {
      const path = await open({
        multiple: false,
        title: t("backup-import"),
        filters: [{ name: t("backup-files"), extensions: ["zip"] }],
      });
      if (typeof path !== "string") return null;
      return api.importBackup(path);
    },
    // Games, profiles, settings and collections may all have changed.
    onSuccess: (summary) => summary && void client.invalidateQueries(),
  });
  const error = exportBackup.error ?? importBackup.error;
  const summary = importBackup.data;

  return (
    <div className="flex flex-col gap-6">
      <section aria-labelledby="export-heading" className="flex flex-col gap-3">
        <h3 id="export-heading" className="font-semibold text-fg">
          {t("backup-export")}
        </h3>
        <p className="max-w-prose text-fg-muted">{t("backup-export-help")}</p>
        <Button
          variant="secondary"
          icon={FileDown}
          className="self-start"
          isLoading={exportBackup.isPending}
          onClick={() => exportBackup.mutate()}
        >
          {t("action-export-backup")}
        </Button>
        <Reveal when={exportBackup.data === true}>
          <p className="flex items-center gap-2 text-fg">
            <CircleCheck aria-hidden size={16} className="land-in text-success" />
            {t("backup-exported")}
          </p>
        </Reveal>
      </section>

      <section aria-labelledby="import-heading" className="flex flex-col gap-3">
        <h3 id="import-heading" className="font-semibold text-fg">
          {t("backup-import")}
        </h3>
        <p className="max-w-prose text-fg-muted">{t("backup-import-help")}</p>
        <Button
          variant="secondary"
          icon={FileUp}
          className="self-start"
          isLoading={importBackup.isPending}
          onClick={() => importBackup.mutate()}
        >
          {t("action-import-backup")}
        </Button>
        <Reveal when={Boolean(summary)}>
          {summary && (
            <p className="flex items-center gap-2 text-fg">
              <CircleCheck aria-hidden size={16} className="land-in text-success" />
              {t("backup-imported", {
                games: summary.games,
                profiles: summary.profiles,
                sessions: summary.sessions,
                collections: summary.collections,
                edits: summary.edits,
              })}
            </p>
          )}
        </Reveal>
      </section>

      <ErrorLine error={error} />
    </div>
  );
}
