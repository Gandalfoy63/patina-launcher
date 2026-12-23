import type { Accent } from "@patina/bindings/Accent";
import type { Settings } from "@patina/bindings/Settings";
import type { ThemeBase } from "@patina/bindings/ThemeBase";
import { Button, cx, Field, IconButton, Select, Skeleton, Switch } from "@patina/ui";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Check,
  FileUp,
  Focus,
  FolderClosed,
  LayoutGrid,
  Palette,
  SunMoon,
  Trash2,
  Wind,
} from "lucide-react";
import { QueryError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import { api } from "../../lib/ipc";
import { keys, useThemes, useUpdateSettings } from "../../lib/queries";
import { crossFadeTheme, ErrorLine, MotionList } from "./motion";

const BASES: ThemeBase[] = ["dark", "light", "high_contrast"];
const ACCENTS: Accent[] = ["sky", "violet", "rose", "teal"];

/** Theme, accent, imported themes and grid density. */
export function Appearance({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const update = useUpdateSettings();
  const themes = useThemes();
  const change = (patch: Partial<Settings>) => update.mutate({ ...settings, ...patch });
  const changeColours = (patch: Partial<Settings>) => {
    crossFadeTheme();
    change(patch);
  };
  const importTheme = useMutation({
    mutationFn: async () => {
      const picked = await open({
        multiple: false,
        title: t("appearance-import-theme"),
        filters: [{ name: t("appearance-theme-files"), extensions: ["css"] }],
      });
      if (typeof picked !== "string") return null;
      return api.importTheme(picked);
    },
    onSuccess: (theme) => theme && change({ custom_theme_id: theme.id }),
    onSettled: () => void client.invalidateQueries({ queryKey: keys.themes }),
  });
  const removeTheme = useMutation({
    mutationFn: async (themeId: string) => {
      if (settings.custom_theme_id === themeId) {
        crossFadeTheme();
        await update.mutateAsync({ ...settings, custom_theme_id: null });
      }
      await api.deleteTheme(themeId);
    },
    onSettled: () => void client.invalidateQueries({ queryKey: keys.themes }),
  });
  const error = update.error ?? importTheme.error ?? removeTheme.error;

  return (
    <div className="flex flex-col gap-6">
      <Field icon={SunMoon} label={t("appearance-theme")}>
        {(id) => (
          <Select
            id={id}
            value={settings.theme}
            onChange={(value) => changeColours({ theme: value as ThemeBase })}
            options={BASES.map((base) => ({ value: base, label: t(`appearance-theme-${base}`) }))}
          />
        )}
      </Field>

      <fieldset className="flex flex-col gap-2">
        <legend className="mb-2 text-fg">{t("appearance-accent")}</legend>
        <div className="flex flex-wrap gap-2">
          {ACCENTS.map((accent) => {
            const isChosen = settings.accent === accent;
            return (
              <Button
                key={accent}
                variant={isChosen ? "secondary" : "ghost"}
                aria-pressed={isChosen}
                onClick={() => {
                  if (!isChosen) changeColours({ accent });
                }}
              >
                <span
                  aria-hidden
                  data-accent-swatch={accent}
                  className="inline-flex size-4 items-center justify-center rounded-sm"
                >
                  {/* Always there, so the check lands on the new accent and leaves the old one. */}
                  <Check
                    size={12}
                    className={cx(
                      "text-on-accent transition-transform duration-(--motion-pop) ease-(--ease-spring)",
                      !isChosen && "scale-0",
                    )}
                  />
                </span>
                {t(`appearance-accent-${accent}`)}
              </Button>
            );
          })}
        </div>
        <p className="text-fg-subtle text-sm">{t("appearance-accent-help")}</p>
      </fieldset>

      <Field icon={LayoutGrid} label={t("setting-grid-density")}>
        {(id) => (
          <Select
            id={id}
            value={settings.grid_density}
            onChange={(value) => change({ grid_density: value as Settings["grid_density"] })}
            options={[
              { value: "comfortable", label: t("density-comfortable") },
              { value: "compact", label: t("density-compact") },
            ]}
          />
        )}
      </Field>

      <Switch
        icon={FolderClosed}
        label={t("setting-hide-games-without-art")}
        description={t("setting-hide-games-without-art-help")}
        checked={settings.hide_games_without_art}
        onChange={(checked) => change({ hide_games_without_art: checked })}
      />

      <Switch
        icon={Focus}
        label={t("setting-sharp-pictures")}
        description={t("setting-sharp-pictures-help")}
        checked={settings.sharp_pictures}
        onChange={(checked) => change({ sharp_pictures: checked })}
      />

      <Switch
        icon={Wind}
        label={t("settings-reduce-motion")}
        description={t("settings-reduce-motion-help")}
        checked={settings.reduce_motion}
        onChange={(checked) => change({ reduce_motion: checked })}
      />

      <section aria-labelledby="themes-heading" className="flex flex-col gap-3">
        <h3 id="themes-heading" className="font-semibold text-fg">
          {t("appearance-imported-themes")}
        </h3>
        <p className="text-fg-subtle text-sm">{t("appearance-imported-help")}</p>
        {themes.isPending && <Skeleton className="h-16" />}
        {themes.isLoadingError && (
          <QueryError error={themes.error} onRetry={() => void themes.refetch()} />
        )}
        {themes.data !== undefined && themes.data.length === 0 && (
          <p className="fade-in text-fg-muted">{t("appearance-no-themes")}</p>
        )}
        {themes.data !== undefined && themes.data.length > 0 && (
          <Field icon={Palette} label={t("appearance-active-theme")}>
            {(id) => (
              <Select
                id={id}
                value={settings.custom_theme_id ?? ""}
                onChange={(value) => changeColours({ custom_theme_id: value || null })}
                options={[
                  { value: "", label: t("appearance-no-custom-theme") },
                  ...themes.data.map((theme) => ({ value: theme.id, label: theme.name })),
                ]}
              />
            )}
          </Field>
        )}
        {themes.data !== undefined && themes.data.length > 0 && (
          <MotionList className="fade-in flex flex-col gap-2">
            {themes.data.map((theme) => (
              <li
                key={theme.id}
                className="flex items-center justify-between gap-3 rounded-md border border-border bg-surface px-3 py-2"
              >
                <span className="text-fg">
                  {theme.name}
                  <span className="ml-2 text-fg-subtle text-sm">
                    {t("appearance-theme-colours", {
                      count: Object.keys(theme.tokens).length,
                    })}
                  </span>
                </span>
                <IconButton
                  icon={Trash2}
                  variant="ghost"
                  label={t("appearance-delete-theme", { name: theme.name })}
                  onClick={() => removeTheme.mutate(theme.id)}
                />
              </li>
            ))}
          </MotionList>
        )}
        <Button
          variant="secondary"
          icon={FileUp}
          className="self-start"
          isLoading={importTheme.isPending}
          onClick={() => importTheme.mutate()}
        >
          {t("appearance-import-theme")}
        </Button>
      </section>

      <ErrorLine error={error} />
    </div>
  );
}
