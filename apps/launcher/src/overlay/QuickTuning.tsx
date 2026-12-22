import type { HudPreset } from "@patina/bindings/HudPreset";
import type { QuickMenu } from "@patina/bindings/QuickMenu";
import { Field, Select } from "@patina/ui";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { describeError } from "../components/ErrorMessage";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { FPS_CAPS, powerChoices } from "../lib/tuning";

const DEFAULT = "default";
const HUD_LABELS: Record<HudPreset, string> = {
  hidden: "overlay-hud-hidden",
  fps_only: "overlay-hud-fps-only",
  compact: "overlay-hud-compact",
  detailed: "overlay-hud-detailed",
  full: "overlay-hud-full",
};
const HUD_PRESETS = Object.keys(HUD_LABELS) as HudPreset[];
const RESOLUTION_SCALES = [1, 2, 3, 4, 5, 6, 8];

const toValue = (value: number | string | null) => (value === null ? DEFAULT : String(value));
const toNumber = (value: string) => (value === DEFAULT ? null : Number(value));

/**
 * The quick menu's frame rate cap and MangoHud look (live, through
 * MangoHud's config), power limit (live) and emulator resolution scale
 * (next start). Each is kept for the game's next launch.
 */
export function QuickTuning({
  gameId,
  menu,
  queryKey,
}: {
  gameId: string;
  menu: QuickMenu;
  queryKey: readonly unknown[];
}) {
  const { t } = useI18n();
  const client = useQueryClient();
  const refresh = () => void client.invalidateQueries({ queryKey });
  const fps = useMutation({
    mutationFn: (value: number | null) => api.setQuickFpsLimit(gameId, value),
    onSettled: refresh,
  });
  const hud = useMutation({
    mutationFn: (value: HudPreset | null) => api.setQuickHud(gameId, value),
    onSettled: refresh,
  });
  const power = useMutation({
    mutationFn: (value: number | null) => api.setQuickPowerLimit(gameId, value),
    onSettled: refresh,
  });
  const scale = useMutation({
    mutationFn: (value: number | null) => api.setQuickResolutionScale(gameId, value),
    onSettled: refresh,
  });
  const error = fps.error ?? hud.error ?? power.error ?? scale.error;
  const limit = menu.power_limit;
  if (!menu.has_mangohud && !limit && !menu.can_scale_resolution) return null;

  return (
    <div className="flex flex-col gap-3">
      {menu.has_mangohud && (
        <>
          <Field label={t("overlay-fps-limit")}>
            {(id) => (
              <Select
                id={id}
                value={toValue(fps.isPending ? (fps.variables ?? null) : menu.fps_limit)}
                disabled={fps.isPending}
                onChange={(value) => fps.mutate(toNumber(value))}
                options={[
                  { value: DEFAULT, label: t("overlay-fps-limit-off") },
                  ...FPS_CAPS.map((cap) => ({
                    value: String(cap),
                    label: t("overlay-fps-limit-value", { fps: cap }),
                  })),
                ]}
              />
            )}
          </Field>
          <Field label={t("overlay-hud")}>
            {(id) => (
              <Select
                id={id}
                value={toValue(hud.isPending ? (hud.variables ?? null) : menu.hud_preset)}
                disabled={hud.isPending}
                onChange={(value) => hud.mutate(value === DEFAULT ? null : (value as HudPreset))}
                options={[
                  { value: DEFAULT, label: t("overlay-hud-default") },
                  ...HUD_PRESETS.map((preset) => ({
                    value: preset,
                    label: t(HUD_LABELS[preset]),
                  })),
                ]}
              />
            )}
          </Field>
        </>
      )}
      {limit && (
        <Field
          label={t("overlay-power-limit")}
          description={t("overlay-power-limit-hint", { watts: limit.current_watts })}
        >
          {(id) => (
            <Select
              id={id}
              value={toValue(power.isPending ? (power.variables ?? null) : menu.power_limit_watts)}
              disabled={power.isPending}
              onChange={(value) => power.mutate(toNumber(value))}
              options={[
                { value: DEFAULT, label: t("overlay-power-limit-default") },
                ...powerChoices(limit.min_watts, limit.max_watts).map((watts) => ({
                  value: String(watts),
                  label: t("overlay-power-limit-value", { watts }),
                })),
              ]}
            />
          )}
        </Field>
      )}
      {menu.can_scale_resolution && (
        <Field
          label={t("overlay-resolution-scale")}
          description={t("overlay-resolution-scale-hint")}
        >
          {(id) => (
            <Select
              id={id}
              value={toValue(scale.isPending ? (scale.variables ?? null) : menu.resolution_scale)}
              disabled={scale.isPending}
              onChange={(value) => scale.mutate(toNumber(value))}
              options={[
                { value: DEFAULT, label: t("overlay-resolution-scale-default") },
                ...RESOLUTION_SCALES.map((value) => ({
                  value: String(value),
                  label: t("overlay-resolution-scale-value", { scale: value }),
                })),
              ]}
            />
          )}
        </Field>
      )}
      {error && (
        <p role="alert" className="reveal-in text-danger">
          {describeError(t, error)}
        </p>
      )}
    </div>
  );
}
