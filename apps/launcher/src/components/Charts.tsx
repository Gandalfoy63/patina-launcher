import type { MonthTime } from "@patina/bindings/MonthTime";
import { Button, cx } from "@patina/ui";
import { Table2 } from "lucide-react";
import { type CSSProperties, type ReactNode, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { formatPlaytime } from "../lib/format";
import "./home-motion.css";

const CHART_HEIGHT_PX = 160;
/** Bars stay thin and leave air in their slot. */
const MAX_BAR_WIDTH_PX = 24;

/** Where a bar comes in the row, for the stagger in home-motion.css. */
const chartIndex = (index: number) => ({ "--chart-index": index }) as CSSProperties;

function monthLabel(locale: string, month: MonthTime, style: "short" | "long"): string {
  return new Intl.DateTimeFormat(locale, {
    month: style,
    ...(style === "long" ? { year: "numeric" } : {}),
    timeZone: "UTC",
  }).format(Date.UTC(month.year, month.month - 1, 1));
}

type MonthlyChartProps = {
  title: string;
  months: MonthTime[];
  /** Shown instead of an empty plot when every month is zero. */
  emptyText: string;
};

/**
 * Minutes played per month, one series in the accent colour. Each bar shows its
 * value on hover and keyboard focus, and the table view lists every value.
 */
export function MonthlyChart({ title, months, emptyText }: MonthlyChartProps) {
  const { locale, t } = useI18n();
  const [activeIndex, setActiveIndex] = useState<number | null>(null);
  const [isTable, setIsTable] = useState(false);
  // The bars grow once. Coming back from the table, the chart only fades in.
  const [hasToggled, setHasToggled] = useState(false);
  const peak = Math.max(...months.map((month) => month.minutes), 0);
  const active = activeIndex === null ? null : months[activeIndex];

  return (
    <section aria-label={title} className="rounded-lg border border-border bg-surface/85 p-4">
      <div className="mb-4 flex items-center justify-between gap-4">
        <h2 className="font-semibold text-fg">{title}</h2>
        {peak > 0 && (
          <Button
            variant="ghost"
            size="sm"
            icon={Table2}
            aria-pressed={isTable}
            onClick={() => {
              setIsTable(!isTable);
              setHasToggled(true);
            }}
          >
            {isTable ? t("chart-show-chart") : t("chart-show-table")}
          </Button>
        )}
      </div>
      {peak === 0 ? (
        <p className="text-fg-muted">{emptyText}</p>
      ) : isTable ? (
        <table className="fade-in w-full text-left">
          <thead>
            <tr className="text-fg-subtle text-xs">
              <th className="pb-2 font-semibold">{t("chart-month")}</th>
              <th className="pb-2 text-right font-semibold">{t("stat-playtime")}</th>
            </tr>
          </thead>
          <tbody>
            {months.map((month) => (
              <tr key={`${month.year}-${month.month}`} className="border-border border-t">
                <td className="py-1.5 text-fg">{monthLabel(locale, month, "long")}</td>
                <td className="py-1.5 text-right text-fg tabular-nums">
                  {formatPlaytime(locale, month.minutes)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : (
        <div className={cx("relative", hasToggled && "fade-in")}>
          <div className="absolute inset-x-0 -top-1 h-5 text-right text-xs" aria-live="polite">
            {active && (
              <span>
                <span className="font-semibold text-fg tabular-nums">
                  {formatPlaytime(locale, active.minutes)}
                </span>{" "}
                <span className="text-fg-subtle">{monthLabel(locale, active, "long")}</span>
              </span>
            )}
          </div>
          <ol
            className="flex items-end gap-0.5 border-border border-b pt-6"
            style={{ height: CHART_HEIGHT_PX }}
          >
            {months.map((month, index) => {
              const height = (month.minutes / peak) * 100;
              const label = `${monthLabel(locale, month, "long")}: ${formatPlaytime(locale, month.minutes)}`;
              return (
                <li
                  key={`${month.year}-${month.month}`}
                  className="flex h-full flex-1 justify-center"
                >
                  {/* The whole slot is the hit target, not just the painted bar. */}
                  <button
                    type="button"
                    aria-label={label}
                    onPointerEnter={() => setActiveIndex(index)}
                    onPointerLeave={() => setActiveIndex(null)}
                    onFocus={() => setActiveIndex(index)}
                    onBlur={() => setActiveIndex(null)}
                    className="group flex h-full w-full items-end justify-center rounded-sm outline-none focus-visible:ring-2 focus-visible:ring-focus"
                  >
                    <span
                      className={cx(
                        "w-full rounded-t-sm transition-opacity duration-(--duration-fast) ease-standard",
                        month.minutes > 0 ? "bg-accent" : "",
                        !hasToggled && "chart-bar",
                        activeIndex !== null && activeIndex !== index && "opacity-60",
                      )}
                      style={{
                        ...chartIndex(index),
                        height: `${height}%`,
                        maxWidth: MAX_BAR_WIDTH_PX,
                        minHeight: month.minutes > 0 ? 2 : 0,
                      }}
                    />
                  </button>
                </li>
              );
            })}
          </ol>
          <ol className="mt-1 flex gap-0.5" aria-hidden>
            {months.map((month) => (
              <li
                key={`${month.year}-${month.month}`}
                className="flex-1 truncate text-center text-fg-subtle text-xs"
              >
                {monthLabel(locale, month, "short")}
              </li>
            ))}
          </ol>
        </div>
      )}
    </section>
  );
}

type RankedBar = {
  key: string;
  label: string;
  value: number;
  display: string;
  icon?: ReactNode;
};

/** A ranked list with a bar per row; every value is printed, so no hover is needed. */
export function RankedBars({
  title,
  rows,
  emptyText,
}: {
  title: string;
  rows: RankedBar[];
  emptyText: string;
}) {
  const peak = Math.max(...rows.map((row) => row.value), 0);
  return (
    <section aria-label={title} className="rounded-lg border border-border bg-surface/85 p-4">
      <h2 className="mb-4 font-semibold text-fg">{title}</h2>
      {rows.length === 0 || peak === 0 ? (
        <p className="text-fg-muted">{emptyText}</p>
      ) : (
        <ul className="flex flex-col gap-3">
          {rows.map((row, index) => (
            <li key={row.key} className="flex flex-col gap-1">
              <div className="flex items-center justify-between gap-3">
                <span className="flex min-w-0 items-center gap-2 truncate text-fg">
                  {row.icon}
                  <span className="truncate">{row.label}</span>
                </span>
                <span className="shrink-0 text-fg-muted tabular-nums">{row.display}</span>
              </div>
              <div className="h-1.5 overflow-hidden rounded-sm bg-surface-raised" aria-hidden>
                <div
                  className="chart-rank h-full w-full rounded-sm bg-accent"
                  style={{
                    ...chartIndex(index),
                    transform: `translateX(${Math.max(1, (row.value / peak) * 100) - 100}%)`,
                  }}
                />
              </div>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
