import type { Settings } from "@patina/bindings/Settings";
import type { Theme } from "@patina/bindings/Theme";
import { setMotionReduced } from "@patina/ui";
import { useEffect, useLayoutEffect } from "react";

/**
 * Applies Patina's own "Reduce motion" on top of the system setting. Used at
 * the root, because onboarding and the overlay have motion too; before paint,
 * so nothing starts moving first.
 */
export function useReduceMotionSetting(settings: Settings | undefined) {
  const isReduced = settings?.reduce_motion ?? false;
  useLayoutEffect(() => setMotionReduced(isReduced), [isReduced]);
}

/**
 * Applies the base theme and accent as data attributes the tokens read, then
 * an imported theme's colours over them. The Rust side only lets through
 * known tokens with plain colour values.
 */
export function useAppearance(settings: Settings | undefined, themes: Theme[] | undefined) {
  const base = settings?.theme ?? "dark";
  const accent = settings?.accent ?? "sky";
  const custom = themes?.find((theme) => theme.id === settings?.custom_theme_id);

  useEffect(() => {
    const root = document.documentElement;
    if (base === "dark") delete root.dataset.theme;
    else root.dataset.theme = base === "high_contrast" ? "high-contrast" : base;
    if (accent === "sky") delete root.dataset.accent;
    else root.dataset.accent = accent;
  }, [base, accent]);

  useEffect(() => {
    if (!custom) return;
    const root = document.documentElement;
    const names = Object.keys(custom.tokens).map((name) => `--color-${name}`);
    for (const [name, value] of Object.entries(custom.tokens)) {
      if (value) root.style.setProperty(`--color-${name}`, value);
    }
    return () => {
      for (const name of names) root.style.removeProperty(name);
    };
  }, [custom]);
}
