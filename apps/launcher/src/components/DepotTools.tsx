import type { DepotTool } from "@patina/bindings/DepotTool";
import { Button, Skeleton } from "@patina/ui";
import { useMutation, useQuery } from "@tanstack/react-query";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { Download, FolderOpen, Wrench } from "lucide-react";
import { useI18n } from "../i18n/I18nProvider";
import { formatBytes } from "../lib/format";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";

/** The tools the linked Depot offers. Nothing shows when it has none. */
export function DepotTools() {
  const { t } = useI18n();
  const tools = useQuery({ queryKey: keys.depotTools, queryFn: api.getDepotTools });
  if (tools.isPending) return <Skeleton className="h-24" />;
  if (tools.data?.length === 0) return null;
  return (
    <section aria-labelledby="tools-heading" className="flex flex-col gap-3">
      <div>
        <h2 id="tools-heading" className="font-semibold text-fg">
          {t("tools-title")}
        </h2>
        <p className="text-fg-muted text-sm">{t("tools-description")}</p>
      </div>
      {tools.isLoadingError && (
        <QueryError error={tools.error} onRetry={() => void tools.refetch()} />
      )}
      {tools.data && (
        <ul className="flex flex-col divide-y divide-border rounded-lg border border-border">
          {tools.data.map((tool) => (
            <ToolRow key={tool.id} tool={tool} />
          ))}
        </ul>
      )}
    </section>
  );
}

function ToolRow({ tool }: { tool: DepotTool }) {
  const { locale, t } = useI18n();
  const download = useMutation({ mutationFn: () => api.downloadDepotTool(tool.id) });
  const path = download.data;
  return (
    <li className="flex flex-wrap items-center gap-4 px-4 py-3">
      <Wrench aria-hidden size={18} className="shrink-0 text-fg-muted" />
      <div className="min-w-0 flex-1">
        <p className="truncate text-fg">{tool.name}</p>
        <p className="text-fg-muted text-sm tabular-nums">{formatBytes(locale, tool.size_bytes)}</p>
        {download.isError && (
          <p role="alert" className="reveal-in text-danger text-sm">
            {describeError(t, download.error)}
          </p>
        )}
      </div>
      {path ? (
        <Button variant="secondary" icon={FolderOpen} onClick={() => void revealItemInDir(path)}>
          {t("tools-open-folder")}
        </Button>
      ) : (
        <Button
          variant="secondary"
          icon={Download}
          isLoading={download.isPending}
          onClick={() => download.mutate()}
        >
          {t("tools-download")}
        </Button>
      )}
    </li>
  );
}
