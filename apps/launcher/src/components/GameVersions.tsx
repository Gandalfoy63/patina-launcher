import type { GameDetail } from "@patina/bindings/GameDetail";
import type { GameSource } from "@patina/bindings/GameSource";
import { Badge, Button, Field, Select, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleCheck, Download } from "lucide-react";
import { useI18n } from "../i18n/I18nProvider";
import { formatBytes } from "../lib/format";
import { api } from "../lib/ipc";
import { storeLabel } from "../lib/labels";
import { keys, useDepotStatus } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";

/** Between the game id and the build id of an extra version's source. */
const EXTRA_VERSION_SEPARATOR = "#";
const DEFAULT_COPY = "default";

function copyLabel(t: ReturnType<typeof useI18n>["t"], source: GameSource): string {
  const store = storeLabel(t, source.store);
  return source.version ? `${store} ${source.version}` : store;
}

/** Which installed copy to play, and older Depot builds to install beside it. */
export function GameVersions({ game }: { game: GameDetail }) {
  const { t } = useI18n();
  const installed = game.sources.filter((source) => source.is_installed && source.launch_kind);
  const mainDepot = game.sources.find(
    (source) => source.store === "depot" && !source.external_id.includes(EXTRA_VERSION_SEPARATOR),
  );
  const isLinked = useDepotStatus().data?.is_linked ?? false;
  return (
    <div className="flex max-w-xl flex-col gap-4">
      {installed.length > 1 && <CopyPicker game={game} installed={installed} />}
      {mainDepot && isLinked ? (
        <DepotBuilds game={game} depotGameId={mainDepot.external_id} />
      ) : (
        installed.length <= 1 && <p className="text-fg-muted text-sm">{t("versions-only-one")}</p>
      )}
    </div>
  );
}

function CopyPicker({ game, installed }: { game: GameDetail; installed: GameSource[] }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const gameId = game.summary.id;
  const save = useMutation({
    mutationFn: (sourceId: number | null) =>
      api.saveLaunchOptions(gameId, { ...game.launch_options, preferred_source_id: sourceId }),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.game(gameId) }),
  });
  const preferred = game.launch_options.preferred_source_id;
  return (
    <>
      <Field label={t("versions-play")} description={t("versions-play-hint")}>
        {(id) => (
          <Select
            id={id}
            value={preferred === null ? DEFAULT_COPY : String(preferred)}
            onChange={(value) => save.mutate(value === DEFAULT_COPY ? null : Number(value))}
            options={[
              { value: DEFAULT_COPY, label: t("versions-play-default") },
              ...installed.map((source) => ({
                value: String(source.id),
                label: copyLabel(t, source),
              })),
            ]}
          />
        )}
      </Field>
      {save.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, save.error)}
        </p>
      )}
    </>
  );
}

function DepotBuilds({ game, depotGameId }: { game: GameDetail; depotGameId: string }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const builds = useQuery({
    queryKey: keys.depotBuilds(depotGameId),
    queryFn: () => api.listDepotBuilds(depotGameId),
  });
  const install = useMutation({
    mutationFn: (buildId: string) => api.installDepotVersion(depotGameId, buildId),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.downloads }),
  });
  if (builds.isPending) return <Skeleton className="h-24" />;
  if (builds.isLoadingError) {
    return <QueryError error={builds.error} onRetry={() => void builds.refetch()} />;
  }
  const kept = new Set(
    game.sources
      .map((source) => source.external_id.split(EXTRA_VERSION_SEPARATOR)[1])
      .filter((build): build is string => Boolean(build)),
  );
  // The current build is the main copy; older ones can sit beside it.
  const older = builds.data.filter((build) => !build.is_current);
  return (
    <section aria-labelledby="depot-builds-heading" className="flex flex-col gap-3">
      <h3 id="depot-builds-heading" className="font-semibold text-fg">
        {t("versions-depot")}
      </h3>
      {older.length === 0 ? (
        <p className="text-fg-muted text-sm">{t("versions-depot-empty")}</p>
      ) : (
        <ul className="fade-in flex flex-col divide-y divide-border rounded-md border border-border">
          {older.map((build) => (
            <li key={build.id} className="flex min-h-16 flex-wrap items-center gap-3 p-3">
              <div className="min-w-0 flex-1">
                <p className="text-fg">{build.version ?? t("versions-unnamed")}</p>
                <p className="text-fg-muted text-sm tabular-nums">
                  {formatBytes(locale, build.size_bytes)}
                </p>
              </div>
              {kept.has(build.id) ? (
                <Badge tone="success" icon={CircleCheck} className="land-in">
                  {t("game-installed")}
                </Badge>
              ) : (
                <Button
                  variant="primary"
                  icon={Download}
                  isLoading={install.isPending && install.variables === build.id}
                  onClick={() => install.mutate(build.id)}
                >
                  {t("versions-install")}
                </Button>
              )}
            </li>
          ))}
        </ul>
      )}
      {install.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, install.error)}
        </p>
      )}
      {install.isSuccess && (
        <p className="reveal-in text-fg-muted text-sm">{t("versions-queued")}</p>
      )}
    </section>
  );
}
