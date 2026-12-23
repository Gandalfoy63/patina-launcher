import type { DisplayFilter } from "@patina/bindings/DisplayFilter";
import type { DisplayPreset } from "@patina/bindings/DisplayPreset";
import type { Settings } from "@patina/bindings/Settings";
import { Badge, Button, Checkbox, Select, Skeleton, Switch } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleCheck, Download } from "lucide-react";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { platformLabel } from "../lib/labels";
import { keys, useUpdateSettings } from "../lib/queries";
import { PlatformIcon } from "./BrandIcon";
import { describeError, QueryError } from "./ErrorMessage";

const PRESETS: DisplayPreset[] = ["none", "sharp", "crt", "handheld_lcd"];
const NO_FILTER: DisplayFilter = { preset: "none", has_frame: false };

/** Settings: one display filter per RetroArch platform, and the shader pack. */
export function DisplayFilterSettings({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const update = useUpdateSettings();
  const pack = useQuery({ queryKey: keys.shaderPack, queryFn: api.getShaderPackStatus });
  const install = useMutation({
    mutationFn: api.installShaderPack,
    onSuccess: (status) => client.setQueryData(keys.shaderPack, status),
  });
  const filterOf = (platform: string) =>
    settings.display_filters.find((entry) => entry.platform === platform)?.filter ?? NO_FILTER;
  const save = (
    platform: Settings["display_filters"][number]["platform"],
    filter: DisplayFilter,
  ) => {
    const others = settings.display_filters.filter((entry) => entry.platform !== platform);
    const display_filters = filter.preset === "none" ? others : [...others, { platform, filter }];
    update.mutate({ ...settings, display_filters });
    if (filter.preset !== "none" && pack.data?.is_available && !pack.data.is_installed) {
      install.mutate();
    }
  };

  return (
    <section aria-labelledby="display-filters-heading" className="flex max-w-2xl flex-col gap-3">
      <h3 id="display-filters-heading" className="font-semibold text-fg">
        {t("display-filters")}
      </h3>
      <p className="text-fg-muted">{t("display-filters-description")}</p>
      {pack.isPending && <Skeleton className="h-40" />}
      {pack.isLoadingError && <QueryError error={pack.error} onRetry={() => void pack.refetch()} />}
      {pack.data && !pack.data.is_available && (
        <p className="fade-in text-fg-muted text-sm">{t("display-filters-needs-retroarch")}</p>
      )}
      {pack.data?.is_available && (
        <>
          <div className="fade-in flex min-h-10 flex-wrap items-center gap-3">
            {pack.data.is_installed ? (
              <Badge
                tone="success"
                icon={CircleCheck}
                // Lands only when it answers the install, not on every visit.
                className={install.isSuccess ? "land-in" : undefined}
              >
                {t("display-filters-pack-installed")}
              </Badge>
            ) : (
              <Button
                icon={Download}
                isLoading={install.isPending}
                onClick={() => install.mutate()}
              >
                {t("display-filters-pack-install")}
              </Button>
            )}
          </div>
          <ul className="fade-in flex flex-col divide-y divide-border rounded-md border border-border">
            {pack.data.platforms.map((platform) => {
              const filter = filterOf(platform);
              return (
                <li key={platform} className="flex flex-wrap items-center gap-3 p-3">
                  <span className="flex min-w-40 flex-1 items-center gap-2 text-fg">
                    <PlatformIcon platform={platform} size={16} />
                    {platformLabel(t, platform)}
                  </span>
                  <Select
                    aria-label={t("display-filters-preset-for", {
                      platform: platformLabel(t, platform),
                    })}
                    value={filter.preset}
                    onChange={(value) =>
                      save(platform, { ...filter, preset: value as DisplayPreset })
                    }
                    options={PRESETS.map((preset) => ({
                      value: preset,
                      label: t(`display-preset-${preset}`),
                    }))}
                  />
                  <Checkbox
                    label={t("display-filters-frame")}
                    checked={filter.has_frame}
                    disabled={filter.preset === "none" || filter.preset === "sharp"}
                    onChange={(has_frame) => save(platform, { ...filter, has_frame })}
                  />
                </li>
              );
            })}
          </ul>
        </>
      )}
      {(update.isError || install.isError) && (
        <p role="alert" className="reveal-in text-danger">
          {describeError(t, update.error ?? install.error)}
        </p>
      )}
    </section>
  );
}

/** Game page: the platform's display filter, on or off for this game. */
export function GameDisplayFilter({ gameId }: { gameId: string }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const filter = useQuery({
    queryKey: keys.gameDisplayFilter(gameId),
    queryFn: () => api.getGameDisplayFilter(gameId),
  });
  const save = useMutation({
    mutationFn: (isEnabled: boolean) => api.setGameDisplayFilter(gameId, isEnabled),
    onSuccess: (data) => client.setQueryData(keys.gameDisplayFilter(gameId), data),
  });
  if (filter.isPending) return <Skeleton className="h-12 max-w-xl" />;
  if (filter.isLoadingError) {
    return <QueryError error={filter.error} onRetry={() => void filter.refetch()} />;
  }
  const data = filter.data;
  if (!data.is_supported || data.platform_filter.preset === "none") return null;
  return (
    <div className="fade-in max-w-xl">
      <Switch
        label={t("display-filter-game", {
          preset: t(`display-preset-${data.platform_filter.preset}`),
        })}
        description={t("display-filter-game-hint", { platform: platformLabel(t, data.platform) })}
        checked={save.isPending ? save.variables : data.is_enabled}
        disabled={save.isPending}
        onChange={(isEnabled) => save.mutate(isEnabled)}
      />
      {save.isError && (
        <p role="alert" className="reveal-in text-danger">
          {describeError(t, save.error)}
        </p>
      )}
    </div>
  );
}
