import type { PluginInfo } from "@patina/bindings/PluginInfo";
import { Badge, Button, Dialog, EmptyState, IconButton, Skeleton, Switch } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen, Puzzle, ShieldCheck, Trash2, TriangleAlert } from "lucide-react";
import { useState } from "react";
import { QueryError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import { api } from "../../lib/ipc";
import { keys } from "../../lib/queries";
import { ErrorLine, MotionList, Reveal, Swap } from "./motion";

const SKELETON_ROWS = 2;

/** Plugins: installed from a folder, off until their permissions are approved. */
export function PluginsSettings() {
  const { t } = useI18n();
  const client = useQueryClient();
  const plugins = useQuery({ queryKey: keys.plugins, queryFn: api.listPlugins });
  const [reviewing, setReviewing] = useState<PluginInfo | null>(null);
  const refresh = () => void client.invalidateQueries({ queryKey: keys.plugins });
  const install = useMutation({
    mutationFn: async () => {
      const folder = await open({ directory: true, title: t("plugins-install") });
      if (typeof folder !== "string") return null;
      return api.installPlugin(folder);
    },
    onSuccess: (installed) => {
      if (installed?.needs_approval) setReviewing(installed);
    },
    onSettled: refresh,
  });
  return (
    <div className="flex max-w-2xl flex-col gap-6">
      <p className="text-fg-muted">{t("plugins-hint")}</p>
      <Button
        variant="secondary"
        icon={FolderOpen}
        className="self-start"
        isLoading={install.isPending}
        onClick={() => install.mutate()}
      >
        {t("plugins-install")}
      </Button>
      <ErrorLine error={install.error} />
      {plugins.isPending && (
        <div className="flex flex-col gap-3" aria-busy="true">
          {Array.from({ length: SKELETON_ROWS }, (_, index) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
            <Skeleton key={index} className="h-20" />
          ))}
        </div>
      )}
      {plugins.isLoadingError && (
        <QueryError error={plugins.error} onRetry={() => void plugins.refetch()} />
      )}
      {plugins.data !== undefined && plugins.data.length === 0 && (
        <EmptyState
          icon={Puzzle}
          title={t("plugins-empty-title")}
          description={t("plugins-empty-description")}
        />
      )}
      {plugins.data !== undefined && plugins.data.length > 0 && (
        <MotionList className="flex flex-col gap-3">
          {plugins.data.map((plugin) => (
            <PluginRow key={plugin.id} plugin={plugin} onReview={() => setReviewing(plugin)} />
          ))}
        </MotionList>
      )}
      {reviewing && (
        <ApproveDialog
          plugin={reviewing}
          onClose={() => {
            setReviewing(null);
            refresh();
          }}
        />
      )}
    </div>
  );
}

function PluginRow({ plugin, onReview }: { plugin: PluginInfo; onReview: () => void }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const refresh = () => void client.invalidateQueries({ queryKey: keys.plugins });
  const toggle = useMutation({
    mutationFn: (isEnabled: boolean) => api.setPluginEnabled(plugin.id, isEnabled),
    onSettled: refresh,
  });
  const remove = useMutation({
    mutationFn: () => api.removePlugin(plugin.id),
    onSettled: refresh,
  });
  const error = toggle.error ?? remove.error;
  return (
    <li className="flex flex-col gap-3 rounded-md border border-border bg-surface p-4">
      <div className="flex items-start justify-between gap-3">
        <div className="flex flex-col gap-1">
          <span className="font-semibold text-fg">
            {plugin.name} <span className="font-normal text-fg-muted">{plugin.version}</span>
          </span>
          <span className="text-fg-muted text-sm">{t(`plugins-kind-${plugin.kind}`)}</span>
          {plugin.description && <p className="text-fg-muted text-sm">{plugin.description}</p>}
        </div>
        <IconButton
          icon={Trash2}
          label={t("plugins-remove", { name: plugin.name })}
          size="sm"
          disabled={remove.isPending}
          onClick={() => remove.mutate()}
        />
      </div>
      <Swap
        id={plugin.needs_approval ? "review" : "ready"}
        as="div"
        arrival="fade-in"
        className="block"
      >
        {plugin.needs_approval ? (
          <div className="flex flex-wrap items-center gap-3">
            <Badge tone="warning" icon={TriangleAlert}>
              {t("plugins-needs-approval")}
            </Badge>
            <Button variant="secondary" icon={ShieldCheck} onClick={onReview}>
              {t("plugins-review")}
            </Button>
          </div>
        ) : (
          <Switch
            icon={Puzzle}
            label={t("plugins-enabled")}
            checked={plugin.is_enabled}
            disabled={toggle.isPending}
            onChange={(checked) => toggle.mutate(checked)}
          />
        )}
      </Swap>
      <Reveal when={Boolean(plugin.last_error)}>
        <p className="flex items-start gap-2 text-fg-muted text-sm">
          <TriangleAlert aria-hidden size={16} className="mt-0.5 shrink-0 text-warning" />
          {t("plugins-last-error", { error: plugin.last_error ?? "" })}
        </p>
      </Reveal>
      <ErrorLine error={error} />
    </li>
  );
}

/** Lists exactly what the plugin may reach before it runs for the first time. */
function ApproveDialog({ plugin, onClose }: { plugin: PluginInfo; onClose: () => void }) {
  const { t } = useI18n();
  const approve = useMutation({
    mutationFn: () => api.approvePlugin(plugin.id),
    onSuccess: onClose,
  });
  const hasNoAccess = plugin.hosts.length === 0 && plugin.launch_schemes.length === 0;
  return (
    <Dialog
      isOpen
      title={t("plugins-approve-title", { name: plugin.name })}
      closeLabel={t("action-cancel")}
      onClose={onClose}
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("action-cancel")}
          </Button>
          <Button
            variant="secondary"
            icon={ShieldCheck}
            isLoading={approve.isPending}
            onClick={() => approve.mutate()}
          >
            {t("plugins-approve")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <p className="text-fg-muted">{t("plugins-approve-hint")}</p>
        {hasNoAccess && <p className="text-fg">{t("plugins-no-access")}</p>}
        {plugin.hosts.length > 0 && (
          <section aria-labelledby="plugin-hosts" className="flex flex-col gap-2">
            <h3 id="plugin-hosts" className="font-semibold text-fg">
              {t("plugins-hosts")}
            </h3>
            <ul className="flex flex-col gap-1">
              {plugin.hosts.map((host) => (
                <li key={host} className="font-mono text-fg text-sm">
                  {host}
                </li>
              ))}
            </ul>
          </section>
        )}
        {plugin.launch_schemes.length > 0 && (
          <section aria-labelledby="plugin-schemes" className="flex flex-col gap-2">
            <h3 id="plugin-schemes" className="font-semibold text-fg">
              {t("plugins-launch-schemes")}
            </h3>
            <ul className="flex flex-col gap-1">
              {plugin.launch_schemes.map((scheme) => (
                <li key={scheme} className="font-mono text-fg text-sm">
                  {scheme}://
                </li>
              ))}
            </ul>
          </section>
        )}
        <ErrorLine error={approve.error} />
      </div>
    </Dialog>
  );
}
