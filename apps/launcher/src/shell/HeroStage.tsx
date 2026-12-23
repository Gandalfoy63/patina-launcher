import { cx, isMotionReduced } from "@patina/ui";
import { useEffect, useRef } from "react";
import { untilDrawable } from "../lib/artMemory";
import { type HeroArt, useHeroArt } from "../lib/heroStage";
import { useBootstrap } from "../lib/queries";
import { softPicture } from "./SoftArt";
import "./shell.css";

const FADE_MS = 400;
const LEAVE_MS = 200;
/** A picture that takes longer than this gives way to the backdrop. */
const LOAD_LIMIT_MS = 4000;

type Stage = { root: HTMLElement; below: HTMLImageElement; above: HTMLImageElement };

/** Loads `src` into a picture that is out of sight. False when it cannot be shown. */
async function put(image: HTMLImageElement, src: string): Promise<boolean> {
  if (image.getAttribute("src") !== src) {
    const hasLoaded = await new Promise<boolean>((resolve) => {
      image.onload = () => resolve(true);
      image.onerror = () => resolve(false);
      window.setTimeout(() => resolve(false), LOAD_LIMIT_MS);
      image.src = src;
    });
    if (!hasLoaded) {
      // With its address left on it, the next try would take it for loaded.
      image.removeAttribute("src");
      return false;
    }
  }
  await untilDrawable(image);
  // Drawn into its layer first, still unseen, so the fade starts with a whole picture.
  await nextFrame();
  await nextFrame();
  return true;
}

const nextFrame = () => new Promise((resolve) => requestAnimationFrame(resolve));

async function fade(element: HTMLElement, to: number, duration: number) {
  const from = Number(getComputedStyle(element).opacity);
  element.style.opacity = String(to);
  if (from === to || duration === 0 || isMotionReduced()) return;
  const animation = element.animate([{ opacity: from }, { opacity: to }], {
    duration,
    easing: "ease-in-out",
  });
  await animation.finished.catch(() => undefined);
}

/**
 * Two pictures, one above the other, for as long as Big Picture is open. The
 * lower one is always solid; the upper one fades in over it, or away to show
 * the next picture put below. So nothing dark ever shows between two arts, no
 * layer is made or dropped, and arts that came and went meanwhile are skipped.
 */
function runStage({ root, below, above }: Stage) {
  let wanted: HeroArt | null = null;
  let shown: HeroArt | null = null;
  let isAboveShown = false;
  let isBusy = false;
  let isOver = false;

  const show = async (art: HeroArt): Promise<"shown" | "failed" | "passed"> => {
    const src = art.isSoft ? await softPicture(art.src) : art.src;
    const front = isAboveShown ? above : below;
    if (src !== null && front.getAttribute("src") === src) return "shown";
    const hidden = isAboveShown ? below : above;
    const isReady = src !== null && (await put(hidden, src));
    // Another art was asked for meanwhile: this one is not worth a fade.
    if (wanted !== art) return "passed";
    if (!isReady) return "failed";
    isAboveShown = !isAboveShown;
    const isDark = Number(getComputedStyle(root).opacity) === 0;
    await fade(above, isAboveShown ? 1 : 0, isDark ? 0 : FADE_MS);
    return "shown";
  };

  const pump = async () => {
    if (isBusy) return;
    isBusy = true;
    while (!isOver && wanted !== shown) {
      const art = wanted;
      const outcome = art === null ? "failed" : await show(art);
      if (outcome === "passed") continue;
      shown = art;
      const isThere = outcome === "shown";
      await fade(root, isThere ? 1 : 0, isThere ? FADE_MS : LEAVE_MS);
    }
    isBusy = false;
  };

  return {
    ask: (art: HeroArt | null) => {
      wanted = art;
      void pump();
    },
    end: () => {
      isOver = true;
    },
  };
}

/**
 * The focused game's art behind Big Picture's home, under a scrim that keeps
 * text readable. It lives in the shell, so it is still there on the way back.
 */
export function HeroStage() {
  const art = useHeroArt();
  const bootstrap = useBootstrap().data;
  const isMoving = bootstrap?.settings.big_picture_motion ?? true;
  // WebKitGTK draws a large picture in tiles, and shows the seams between them
  // as thin dark lines once it moves. So on Linux only the light changes.
  const canPan = bootstrap?.platform !== "linux";
  const root = useRef<HTMLDivElement>(null);
  const below = useRef<HTMLImageElement>(null);
  const above = useRef<HTMLImageElement>(null);
  const stage = useRef<ReturnType<typeof runStage>>(null);
  useEffect(() => {
    if (!root.current || !below.current || !above.current) return;
    const running = runStage({
      root: root.current,
      below: below.current,
      above: above.current,
    });
    stage.current = running;
    return running.end;
  }, []);
  useEffect(() => stage.current?.ask(art), [art]);

  const picture =
    "absolute inset-0 h-full w-full object-cover will-change-[opacity] [&:not([src])]:invisible";
  return (
    <div
      ref={root}
      aria-hidden
      data-still-images
      className="pointer-events-none fixed inset-0 -z-10 overflow-hidden bg-canvas opacity-0 will-change-[opacity]"
    >
      <div
        className={cx(
          "absolute",
          canPan ? "-inset-[4%]" : "inset-0",
          canPan && isMoving && "hero-pan",
        )}
      >
        <img ref={below} alt="" draggable={false} className={picture} />
        <img ref={above} alt="" draggable={false} className={cx(picture, "opacity-0")} />
      </div>
      {!canPan && isMoving && (
        <div className="hero-light absolute inset-0 bg-canvas will-change-[opacity]" />
      )}
      <div className="absolute inset-0 bg-linear-to-t from-canvas via-canvas/75 to-transparent will-change-transform" />
    </div>
  );
}
