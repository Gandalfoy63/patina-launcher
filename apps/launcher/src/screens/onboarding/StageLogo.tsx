import { CartridgeMark, cx, FULL_VIEWBOX, isMotionReduced, Logo } from "@patina/ui";
import { type CSSProperties, useEffect, useLayoutEffect, useRef, useState } from "react";
import { type LogoPlacement, PLACEMENTS, TIMING, useStageLogo } from "./stage";
import "./onboarding.css";

/*
 * The logo is drawn once at its largest size and only ever scaled down, so
 * it stays sharp everywhere. The moving element is exactly the cartridge's
 * box: whatever is drawn in it hangs around that box, which is why the full
 * logo can give way to the mark without the cartridge moving, and why
 * measuring `[data-stage-logo]` gives the cartridge itself.
 */
const DRAWN_HEIGHT = Math.max(...Object.values(PLACEMENTS).map((placement) => placement.size));
/** Pixels per unit of the logo's grid. The full logo is cropped to the cartridge's height. */
const UNIT = DRAWN_HEIGHT / FULL_VIEWBOX.height;
/** The cartridge in the logo's grid: x 56 to 200, y 24 to 232. */
const CARTRIDGE_WIDTH = 144;
const DRAWN_WIDTH = CARTRIDGE_WIDTH * UNIT;
/** The mark alone keeps the whole square grid, so it hangs over the box on every side. */
const MARK_SIZE = 256 * UNIT;
const MARK_OFFSET = { left: -FULL_VIEWBOX.x * UNIT, top: -FULL_VIEWBOX.y * UNIT };
/** Kept a little past the move, so the last frame is not cut. */
const MOVE_SETTLE_MS = 60;

type StageSize = { width: number; height: number };

/** The one logo of the onboarding: it stays mounted while the steps change. */
export function StageLogo() {
  const { logo, reportSpinEnd } = useStageLogo();
  const areaRef = useRef<HTMLDivElement>(null);
  const [stage, setStage] = useState<StageSize | null>(null);

  useLayoutEffect(() => {
    const area = areaRef.current;
    if (!area) return;
    const measure = () => setStage({ width: area.clientWidth, height: area.clientHeight });
    // Measured before the first paint, so the intro starts in the right place.
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(area);
    return () => observer.disconnect();
  }, []);

  const isMoving = useIsMoving(logo.placement);

  return (
    <div ref={areaRef} className="pointer-events-none absolute inset-0 z-10">
      {stage && (
        <div
          data-stage-logo
          className={cx("stage-logo", isMoving && "stage-logo-moving")}
          style={
            {
              width: DRAWN_WIDTH,
              height: DRAWN_HEIGHT,
              transform: placementTransform(logo.placement, stage),
              opacity: logo.placement === "hidden" ? 0 : 1,
              "--stage-logo-move": `${TIMING.logoMove}ms`,
            } as CSSProperties
          }
        >
          {logo.placement === "hero" ? (
            <Logo
              variant="full"
              size={DRAWN_HEIGHT}
              isWordHidden={logo.isWordHidden}
              className="absolute top-0 left-0 max-w-none"
            />
          ) : (
            <div className="absolute" style={MARK_OFFSET}>
              <CartridgeMark
                size={MARK_SIZE}
                form={logo.form}
                motion={logo.motion}
                onSpinEnd={reportSpinEnd}
              />
            </div>
          )}
        </div>
      )}
    </div>
  );
}

/**
 * True while the logo travels to a new placement. Decided during render so
 * the transition is already on when the new transform is; a window resize
 * therefore moves the logo at once instead of trailing behind.
 */
function useIsMoving(placement: LogoPlacement): boolean {
  const [moved, setMoved] = useState({ to: placement, isMoving: false });
  if (moved.to !== placement) setMoved({ to: placement, isMoving: true });

  useEffect(() => {
    if (!moved.isMoving) return;
    const timer = window.setTimeout(
      () => setMoved((current) => ({ ...current, isMoving: false })),
      isMotionReduced() ? 0 : TIMING.logoMove + MOVE_SETTLE_MS,
    );
    return () => window.clearTimeout(timer);
  }, [moved]);

  return moved.isMoving;
}

function placementTransform(placement: LogoPlacement, stage: StageSize): string {
  const { x, y, size } = PLACEMENTS[placement];
  const scale = size / DRAWN_HEIGHT;
  // The hero is centred on the whole name, so its cartridge sits left of centre.
  const nameShift =
    placement === "hero" ? ((FULL_VIEWBOX.width - CARTRIDGE_WIDTH) / 2) * UNIT * scale : 0;
  const left = x * stage.width - nameShift - DRAWN_WIDTH / 2;
  const top = y * stage.height - DRAWN_HEIGHT / 2;
  return `translate(${left}px, ${top}px) scale(${scale})`;
}
