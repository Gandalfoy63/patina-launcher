import { EASE_OUT_SOFT, isMotionReduced } from "@patina/ui";
import { useLayoutEffect, useRef, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { formatBytes } from "../lib/format";

const WIDTH = 600;
const HEIGHT = 72;
/** The line sits a stroke width below the top, so the peak is never clipped. */
const TOP_PADDING = 4;
/** A little over the half second between two samples, so the line never stops to wait. */
const SLIDE_MS = 540;
/** After a pause in the samples: do not slide in more than this many at once. */
const MAX_SLIDE_STEPS = 3;
const RESCALE_MS = 400;
const MAX_RESCALE = 4;

type BandwidthGraphProps = {
  /** Bytes per second, oldest first, one sample per progress event. */
  samples: number[];
  /** How many samples the graph holds; it fills from the right. */
  capacity: number;
};

/**
 * Makes a line that jumps one step per sample move like a strip of paper: each
 * new sample enters from beyond the right edge at constant speed. When the
 * peak changes, the line settles from the old scale to the new one. Both move
 * the whole drawing, so nothing is redrawn in between.
 */
function useStripMotion(samples: number[], peak: number, stepShare: number) {
  const stripRef = useRef<HTMLDivElement>(null);
  const slide = useRef<{ animation: Animation; steps: number } | null>(null);
  const rescale = useRef<Animation | null>(null);
  const shown = useRef({ samples, peak });
  useLayoutEffect(() => {
    const strip = stripRef.current;
    const previous = shown.current;
    shown.current = { samples, peak };
    if (!strip || previous.samples === samples) return;
    // A line needs two points; before that, or for another download, there is nothing to move.
    if (previous.samples.length < 2 || samples.length < previous.samples.length) return;
    if (isMotionReduced()) return;
    const progress = slide.current?.animation.effect?.getComputedTiming().progress ?? 1;
    const rest = (slide.current?.steps ?? 0) * (1 - progress);
    const steps = Math.min(1 + rest, MAX_SLIDE_STEPS);
    slide.current?.animation.cancel();
    slide.current = {
      steps,
      animation: strip.animate(
        [{ translate: `${steps * stepShare * 100}% 0` }, { translate: "0% 0" }],
        { duration: SLIDE_MS },
      ),
    };
    if (previous.peak === peak) return;
    const isSettling = rescale.current?.playState === "running";
    const current = isSettling ? Number(getComputedStyle(strip).scale.split(" ")[1] ?? 1) : 1;
    const from = Math.min((current * peak) / previous.peak, MAX_RESCALE);
    rescale.current?.cancel();
    rescale.current = strip.animate([{ scale: `1 ${from}` }, { scale: "1 1" }], {
      duration: RESCALE_MS,
      easing: EASE_OUT_SOFT,
    });
  }, [samples, peak, stepShare]);
  return stripRef;
}

/**
 * Download speed over the last minute: one area in the accent colour, read
 * on hover. It is not a focus stop: the current speed is shown as text beside
 * it and the label gives the peak, so keyboard and controller users lose nothing.
 */
export function BandwidthGraph({ samples, capacity }: BandwidthGraphProps) {
  const { locale, t } = useI18n();
  // Where the pointer is, not which sample: the samples move under it.
  const [pointerX, setPointerX] = useState<number | null>(null);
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
  const stripRef = useStripMotion(samples, peak, step / WIDTH);
  const hovered = pointerX === null ? -1 : Math.round((pointerX - offset) / step);
  const activeIndex = hovered >= 0 && hovered < samples.length ? hovered : null;
  const active = activeIndex === null ? null : points[activeIndex];
  const activeValue = activeIndex === null ? null : samples[activeIndex];
  const speed = (value: number) => t("download-speed", { speed: formatBytes(locale, value) });

  return (
    <div className="relative">
      {/* Still, under the moving line: the axis, the pointer and the label. */}
      <svg
        role="img"
        aria-label={t("download-graph-label", { peak: speed(peak) })}
        viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
        preserveAspectRatio="none"
        className="h-18 w-full rounded-sm"
        onMouseMove={(event) => {
          const box = event.currentTarget.getBoundingClientRect();
          setPointerX(((event.clientX - box.left) / box.width) * WIDTH);
        }}
        onMouseLeave={() => setPointerX(null)}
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
      <div className="pointer-events-none absolute inset-0 overflow-hidden rounded-sm">
        <div ref={stripRef} className="h-full origin-bottom">
          <svg
            aria-hidden
            viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
            preserveAspectRatio="none"
            className="h-full w-full"
          >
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
          </svg>
        </div>
      </div>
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
