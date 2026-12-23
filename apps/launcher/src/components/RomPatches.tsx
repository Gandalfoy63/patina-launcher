import type { RomPatch } from "@patina/bindings/RomPatch";
import { Badge, Button, EmptyState, glideList, IconButton, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { FilePlus, Languages, Trash2 } from "lucide-react";
import { useI18n } from "../i18n/I18nProvider";
import { formatDate } from "../lib/format";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";

const PATCH_EXTENSIONS = ["ips", "bps", "ups", "xdelta", "vcdiff"];
const ORIGINAL = "original";

/** Fan translations and romhacks: attach a patch, pick the one to play. */
export function RomPatches({ gameId }: { gameId: string }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const patches = useQuery({
    queryKey: keys.romPatches(gameId),
    queryFn: () => api.listRomPatches(gameId),
  });
  const setList = (list: RomPatch[] | undefined) => {
    if (list) client.setQueryData(keys.romPatches(gameId), list);
  };
  const add = useMutation({
    mutationFn: async () => {
      const picked = await open({
        multiple: false,
        title: t("rom-patches-add"),
        filters: [{ name: t("rom-patches-filter"), extensions: PATCH_EXTENSIONS }],
      });
      if (typeof picked !== "string") return undefined;
      return api.addRomPatch(gameId, picked);
    },
    onSuccess: setList,
  });
  const choose = useMutation({
    mutationFn: (patchId: number | null) => api.setActiveRomPatch(gameId, patchId),
    onSuccess: (list) => {
      setList(list);
      void client.invalidateQueries({ queryKey: keys.quickResume(gameId) });
    },
  });
  const remove = useMutation({
    mutationFn: (patchId: number) => api.deleteRomPatch(gameId, patchId),
    onSuccess: setList,
  });
  const error = add.error ?? choose.error ?? remove.error;

  if (patches.isPending) return <Skeleton className="h-24 max-w-xl" />;
  if (patches.isLoadingError) {
    return <QueryError error={patches.error} onRetry={() => void patches.refetch()} />;
  }
  const activeId = patches.data.find((patch) => patch.is_active)?.id ?? null;
  return (
    <div className="flex max-w-xl flex-col gap-3">
      <p className="text-fg-muted text-sm">{t("rom-patches-description")}</p>
      {patches.data.length === 0 ? (
        <EmptyState icon={Languages} title={t("rom-patches-empty")} />
      ) : (
        <fieldset
          ref={glideList}
          className="flex flex-col divide-y divide-border rounded-md border border-border"
        >
          <legend className="sr-only">{t("rom-patches-play")}</legend>
          <label className="flex cursor-pointer items-center gap-3 p-3">
            <input
              type="radio"
              name={`rom-patch-${gameId}`}
              value={ORIGINAL}
              checked={activeId === null}
              disabled={choose.isPending}
              onChange={() => choose.mutate(null)}
              className="accent-accent"
            />
            <span className="text-fg">{t("rom-patches-original")}</span>
          </label>
          {patches.data.map((patch) => (
            <div key={patch.id} className="flex items-center gap-3 p-3">
              <label className="flex min-w-0 flex-1 cursor-pointer items-center gap-3">
                <input
                  type="radio"
                  name={`rom-patch-${gameId}`}
                  value={patch.id}
                  checked={patch.is_active}
                  disabled={choose.isPending}
                  onChange={() => choose.mutate(patch.id)}
                  className="accent-accent"
                />
                <span className="min-w-0">
                  <span className="block truncate text-fg">{patch.name}</span>
                  <span className="text-fg-subtle text-xs">
                    {t("rom-patches-added", { date: formatDate(locale, patch.added_at) })}
                  </span>
                </span>
              </label>
              <Badge tone="neutral">{patch.format.toUpperCase()}</Badge>
              <IconButton
                icon={Trash2}
                size="sm"
                label={t("rom-patches-delete", { name: patch.name })}
                isLoading={remove.isPending && remove.variables === patch.id}
                onClick={() => remove.mutate(patch.id)}
              />
            </div>
          ))}
        </fieldset>
      )}
      <div>
        <Button icon={FilePlus} isLoading={add.isPending} onClick={() => add.mutate()}>
          {t("rom-patches-add")}
        </Button>
      </div>
      {error && (
        <p role="alert" className="text-danger">
          {describeError(t, error)}
        </p>
      )}
    </div>
  );
}
