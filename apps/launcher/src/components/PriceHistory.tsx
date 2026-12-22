import type { PriceHistory as History } from "@patina/bindings/PriceHistory";
import type { PricePoint } from "@patina/bindings/PricePoint";
import { Badge, Button, Skeleton } from "@patina/ui";
import { useQuery } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink, TrendingDown } from "lucide-react";
import { useI18n } from "../i18n/I18nProvider";
import { formatDate, formatPrice } from "../lib/format";
import { QueryError } from "./ErrorMessage";

/** Changes shown in the list; the page on IsThereAnyDeal has the rest. */
const SHOWN_CHANGES = 8;

/** The newest price at each shop, cheapest first. */
function currentByShop(history: PricePoint[]): PricePoint[] {
  const seen = new Set<number>();
  const current: PricePoint[] = [];
  for (const point of history) {
    if (seen.has(point.shop_id)) continue;
    seen.add(point.shop_id);
    current.push(point);
  }
  return current.sort((left, right) => left.price_cents - right.price_cents);
}

/** Price history from IsThereAnyDeal through the Depot, for PC games. */
export function PriceHistory({
  queryKey,
  load,
}: {
  queryKey: readonly unknown[];
  load: () => Promise<History | null>;
}) {
  const { locale, t } = useI18n();
  const prices = useQuery({ queryKey, queryFn: load, staleTime: 60 * 60 * 1000 });

  // No Depot, a console game or no key: nothing to show and nothing to fix here.
  if (prices.isSuccess && (prices.data === null || prices.data.status === "not_configured")) {
    return null;
  }
  const money = (point: PricePoint) => formatPrice(locale, point.price_cents, point.currency);

  return (
    <section aria-labelledby="prices-heading" className="flex flex-col gap-4">
      <h2 id="prices-heading" className="font-semibold text-fg text-lg">
        {t("section-prices")}
      </h2>
      {prices.isPending && <Skeleton className="h-32" />}
      {prices.isError && <QueryError error={prices.error} onRetry={() => void prices.refetch()} />}
      {prices.data?.status === "not_found" && (
        <p className="text-fg-muted">{t("prices-not-found")}</p>
      )}
      {prices.data?.status === "unavailable" && (
        <p className="text-fg-muted">{t("prices-unavailable")}</p>
      )}
      {prices.data?.status === "found" &&
        (() => {
          const { history, lowest, page_url } = prices.data;
          const current = currentByShop(history);
          return (
            <>
              <div className="flex flex-wrap gap-8">
                {current[0] && (
                  <div className="flex flex-col">
                    <span className="text-fg-muted text-sm">{t("prices-best-now")}</span>
                    <span className="font-semibold text-fg text-xl tabular-nums">
                      {money(current[0])}
                    </span>
                    <span className="text-fg-subtle text-sm">
                      {current[0].cut > 0
                        ? t("prices-at-shop-cut", {
                            shop: current[0].shop_name,
                            cut: current[0].cut,
                          })
                        : t("prices-at-shop", { shop: current[0].shop_name })}
                    </span>
                  </div>
                )}
                {lowest && (
                  <div className="flex flex-col">
                    <span className="text-fg-muted text-sm">{t("prices-lowest")}</span>
                    <span className="font-semibold text-fg text-xl tabular-nums">
                      {money(lowest)}
                    </span>
                    <span className="text-fg-subtle text-sm">
                      {t("prices-lowest-detail", {
                        shop: lowest.shop_name,
                        date: formatDate(locale, lowest.timestamp),
                      })}
                    </span>
                  </div>
                )}
              </div>
              {history.length === 0 ? (
                <p className="text-fg-muted">{t("prices-no-changes")}</p>
              ) : (
                <table className="w-full max-w-xl text-sm">
                  <caption className="sr-only">{t("prices-changes")}</caption>
                  <thead className="text-fg-muted">
                    <tr>
                      <th scope="col" className="py-1 text-left font-normal">
                        {t("prices-date")}
                      </th>
                      <th scope="col" className="py-1 text-left font-normal">
                        {t("prices-shop")}
                      </th>
                      <th scope="col" className="py-1 text-right font-normal">
                        {t("prices-price")}
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {history.slice(0, SHOWN_CHANGES).map((point) => (
                      <tr
                        key={`${point.shop_id}:${point.timestamp}`}
                        className="border-border border-t"
                      >
                        <td className="py-1.5 text-fg-muted tabular-nums">
                          {formatDate(locale, point.timestamp)}
                        </td>
                        <td className="py-1.5 text-fg">{point.shop_name}</td>
                        <td className="py-1.5 text-right text-fg tabular-nums">
                          {point.cut > 0 && (
                            <Badge icon={TrendingDown} className="mr-2">
                              {t("prices-cut", { cut: point.cut })}
                            </Badge>
                          )}
                          {money(point)}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              )}
              <div>
                <Button variant="ghost" icon={ExternalLink} onClick={() => void openUrl(page_url)}>
                  {t("prices-source")}
                </Button>
              </div>
            </>
          );
        })()}
    </section>
  );
}
