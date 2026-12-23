import type { GamePorts } from "@patina/bindings/GamePorts";
import type { PortInfo } from "@patina/bindings/PortInfo";
import { Badge, Button, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleCheck, Download, ExternalLink, Sparkles, Trash2 } from "lucide-react";
import { Link } from "react-router";
import { useI18n } from "../i18n/I18nProvider";
import { formatDate } from "../lib/format";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";

function PortRow({ gameId, port, ports }: { gameId: string; port: PortInfo; ports: GamePorts }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const applied = (next: GamePorts) => {
    client.setQueryData(keys.gamePorts(gameId), next);
    void client.invalidateQueries({ queryKey: keys.game(gameId) });
    void client.invalidateQueries({ queryKey: keys.games });
  };
  const install = useMutation({
    mutationFn: () => api.installNativePort(gameId, port.id),
    onSuccess: applied,
  });
  const remove = useMutation({
    mutationFn: () => api.uninstallNativePort(gameId, port.id),
    onSuccess: applied,
  });
  const error = install.error ?? remove.error;
  return (
    <li className="flex flex-col gap-2 p-3">
      <div className="flex flex-wrap items-center gap-3">
        <div className="min-w-0 flex-1">
          <p className="text-fg">{port.name}</p>
          <a
            href={`https://github.com/${port.repository}`}
            target="_blank"
            rel="noreferrer"
            className="inline-flex items-center gap-1 text-accent text-xs hover:underline"
          >
            {port.repository}
            <ExternalLink aria-hidden size={12} />
          </a>
        </div>
        {port.installed ? (
          <>
            <Badge tone="success" icon={CircleCheck} className="land-in">
              {t("ports-installed", {
                version: port.installed.version,
                date: formatDate(locale, port.installed.installed_at),
              })}
            </Badge>
            <Button
              variant="secondary"
              size="sm"
              isLoading={install.isPending}
              disabled={!ports.is_enabled || !port.is_available_here}
              onClick={() => install.mutate()}
            >
              {t("ports-update")}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              icon={Trash2}
              isLoading={remove.isPending}
              onClick={() => remove.mutate()}
            >
              {t("ports-uninstall")}
            </Button>
          </>
        ) : (
          <Button
            variant="primary"
            size="sm"
            icon={Download}
            isLoading={install.isPending}
            disabled={!ports.is_enabled || !port.is_available_here || !ports.rom_path}
            onClick={() => install.mutate()}
          >
            {t("ports-install")}
          </Button>
        )}
      </div>
      <p className="text-fg-muted text-sm">{port.rom_note}</p>
      {!port.is_available_here && <p className="text-fg-subtle text-sm">{t("ports-not-here")}</p>}
      {port.installed && port.rom_step === "pick_in_port" && ports.rom_path && (
        <p className="text-fg-muted text-sm">
          {t("ports-pick-rom")}{" "}
          <span className="break-all font-mono text-fg">{ports.rom_path}</span>
        </p>
      )}
      {error && (
        <p role="alert" className="text-danger">
          {describeError(t, error)}
        </p>
      )}
    </li>
  );
}

/** Ports built from decompilation projects that replace this game. */
export function NativePorts({ gameId }: { gameId: string }) {
  const { t } = useI18n();
  const ports = useQuery({
    queryKey: keys.gamePorts(gameId),
    queryFn: () => api.getGamePorts(gameId),
  });
  if (ports.isPending) return <Skeleton className="h-16 max-w-xl" />;
  if (ports.isLoadingError) {
    return <QueryError error={ports.error} onRetry={() => void ports.refetch()} />;
  }
  if (ports.data.ports.length === 0) return null;
  return (
    <section aria-labelledby="ports-heading" className="flex max-w-2xl flex-col gap-3">
      <div className="flex items-center gap-3">
        <h2 id="ports-heading" className="font-semibold text-fg text-lg">
          {t("section-ports")}
        </h2>
        <Badge tone="info" icon={Sparkles}>
          {t("ports-available")}
        </Badge>
      </div>
      <p className="text-fg-muted text-sm">{t("ports-description")}</p>
      {!ports.data.is_enabled && (
        <p className="text-fg-muted text-sm">
          {t("ports-turned-off")}{" "}
          <Link to="/settings?tab=emulators" className="text-accent hover:underline">
            {t("ports-open-settings")}
          </Link>
        </p>
      )}
      {ports.data.is_enabled && !ports.data.rom_path && (
        <p className="text-fg-muted text-sm">{t("ports-no-rom")}</p>
      )}
      <ul className="flex flex-col divide-y divide-border rounded-md border border-border">
        {ports.data.ports.map((port) => (
          <PortRow key={port.id} gameId={gameId} port={port} ports={ports.data} />
        ))}
      </ul>
    </section>
  );
}
