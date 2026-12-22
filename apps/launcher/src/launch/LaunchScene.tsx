import { CARTRIDGE, cx, isMotionReduced, Logo } from "@patina/ui";
import {
  type CSSProperties,
  type RefObject,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useI18n } from "../i18n/I18nProvider";
import { bridgedPad, onBridgedPadChange, suspendGamepadNavigation } from "../lib/gamepad";
import { markLaunchScenePlayed } from "./played";
import "./launch.css";

type LaunchMode = "launch" | "finale";

type LaunchSceneProps = {
  /** `launch`: the logo plays its intro first. `finale`: it comes over from the onboarding's logo. */
  mode: LaunchMode;
  /** File URLs of the covers in the box, the ones to keep first at the start. */
  covers: string[];
  /** Finale only: the cartridge of the onboarding's logo on screen, so this one starts there. */
  fromRect?: DOMRect;
  /** Holds the scene before it starts, while the window is hidden. */
  isWaiting?: boolean;
  /** Called once, when the scene is over, skipped, or not played at all. */
  onDone: () => void;
};

const SKIP_MS = 150;
/** The second half of a double click on the control that opened the scene. */
const DOUBLE_CLICK_MS = 400;
/** Past the scene's own end, in case the window hid and no animation ended. */
const BACKSTOP_MS = 1500;

/* The scene's moves, in milliseconds. The keyframes are in launch.css. */
/** The logo's own intro, up to where its knock has visibly settled. */
const INTRO_MS = 1150;
/** Finale: the onboarding's tiles are on their way down before the logo moves. */
const TRAVEL_AT_MS = 550;
const TRAVEL_MS = 600;
const LIFT_MS = 280;
const FALL_MS = 1150;
/** The box comes into view this long after the fall starts. */
const BOX_AFTER_MS = 720;
const SETTLE_MS = 750;
const LEAVE_MS = 320;

function timeline(mode: LaunchMode) {
  const lift = mode === "finale" ? TRAVEL_AT_MS + TRAVEL_MS : INTRO_MS;
  const fall = lift + LIFT_MS;
  const impact = fall + FALL_MS;
  return { lift, fall, box: fall + BOX_AFTER_MS, impact, leave: impact + SETTLE_MS };
}

/**
 * The boxes there are, largest first. Both sides are odd, so there is a slot
 * in the very middle: the logo's. The largest box the covers can fill is
 * used, because the only empty place must be that one.
 */
const BOXES = [
  { columns: 11, rows: 3 },
  { columns: 9, rows: 3 },
  { columns: 7, rows: 3 },
  { columns: 5, rows: 3 },
  { columns: 3, rows: 3 },
  { columns: 3, rows: 1 },
];
/** For a library without artwork yet: a box still waiting for its games. */
const EMPTY_BOX = { columns: 5, rows: 3 };
/** Slots this close to the logo's shake when it lands, in slots. */
const SHAKE_REACH = 3;

/* Shares of a slot's height, repeated in launch.css. */
const SLOT_WIDTH = 2 / 3;
const SLOT_GAP = 0.07;
const BOX_PADDING = 0.16;

type Slot = { id: string; url: string | null; isLogo: boolean; style: CSSProperties };
type Box = { slots: Slot[]; style: CSSProperties };

/** Files the covers in straight rows around the logo's slot. */
function packBox(covers: string[]): Box {
  const { columns, rows } =
    BOXES.find((box) => box.columns * box.rows - 1 <= covers.length) ?? EMPTY_BOX;
  const middle = (columns * rows - 1) / 2;
  const slots = Array.from({ length: columns * rows }, (_, index): Slot => {
    const x = (index % columns) - (columns - 1) / 2;
    const y = Math.floor(index / columns) - (rows - 1) / 2;
    const distance = Math.hypot(x, y);
    const push = distance > 0 && distance <= SHAKE_REACH ? 7 / distance ** 2 : 0;
    return {
      id: `${x}:${y}`,
      url: index === middle ? null : (covers[index > middle ? index - 1 : index] ?? null),
      isLogo: index === middle,
      style: {
        "--launch-push-x": `${distance > 0 ? (x / distance) * push : 0}%`,
        "--launch-push-y": `${distance > 0 ? (y / distance) * push : 0}%`,
        "--launch-push-delay": `${distance * 35}ms`,
      } as CSSProperties,
    };
  });
  const width = columns * SLOT_WIDTH + (columns - 1) * SLOT_GAP + 2 * BOX_PADDING;
  return {
    slots,
    style: { "--launch-columns": columns, "--launch-box-width": width } as CSSProperties,
  };
}

/** A steady value from 0 to 1, so the fall looks the same at every start. */
function seeded(index: number, salt: number): number {
  const value = Math.sin(index * 127.1 + salt * 311.7 + 17) * 43758.5453;
  return value - Math.floor(value);
}

/** Lines rushing up past the camera. Near ones are longer, faster and brighter. */
const SPEED_LINES = Array.from({ length: 18 }, (_, index) => {
  const nearness = seeded(index, 1);
  const duration = 460 - nearness * 240;
  return {
    id: index,
    isBrand: index % 3 === 0,
    style: {
      // Spread evenly, then nudged, so they neither clump nor line up.
      left: `${((index + 0.2 + seeded(index, 2) * 0.6) / 18) * 100}%`,
      height: `${14 + nearness * 26}%`,
      width: `${2 + Math.round(nearness * 2)}px`,
      opacity: 0.25 + nearness * 0.5,
      animationDuration: `${duration}ms`,
      animationDelay: `calc(var(--launch-fall-at) + ${Math.round(seeded(index, 3) * 420)}ms)`,
      animationIterationCount: Math.ceil(FALL_MS / duration),
    } as CSSProperties,
  };
});

/** The cartridge is 208 units tall in the mark's 256 grid, and centred in it. */
const CARTRIDGE_SHARE = 208 / 256;

/**
 * The launch scene: the logo drops from high up, the camera follows it down,
 * and it lands in the one empty slot of a box holding the user's games. Then
 * the app shows through. It ends onboarding, starts the app and opens Big
 * Picture. Any key, click or controller button skips it, and with reduced
 * motion it is never shown.
 */
export function LaunchScene(props: LaunchSceneProps) {
  const [isReduced] = useState(isMotionReduced);
  const { mode, onDone } = props;
  const isReported = useRef(false);
  useEffect(() => {
    if (!isReduced || isReported.current) return;
    isReported.current = true;
    if (mode === "finale") markLaunchScenePlayed();
    onDone();
  }, [isReduced, mode, onDone]);
  return isReduced ? null : <Scene {...props} />;
}

function Scene({ mode, covers, fromRect, isWaiting = false, onDone }: LaunchSceneProps) {
  const { t } = useI18n();
  const layerRef = useRef<HTMLDivElement>(null);
  const logoRef = useRef<HTMLDivElement>(null);
  const isRunning = !isWaiting;
  const [broken, setBroken] = useState<ReadonlySet<string>>(() => new Set());
  // The intro cuts the P out with a mask, which WebKit does not scale with the
  // logo. Its last frame is the still logo, so that one takes the fall.
  const [isIntroOver, setIsIntroOver] = useState(mode === "finale");
  // Once the box is in view it keeps its covers: a change would reshuffle the rows.
  const [frozen, setFrozen] = useState<string | null>(null);
  // Compared by content: a caller may well build a new array on each render.
  const usable = [...new Set(covers)].filter((url) => !broken.has(url)).join("\n");
  const latestCovers = useRef(usable);
  latestCovers.current = usable;
  const packed = frozen ?? usable;
  const box = useMemo(() => packBox(packed ? packed.split("\n") : []), [packed]);
  const times = timeline(mode);

  const finish = useFinish(() => {
    // The library opens right after the finale, without a second scene.
    if (mode === "finale") markLaunchScenePlayed();
    onDone();
  });
  useKeepFocus(layerRef);
  // The button that skips the scene must not also act on the app under it.
  useEffect(() => suspendGamepadNavigation(), []);
  const skip = useRef<() => void>(() => undefined);
  skip.current = () => {
    const layer = layerRef.current;
    if (!layer) return;
    const { opacity } = getComputedStyle(layer);
    const fade = layer.animate([{ opacity }, { opacity: 0 }], {
      duration: SKIP_MS,
      fill: "forwards",
    });
    fade.onfinish = finish;
    // The fade does not end while the window is hidden.
    window.setTimeout(finish, SKIP_MS * 2);
  };
  useSkipOnInput(skip);

  // The covers load and decode during the logo's intro, below the window.
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs again for each new set of covers
  useEffect(() => {
    for (const image of layerRef.current?.querySelectorAll("img") ?? []) {
      // A cover that fails is taken out by its own onError.
      image.decode().catch(() => undefined);
    }
  }, [packed]);

  const { lift, box: boxAt, leave } = times;
  useEffect(() => {
    if (!isRunning) return;
    const introEnd = window.setTimeout(() => setIsIntroOver(true), lift);
    const freeze = window.setTimeout(() => setFrozen(latestCovers.current), boxAt);
    const backstop = window.setTimeout(finish, leave + LEAVE_MS + BACKSTOP_MS);
    return () => {
      window.clearTimeout(introEnd);
      window.clearTimeout(freeze);
      window.clearTimeout(backstop);
    };
  }, [isRunning, lift, boxAt, leave, finish]);

  // Where the onboarding's logo is, seen from this one's resting place.
  useLayoutEffect(() => {
    const logo = logoRef.current;
    if (mode !== "finale" || !logo || !fromRect || fromRect.height === 0) return;
    const { offsetHeight } = logo;
    if (offsetHeight === 0) return;
    // Offsets ignore the starting pose, which a client rectangle would include,
    // and the CSS translate that centres the logo on its left edge.
    const middleX = logo.offsetLeft;
    const middleY = logo.offsetTop + offsetHeight / 2;
    const x = fromRect.left + fromRect.width / 2 - middleX;
    const y = fromRect.top + fromRect.height / 2 - middleY;
    logo.style.setProperty("--launch-from-x", `${x}px`);
    logo.style.setProperty("--launch-from-y", `${y}px`);
    logo.style.setProperty(
      "--launch-from-scale",
      `${fromRect.height / (offsetHeight * CARTRIDGE_SHARE)}`,
    );
  }, [mode, fromRect]);

  return (
    <div
      ref={layerRef}
      tabIndex={-1}
      data-still-images
      data-mode={mode}
      data-running={isRunning}
      className={cx(
        "launch-scene fixed inset-0 z-[60] select-none overflow-hidden outline-none",
        mode === "launch" && "bg-canvas",
      )}
      style={
        {
          ...box.style,
          "--launch-travel-at": `${TRAVEL_AT_MS}ms`,
          "--launch-lift-at": `${times.lift}ms`,
          "--launch-fall-at": `${times.fall}ms`,
          "--launch-box-at": `${times.box}ms`,
          "--launch-impact-at": `${times.impact}ms`,
          "--launch-leave-at": `${times.leave}ms`,
        } as CSSProperties
      }
      onAnimationEnd={(event) => {
        if (event.target === event.currentTarget) finish();
      }}
    >
      <p role="status" className="sr-only">
        {t(mode === "launch" ? "launch-label" : "onboarding-opening")}
      </p>
      <div aria-hidden className="pointer-events-none absolute inset-0">
        <div className="launch-lines">
          {SPEED_LINES.map(({ id, isBrand, style }) => (
            <span key={id} className={isBrand ? "bg-brand" : "bg-fg-subtle"} style={style} />
          ))}
        </div>
        <div className="launch-camera">
          <div className="launch-box bg-brand">
            <div className="launch-box-face bg-surface">
              {box.slots.map(({ id, url, isLogo, style }) =>
                isLogo ? (
                  <EmptySlot key={id} />
                ) : (
                  <div key={id} className="launch-slot rounded-sm bg-canvas" style={style}>
                    {url && (
                      <img
                        src={url}
                        alt=""
                        decoding="async"
                        draggable={false}
                        onError={() => setBroken((current) => new Set(current).add(url))}
                        className="h-full w-full rounded-sm object-cover"
                      />
                    )}
                  </div>
                ),
              )}
            </div>
          </div>
        </div>
        <div className="launch-fall">
          <div ref={logoRef} className="launch-logo">
            <div className="launch-size">
              <div className="launch-trail">
                <span className="bg-brand" />
                <span className="bg-brand" />
                <span className="bg-brand" />
              </div>
              {/* Mounting starts the logo's intro, so it waits for the scene. */}
              {(mode === "finale" || isRunning) && (
                <Logo variant="mark" isAnimated={!isIntroOver} className="relative h-full w-full" />
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

/** The logo's place: a recess in the cartridge's own shape, and the ring its landing sends out. */
function EmptySlot() {
  return (
    <div className="launch-slot">
      <svg aria-hidden="true" viewBox="56 24 144 208" overflow="visible" className="h-full w-full">
        <path d={CARTRIDGE} className="fill-canvas stroke-border-strong" strokeWidth={3} />
        <path d={CARTRIDGE} className="launch-ring fill-none stroke-brand" strokeWidth={5} />
      </svg>
    </div>
  );
}

/** Calls the latest `onDone`, and only once. */
function useFinish(onDone: () => void): () => void {
  const latest = useRef(onDone);
  latest.current = onDone;
  const [finish] = useState(() => {
    let isDone = false;
    return () => {
      if (isDone) return;
      isDone = true;
      latest.current();
    };
  });
  return finish;
}

/**
 * Holds the focus while the scene covers the app, so the button that skips
 * it does not also press something underneath. Gives it back at the end, to
 * whatever the app focused last.
 */
function useKeepFocus(layerRef: RefObject<HTMLDivElement | null>) {
  useEffect(() => {
    const layer = layerRef.current;
    if (!layer) return;
    let previous = document.activeElement;
    layer.focus({ preventScroll: true });
    const onFocusIn = (event: FocusEvent) => {
      if (event.target === layer || !(event.target instanceof HTMLElement)) return;
      // An open dialog is above the scene and keeps its focus.
      if (event.target.closest("dialog[open]")) return;
      previous = event.target;
      layer.focus({ preventScroll: true });
    };
    document.addEventListener("focusin", onFocusIn);
    return () => {
      document.removeEventListener("focusin", onFocusIn);
      if (previous instanceof HTMLElement && previous.isConnected) {
        previous.focus({ preventScroll: true });
      }
    };
  }, [layerRef]);
}

/** Runs `skip` once, on the first key, click or controller button. */
function useSkipOnInput(skip: RefObject<() => void>) {
  useEffect(() => {
    const mountedAt = performance.now();
    let hasSkipped = false;
    const run = () => {
      if (hasSkipped) return;
      hasSkipped = true;
      skip.current();
    };
    const onKeyDown = (event: KeyboardEvent) => {
      // F11 still leaves Big Picture. Other keys belong to the scene.
      if (event.key !== "F11") {
        event.preventDefault();
        event.stopPropagation();
      }
      // A key still held from the button that opened the scene is not a skip.
      if (!event.repeat) run();
    };
    const onPointerDown = (event: PointerEvent) => {
      if (event.timeStamp - mountedAt >= DOUBLE_CLICK_MS) run();
    };
    window.addEventListener("keydown", onKeyDown, { capture: true });
    window.addEventListener("pointerdown", onPointerDown, { capture: true });

    // Only a new press counts: the button that opened the scene may still be down.
    const heldIn = (buttons: readonly { pressed: boolean }[]): ReadonlySet<number> =>
      new Set(buttons.flatMap((button, index) => (button.pressed ? [index] : [])));
    const isNewPress = (atStart: ReadonlySet<number> | null) => {
      let held = atStart;
      return (buttons: readonly { pressed: boolean }[]) => {
        const before = held;
        held = heldIn(buttons);
        return before !== null && [...held].some((index) => !before.has(index));
      };
    };
    // Polled on every frame, so the first sample says what was already held.
    const isPadPressed = isNewPress(null);
    let frame = 0;
    const poll = () => {
      const pads = navigator.getGamepads().filter((pad) => pad?.connected);
      const buttons = pads.flatMap((pad) => pad?.buttons ?? []);
      if (isPadPressed(buttons)) run();
      frame = requestAnimationFrame(poll);
    };
    frame = requestAnimationFrame(poll);

    // WebKitGTK may see no controller; the backend then sends what it reads. It
    // only sends changes: its first one here may well be the press itself.
    const isBridgePressed = isNewPress(heldIn(bridgedPad()?.buttons ?? []));
    const stopBridge = onBridgedPadChange(() => {
      if (isBridgePressed(bridgedPad()?.buttons ?? []) && document.hasFocus()) run();
    });

    return () => {
      window.removeEventListener("keydown", onKeyDown, { capture: true });
      window.removeEventListener("pointerdown", onPointerDown, { capture: true });
      cancelAnimationFrame(frame);
      stopBridge();
    };
  }, [skip]);
}
