import { Button, EmptyState, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { FileCheck, FileUp, Trash2 } from "lucide-react";
import { describeError, QueryError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import { formatDate } from "../../lib/format";
import { api } from "../../lib/ipc";
import { keys } from "../../lib/queries";
import { MotionList } from "./motion";

/** No-Intro and Redump DAT files: ROMs whose hash is listed get a Verified badge. */
export function DatFiles() {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const dats = useQuery({ queryKey: keys.dats, queryFn: api.listDats });
  const setDats = (list: Awaited<ReturnType<typeof api.listDats>>) =>
    client.setQueryData(keys.dats, list);
  const add = useMutation({
    mutationFn: async () => {
      const picked = await open({
        multiple: false,
        title: t("action-import-dat"),
        filters: [{ name: t("dat-files-filter"), extensions: ["dat", "xml", "zip"] }],
      });
      if (typeof picked !== "string") return undefined;
      return api.importDat(picked);
    },
    onSuccess: (list) => list && setDats(list),
  });
  const remove = useMutation({ mutationFn: api.removeDat, onSuccess: setDats });

  return (
    <div className="flex flex-col gap-4">
      <h3 className="font-semibold text-fg">{t("dat-files-title")}</h3>
      <p className="text-fg-muted">{t("dat-files-description")}</p>
      {dats.isPending && <Skeleton className="h-16" />}
      {dats.isLoadingError && <QueryError error={dats.error} onRetry={() => void dats.refetch()} />}
      {dats.data?.length === 0 && <EmptyState icon={FileCheck} title={t("dat-files-empty")} />}
      {dats.data && dats.data.length > 0 && (
        <MotionList className="fade-in flex flex-col gap-2">
          {dats.data.map((dat) => (
            <li
              key={dat.id}
              className="flex items-center gap-3 rounded-md border border-border bg-surface p-3"
            >
              <div className="min-w-0 flex-1">
                <p className="truncate text-fg">{dat.system}</p>
                <p className="mt-1 truncate text-fg-subtle text-xs tabular-nums">
                  {t("dat-file-details", {
                    count: Number(dat.entry_count),
                    date: formatDate(locale, Number(dat.imported_at)),
                  })}
                </p>
              </div>
              <Button
                variant="ghost"
                size="sm"
                icon={Trash2}
                isLoading={remove.isPending && remove.variables === dat.id}
                onClick={() => remove.mutate(dat.id)}
              >
                {t("action-remove")}
              </Button>
            </li>
          ))}
        </MotionList>
      )}
      <div className="flex items-center gap-3">
        <Button
          variant="secondary"
          icon={FileUp}
          isLoading={add.isPending}
          onClick={() => add.mutate()}
        >
          {t("action-import-dat")}
        </Button>
        {(add.isError || remove.isError) && (
          <span role="alert" className="reveal-in text-danger">
            {describeError(t, add.error ?? remove.error)}
          </span>
        )}
      </div>
    </div>
  );
}
