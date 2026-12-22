import { useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import "./home-motion.css";

const WIDTH = 600;
const HEIGHT = 120;
const TOP_PADDING = 8;

type FrameRateChartProps = {
  /** Frames per second in equal slices of the session, oldest first. */
  timeline: number[];
  averageFps: number;
  durationSeconds: number;
};

const fps = (value: number) => Math.round(value).toString();

/**
 * A session's frame rate over time: one accent line, the average as a
 * dashed rule, read on hover. The numbers beside it say the same in text,
 * so keyboard and controller users lose nothing.
 */
export function FrameRateChart({ timeline, averageFps, durationSeconds }: FrameRateChartProps) {
  const { t } = useI18n();
  const [activeIndex, setActiveIndex] = useState<number | null>(null);
  const peak = Math.max(...timeline, averageFps, 1);
  const step = WIDTH / Math.max(timeline.length - 1, 1);
  const y = (value: number) => HEIGHT - (value / peak) * (HEIGHT - TOP_PADDING);
  const points = timeline.map((value, index) => ({ x: index * step, y: y(value) }));
  const line = points.map((point) => `${point.x},${point.y}`).join(" ");
  const active = activeIndex === null ? null : points[activeIndex];
  const activeValue = activeIndex === null ? undefined : timeline[activeIndex];
  const minutesAt = (index: number) =>
    Math.round((durationSeconds * index) / Math.max(timeline.length - 1, 1) / 60);

  return (
    <div className="flex flex-col gap-1">
      <div className="relative">
        <svg
          role="img"
          aria-label={t("performance-chart-label", {
            peak: fps(Math.max(...timeline)),
            low: fps(Math.min(...timeline)),
          })}
          viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
          preserveAspectRatio="none"
          className="chart-trace h-30 w-full"
          onMouseMove={(event) => {
            const box = event.currentTarget.getBoundingClientRect();
            const x = ((event.clientX - box.left) / box.width) * WIDTH;
            const index = Math.round(x / step);
            setActiveIndex(index >= 0 && index < timeline.length ? index : null);
          }}
          onMouseLeave={() => setActiveIndex(null)}
        >
          <line
            x1={0}
            x2={WIDTH}
            y1={HEIGHT - 0.5}
            y2={HEIGHT - 0.5}
            className="stroke-border"
            strokeWidth={1}
            vectorEffect="non-scaling-stroke"
          />
          <line
            x1={0}
            x2={WIDTH}
            y1={y(averageFps)}
            y2={y(averageFps)}
            className="stroke-fg-subtle"
            strokeWidth={1}
            strokeDasharray="4 4"
            vectorEffect="non-scaling-stroke"
          />
          <polyline
            points={line}
            fill="none"
            className="stroke-accent"
            strokeWidth={2}
            strokeLinejoin="round"
            vectorEffect="non-scaling-stroke"
          />
          {active && (
            <line
              x1={active.x}
              x2={active.x}
              y1={0}
              y2={HEIGHT}
              className="stroke-fg-subtle"
              strokeWidth={1}
              vectorEffect="non-scaling-stroke"
            />
          )}
        </svg>
        <span className="pointer-events-none absolute top-0 left-1 text-fg-subtle text-xs tabular-nums">
          {t("performance-fps", { fps: fps(peak) })}
        </span>
        {active && activeValue !== undefined && activeIndex !== null && (
          <span
            className="pointer-events-none absolute top-1 rounded-sm bg-surface-raised px-2 py-1 text-fg text-xs tabular-nums shadow-sm"
            style={{
              left: `${(active.x / WIDTH) * 100}%`,
              transform: active.x > WIDTH / 2 ? "translateX(calc(-100% - 8px))" : "translateX(8px)",
            }}
          >
            {t("performance-chart-point", {
              fps: fps(activeValue),
              minutes: minutesAt(activeIndex),
            })}
          </span>
        )}
      </div>
      <div className="flex justify-between text-fg-subtle text-xs tabular-nums">
        <span>{t("performance-chart-start")}</span>
        <span>{t("performance-chart-average", { fps: fps(averageFps) })}</span>
        <span>{t("performance-chart-end", { minutes: Math.round(durationSeconds / 60) })}</span>
      </div>
    </div>
  );
}
