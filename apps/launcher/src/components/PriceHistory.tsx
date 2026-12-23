import type { PriceHistory as History } from "@patina/bindings/PriceHistory";
import type { PricePoint } from "@patina/bindings/PricePoint";
import { Badge, Button, Skeleton } from "@patina/ui";
import { useQuery } from "@tanstack/react-query";
import { ExternalLink, TrendingDown } from "lucide-react";
import { type MouseEvent, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { formatDate, formatPrice } from "../lib/format";
import { api } from "../lib/ipc";
import { QueryError } from "./ErrorMessage";

/** Changes shown in the list; the page on IsThereAnyDeal has the rest. */
const SHOWN_CHANGES = 8;

const CHART_WIDTH = 640;
const CHART_HEIGHT = 160;
const CHART_PADDING = { top: 8, right: 8, bottom: 20, left: 56 };
const MARKER_RADIUS = 4;

type Step = { timestamp: number; point: PricePoint };

/** The best price across shops after each change, oldest first. */
function bestOverTime(history: PricePoint[]): Step[] {
  const byShop = new Map<number, PricePoint>();
  const steps: Step[] = [];
  for (const point of [...history].reverse()) {
    byShop.set(point.shop_id, point);
    const best = [...byShop.values()].reduce((left, right) =>
      right.price_cents < left.price_cents ? right : left,
    );
    if (steps.at(-1)?.point.price_cents === best.price_cents) continue;
    steps.push({ timestamp: point.timestamp, point: best });
  }
  return steps;
}

/** A step line of the best price; the table below holds the same data as text. */
function PriceChart({ history, now }: { history: PricePoint[]; now: number }) {
  const { locale, t } = useI18n();
  const [hovered, setHovered] = useState<Step | null>(null);
  const steps = bestOverTime(history);
  const first = steps[0];
  if (!first || steps.length < 2) return null;
  const start = first.timestamp;
  const end = Math.max(now, steps.at(-1)?.timestamp ?? start);
  const prices = steps.map((step) => step.point.price_cents);
  const high = Math.max(...prices);
  const low = Math.min(0, ...prices);
  const plotWidth = CHART_WIDTH - CHART_PADDING.left - CHART_PADDING.right;
  const plotHeight = CHART_HEIGHT - CHART_PADDING.top - CHART_PADDING.bottom;
  const x = (timestamp: number) =>
    CHART_PADDING.left + ((timestamp - start) / Math.max(1, end - start)) * plotWidth;
  const y = (cents: number) =>
    CHART_PADDING.top + (1 - (cents - low) / Math.max(1, high - low)) * plotHeight;
  const path = steps
    .map((step, index) => {
      const next = steps[index + 1]?.timestamp ?? end;
      const level = y(step.point.price_cents);
      return `${index === 0 ? "M" : "L"}${x(step.timestamp)},${level} L${x(next)},${level}`;
    })
    .join(" ");
  const money = (cents: number) => formatPrice(locale, cents, first.point.currency);
  const onMove = (event: MouseEvent<SVGSVGElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    const at =
      start +
      ((((event.clientX - box.left) / box.width) * CHART_WIDTH - CHART_PADDING.left) / plotWidth) *
        (end - start);
    setHovered(steps.findLast((step) => step.timestamp <= at) ?? first);
  };

  return (
    <figure className="flex max-w-2xl flex-col gap-1">
      <svg
        viewBox={`0 0 ${CHART_WIDTH} ${CHART_HEIGHT}`}
        role="img"
        aria-label={t("prices-chart", { low: money(Math.min(...prices)), high: money(high) })}
        className="w-full"
        onMouseMove={onMove}
        onMouseLeave={() => setHovered(null)}
      >
        <line
          x1={CHART_PADDING.left}
          x2={CHART_WIDTH - CHART_PADDING.right}
          y1={y(low)}
          y2={y(low)}
          className="stroke-border"
        />
        <text
          x={CHART_PADDING.left - 8}
          y={y(high) + 4}
          textAnchor="end"
          className="fill-fg-subtle text-xs"
        >
          {money(high)}
        </text>
        <text
          x={CHART_PADDING.left - 8}
          y={y(low) + 4}
          textAnchor="end"
          className="fill-fg-subtle text-xs"
        >
          {money(low)}
        </text>
        <text x={CHART_PADDING.left} y={CHART_HEIGHT - 4} className="fill-fg-subtle text-xs">
          {formatDate(locale, start)}
        </text>
        <text
          x={CHART_WIDTH - CHART_PADDING.right}
          y={CHART_HEIGHT - 4}
          textAnchor="end"
          className="fill-fg-subtle text-xs"
        >
          {formatDate(locale, end)}
        </text>
        <path d={path} fill="none" strokeWidth={2} className="price-line stroke-accent" />
        {hovered && (
          <>
            <line
              y1={CHART_PADDING.top}
              y2={y(low)}
              style={{ transform: `translateX(${x(hovered.timestamp)}px)` }}
              className="stroke-border-strong transition-transform duration-(--duration-fast) ease-standard"
            />
            <circle
              r={MARKER_RADIUS}
              strokeWidth={2}
              style={{
                transform: `translate(${x(hovered.timestamp)}px, ${y(hovered.point.price_cents)}px)`,
              }}
              className="fill-accent stroke-surface transition-transform duration-(--duration-fast) ease-standard"
            />
          </>
        )}
      </svg>
      <figcaption className="min-h-5 text-fg-muted text-sm tabular-nums" aria-live="polite">
        {hovered
          ? t("prices-chart-point", {
              date: formatDate(locale, hovered.timestamp),
              price: money(hovered.point.price_cents),
              shop: hovered.point.shop_name,
            })
          : t("prices-chart-caption")}
      </figcaption>
    </figure>
  );
}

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
  if (
    prices.data !== undefined &&
    (prices.data === null || prices.data.status === "not_configured")
  ) {
    return null;
  }
  const money = (point: PricePoint) => formatPrice(locale, point.price_cents, point.currency);

  return (
    <section aria-labelledby="prices-heading" className="flex flex-col gap-4">
      <h2 id="prices-heading" className="font-semibold text-fg text-lg">
        {t("section-prices")}
      </h2>
      {prices.isPending && (
        <div className="flex flex-col gap-4" aria-busy="true">
          <Skeleton className="h-18 w-72 max-w-full" />
          <Skeleton className="aspect-[4/1] w-full max-w-2xl" />
        </div>
      )}
      {prices.isLoadingError && (
        <QueryError error={prices.error} onRetry={() => void prices.refetch()} />
      )}
      {prices.data?.status === "not_found" && (
        <p className="fade-in text-fg-muted">{t("prices-not-found")}</p>
      )}
      {prices.data?.status === "unavailable" && (
        <p className="fade-in text-fg-muted">{t("prices-unavailable")}</p>
      )}
      {prices.data?.status === "found" &&
        (() => {
          const { history, lowest, page_url } = prices.data;
          const current = currentByShop(history);
          return (
            <div className="list-in flex flex-col gap-4">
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
              <PriceChart history={history} now={prices.data.fetched_at} />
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
                <Button
                  variant="ghost"
                  icon={ExternalLink}
                  onClick={() => void api.openLink(page_url)}
                >
                  {t("prices-source")}
                </Button>
              </div>
            </div>
          );
        })()}
    </section>
  );
}
