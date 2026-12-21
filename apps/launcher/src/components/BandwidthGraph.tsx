import { useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { formatBytes } from "../lib/format";

const WIDTH = 600;
const HEIGHT = 72;
/** The line sits a stroke width below the top, so the peak is never clipped. */
const TOP_PADDING = 4;

type BandwidthGraphProps = {
  /** Bytes per second, oldest first, one sample per progress event. */
  samples: number[];
  /** How many samples the graph holds; it fills from the right. */
  capacity: number;
};

/**
 * Download speed over the last minute: one area in the accent colour, read
 * on hover. It is not a focus stop: the current speed is shown as text beside
 * it and the label gives the peak, so keyboard and controller users lose nothing.
 */
export function BandwidthGraph({ samples, capacity }: BandwidthGraphProps) {
  const { locale, t } = useI18n();
  const [activeIndex, setActiveIndex] = useState<number | null>(null);
  const peak = Math.max(...samples, 1);
  const step = WIDTH / Math.max(capacity - 1, 1);
  const offset = (capacity - samples.length) * step;
  const points = samples.map((value, index) => ({
    x: offset + index * step,
    y: HEIGHT - (value / peak) * (HEIGHT - TOP_PADDING),
  }));
  const line = points.map((point) => `${point.x},${point.y}`).join(" ");
  const first = points[0];
  const last = points[points.length - 1];
  const area = first && last ? `${first.x},${HEIGHT} ${line} ${last.x},${HEIGHT}` : "";
  const active = activeIndex === null ? null : points[activeIndex];
  const activeValue = activeIndex === null ? null : samples[activeIndex];
  const speed = (value: number) => t("download-speed", { speed: formatBytes(locale, value) });

  return (
    <div className="relative">
      <svg
        role="img"
        aria-label={t("download-graph-label", { peak: speed(peak) })}
        viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
        preserveAspectRatio="none"
        className="h-18 w-full rounded-sm"
        onMouseMove={(event) => {
          const box = event.currentTarget.getBoundingClientRect();
          const x = ((event.clientX - box.left) / box.width) * WIDTH;
          const index = Math.round((x - offset) / step);
          setActiveIndex(index >= 0 && index < samples.length ? index : null);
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
        {area && <polygon points={area} className="fill-accent/15" />}
        {line && (
          <polyline
            points={line}
            fill="none"
            className="stroke-accent"
            strokeWidth={2}
            strokeLinejoin="round"
            vectorEffect="non-scaling-stroke"
          />
        )}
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
      {active && activeValue !== undefined && activeValue !== null && (
        <span
          className="pointer-events-none absolute top-1 rounded-sm bg-surface-raised px-2 py-1 text-fg text-xs tabular-nums shadow-sm"
          style={{
            left: `${(active.x / WIDTH) * 100}%`,
            transform: active.x > WIDTH / 2 ? "translateX(calc(-100% - 8px))" : "translateX(8px)",
          }}
        >
          {speed(activeValue)}
        </span>
      )}
    </div>
  );
}
