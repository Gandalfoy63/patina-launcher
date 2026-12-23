import { numberFormat } from "@patina/ui";
import type { Translate } from "../i18n/I18nProvider";

/**
 * Steam's review summary words, from its published bands: the share of
 * positive reviews and how many there are. Under 10 reviews Steam shows
 * only the count.
 */
export type ReviewTone = "positive" | "mixed" | "negative" | "none";

export function reviewSummary(
  percent: number | null,
  count: number | null,
  locale: string,
  t: Translate,
): { label: string; tone: ReviewTone } | null {
  if (count === null) return null;
  if (count === 0) return { label: t("reviews-none"), tone: "none" };
  const formatted = numberFormat(locale).format(count);
  if (percent === null || count < 10) {
    return { label: t("reviews-few", { count, formatted }), tone: "none" };
  }
  const band = (key: string, tone: ReviewTone) => ({
    label: t("reviews-band", { band: t(key), formatted }),
    tone,
  });
  if (percent >= 95 && count >= 500) return band("reviews-overwhelmingly-positive", "positive");
  if (percent >= 80 && count >= 50) return band("reviews-very-positive", "positive");
  if (percent >= 80) return band("reviews-positive-band", "positive");
  if (percent >= 70) return band("reviews-mostly-positive", "positive");
  if (percent >= 40) return band("reviews-mixed", "mixed");
  if (percent >= 20) return band("reviews-mostly-negative", "negative");
  if (count >= 500) return band("reviews-overwhelmingly-negative", "negative");
  if (count >= 50) return band("reviews-very-negative", "negative");
  return band("reviews-negative", "negative");
}

/** The same in the width of a cover, "96% (774K)". Its icon and colour tell the band. */
export function shortReviews(percent: number, count: number, locale: string, t: Translate): string {
  return t("reviews-short", {
    percent: numberFormat(locale, { style: "percent" }).format(percent / 100),
    count: numberFormat(locale, { notation: "compact" }).format(count),
  });
}

/** Text colour for a summary; the words always carry the meaning too. */
export const REVIEW_TONE_CLASSES: Record<ReviewTone, string> = {
  positive: "text-accent",
  mixed: "text-warning",
  negative: "text-danger",
  none: "text-fg-subtle",
};
