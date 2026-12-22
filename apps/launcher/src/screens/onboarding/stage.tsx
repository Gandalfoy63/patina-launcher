import { createContext, useContext } from "react";

/**
 * The onboarding stage: one full-window scene. A single logo (StageLogo)
 * stays on screen through every step and moves between placements; steps
 * tell it where to be and what to do through `useStageLogo()`.
 */

export type StepId = "welcome" | "gather" | "depot" | "drive" | "taste";

/** `enter` plays the step's entrance, `exit` its leave; `idle` is in between. */
export type StepPhase = "enter" | "idle" | "exit";

export type StepProps = {
  phase: StepPhase;
  /** Leaves this step: the orchestrator plays `exit`, then the next step. */
  onNext: () => void;
  onBack?: () => void;
};

/** The order of the steps, which is also what the progress pips count. */
export const STEP_ORDER: readonly StepId[] = ["welcome", "gather", "depot", "drive", "taste"];

/** Where Back leads. Never out of taste: setup is already saved by then. */
export const PREVIOUS_STEP: Partial<Record<StepId, StepId>> = {
  depot: "gather",
  drive: "depot",
};

/**
 * Where the stage logo sits, as fractions of the stage and a cartridge
 * height in pixels.
 * - hero: the full logo, centred under the welcome title
 * - center: the mark alone in the middle (loading, the gathered games)
 * - top: the mark small, top centre (Depot, drive and taste steps)
 * - hidden: faded out (the launch scene takes over)
 */
export type LogoPlacement = "hero" | "center" | "top" | "hidden";

export const PLACEMENTS: Record<LogoPlacement, { x: number; y: number; size: number }> = {
  hero: { x: 0.5, y: 0.5, size: 160 },
  center: { x: 0.5, y: 0.46, size: 136 },
  top: { x: 0.5, y: 0.1, size: 56 },
  hidden: { x: 0.5, y: 0.1, size: 56 },
};

/**
 * What the logo does.
 * - intro: the logo's own intro (the P flies in), played on entering
 * - spin: turns in place while something loads
 * - still: at rest
 */
export type LogoMotion = "intro" | "spin" | "still";

export type StageLogoState = {
  placement: LogoPlacement;
  /** `patina` is the cartridge P; `depot` is the Depot's stack. Changing it morphs. */
  form: "patina" | "depot";
  motion: LogoMotion;
  /** Only in the hero placement: "atina" sinks out when true and rises back when false. */
  isWordHidden: boolean;
};

export const INITIAL_LOGO: StageLogoState = {
  placement: "hero",
  form: "patina",
  motion: "intro",
  isWordHidden: false,
};

/**
 * What each step starts from. The orchestrator applies it as the step
 * appears, so a step that never touches the logo still finds it in place.
 */
export const STEP_LOGO: Record<StepId, Partial<StageLogoState>> = {
  welcome: INITIAL_LOGO,
  gather: { placement: "center", form: "patina" },
  depot: { placement: "top", form: "depot", motion: "still" },
  drive: { placement: "top", form: "patina", motion: "still" },
  taste: { placement: "top", form: "patina", motion: "still" },
};

/** Timings shared by the stage and the steps, in milliseconds. */
export const TIMING = {
  /** A step's exit before the next one enters. */
  stepExit: 450,
  /** A step's entrance. */
  stepEnter: 600,
  /** The logo moving between placements. */
  logoMove: 700,
  /** The logo morphing between the Patina and Depot forms. */
  logoMorph: 650,
  /** The longest the logo needs to finish its turn, and a little more. */
  spinEnd: 1400,
} as const;

type StageContextValue = {
  logo: StageLogoState;
  setLogo: (change: Partial<StageLogoState>) => void;
  /**
   * Resolves when the logo, told to stop spinning, ends its turn and takes
   * the knock. Gives up after `TIMING.spinEnd`.
   */
  waitForSpinEnd: () => Promise<void>;
  /** For StageLogo: the turn has ended. */
  reportSpinEnd: () => void;
};

export const StageContext = createContext<StageContextValue | null>(null);

export function useStageLogo(): StageContextValue {
  const value = useContext(StageContext);
  if (!value) throw new Error("useStageLogo needs the onboarding stage");
  return value;
}
