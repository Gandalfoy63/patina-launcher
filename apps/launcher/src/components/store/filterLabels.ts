import type { StoreQuery } from "@patina/bindings/StoreQuery";
import type { Translate } from "../../i18n/I18nProvider";
import { formatWholePrice } from "../../lib/format";
import type { ChangeFilters } from "./useStoreFilters";

export function priceLabel(t: Translate, locale: string, cents: number, currency: string): string {
  return cents === 0
    ? t("discover-free")
    : t("browse-up-to-price", { price: formatWholePrice(locale, cents, currency) });
}

export function yearsLabel(t: Translate, from: number | null, to: number | null): string {
  if (from !== null && to !== null) {
    // As text: Fluent would write 2 026 or 2,026.
    return from === to
      ? String(from)
      : t("browse-years-between", { from: String(from), to: String(to) });
  }
  return from !== null
    ? t("browse-years-from", { from: String(from) })
    : t("browse-years-to", { to: String(to) });
}

export type ActiveFilter = { id: string; label: string; remove: () => void };

/**
 * The filters set on top of what the page is about (`base`), each with the way
 * to take it off again.
 */
export function activeFilters({
  query,
  base,
  change,
  tagName,
  currency,
  locale,
  t,
}: {
  query: StoreQuery;
  base: StoreQuery;
  change: ChangeFilters;
  tagName: (id: number) => string;
  currency: string;
  locale: string;
  t: Translate;
}): ActiveFilter[] {
  const filters: ActiveFilter[] = [];
  for (const tag of query.tags) {
    if (base.tags.includes(tag)) continue;
    filters.push({
      id: `tag-${tag}`,
      label: tagName(tag),
      remove: () => change({ tags: query.tags.filter((other) => other !== tag) }),
    });
  }
  for (const mode of query.players) {
    if (base.players.includes(mode)) continue;
    filters.push({
      id: `players-${mode}`,
      label: t(`play-mode-${mode}`),
      remove: () => change({ players: query.players.filter((other) => other !== mode) }),
    });
  }
  const add = (id: string, isOn: boolean, label: () => string, reset: Partial<StoreQuery>) => {
    if (isOn) filters.push({ id, label: label(), remove: () => change(reset) });
  };
  const { max_price_cents: price, min_discount: discount, min_positive: positive } = query;
  add(
    "price",
    price !== null && price !== base.max_price_cents,
    () => priceLabel(t, locale, price ?? 0, currency),
    { max_price_cents: base.max_price_cents },
  );
  add("sale", query.is_on_sale && !base.is_on_sale, () => t("browse-on-sale"), {
    is_on_sale: false,
  });
  add(
    "discount",
    discount !== null && discount !== base.min_discount,
    () => t("browse-discount-chip", { percent: discount ?? 0 }),
    { min_discount: base.min_discount },
  );
  add(
    "positive",
    positive !== null && positive !== base.min_positive,
    () => t("browse-positive-chip", { percent: positive ?? 0 }),
    { min_positive: base.min_positive },
  );
  const { min_year: from, max_year: to } = query;
  add(
    "years",
    (from !== null || to !== null) && (from !== base.min_year || to !== base.max_year),
    () => yearsLabel(t, from, to),
    { min_year: base.min_year, max_year: base.max_year },
  );
  add("deck", query.is_deck_ready && !base.is_deck_ready, () => t("browse-deck"), {
    is_deck_ready: false,
  });
  add("controller", query.has_controller && !base.has_controller, () => t("browse-controller"), {
    has_controller: false,
  });
  add("ai", query.hides_ai && !base.hides_ai, () => t("browse-hide-ai"), { hides_ai: false });
  add("owned", query.ownership !== base.ownership, () => t(`browse-ownership-${query.ownership}`), {
    ownership: base.ownership,
  });
  return filters;
}
