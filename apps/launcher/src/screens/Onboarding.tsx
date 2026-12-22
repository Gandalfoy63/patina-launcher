import { cx, waitForMotion } from "@patina/ui";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import {
  type ReactNode,
  useCallback,
  useEffect,
  useEffectEvent,
  useMemo,
  useRef,
  useState,
} from "react";
import { QueryError } from "../components/ErrorMessage";
import { ReorganizeDialog } from "../components/ReorganizeRoms";
import { useI18n } from "../i18n/I18nProvider";
import { installGamepadNavigation } from "../lib/gamepad";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import { installKeyboardNavigation } from "../lib/spatialNavigation";
import { OnScreenKeyboard } from "../shell/OnScreenKeyboard";
import { DepotStep } from "./onboarding/DepotStep";
import { DriveStep, type FolderChoice, NO_FOLDER_CHOICE } from "./onboarding/DriveStep";
import { Gather } from "./onboarding/Gather";
import { Progress } from "./onboarding/Progress";
import { StageLogo } from "./onboarding/StageLogo";
import {
  INITIAL_LOGO,
  PREVIOUS_STEP,
  STEP_LOGO,
  STEP_ORDER,
  StageContext,
  type StageLogoState,
  type StepId,
  type StepPhase,
  type StepProps,
  TIMING,
} from "./onboarding/stage";
import { TasteStep } from "./onboarding/TasteStep";
import { Welcome } from "./onboarding/Welcome";

/**
 * First run, as one continuous scene: steps come and go on a full-window
 * stage while a single logo stays and moves between them.
 */
export function Onboarding() {
  const { t } = useI18n();
  const client = useQueryClient();
  const { step, phase, goTo, stage } = useStage();
  const [isOrganizing, setIsOrganizing] = useState(false);
  // Kept here, so going back to the Depot step does not lose the chosen folder.
  const [folderChoice, setFolderChoice] = useState<FolderChoice>(NO_FOLDER_CHOICE);
  // The finale emptied the stage: no step may come back after it, even on a retry.
  const [hasFinished, setHasFinished] = useState(false);

  const complete = useMutation({
    mutationFn: (path: string | null) => api.completeOnboarding(path),
    onSuccess: async () => {
      // ROMs found outside the library layout: offer to organize them first.
      // Without a plan setup goes on; Settings offers the same thing later.
      const plan = await api.planReorganization().catch(() => null);
      if (plan && plan.items.length > 0) {
        client.setQueryData(keys.reorganizePlan, plan);
        setIsOrganizing(true);
        return;
      }
      void goTo("drive", "taste");
    },
  });
  // Stays true once saved, so nothing can save twice while the step leaves.
  const isCompleting = complete.isPending || complete.isSuccess;

  const enterLibrary = useMutation({
    mutationFn: async () => {
      await client.invalidateQueries({ queryKey: keys.games });
      await client.refetchQueries({ queryKey: keys.bootstrap }, { throwOnError: true });
    },
  });

  const next = STEP_ORDER[STEP_ORDER.indexOf(step) + 1];
  const previous = PREVIOUS_STEP[step];
  const stepProps: StepProps = {
    phase,
    onNext: () => {
      if (next) void goTo(step, next);
    },
    onBack: previous ? () => void goTo(step, previous) : undefined,
  };

  useFocusNavigation(() => {
    // Setup is being saved: the drive step locks its own Back too.
    if (previous && !isCompleting) void goTo(step, previous);
  });

  const steps: Record<StepId, () => ReactNode> = {
    welcome: () => <Welcome {...stepProps} />,
    gather: () => <Gather {...stepProps} />,
    depot: () => <DepotStep {...stepProps} />,
    drive: () => (
      <DriveStep
        {...stepProps}
        folderChoice={folderChoice}
        onFolderChoice={setFolderChoice}
        onComplete={(path) => {
          if (!isCompleting) complete.mutate(path);
        }}
        isCompleting={isCompleting}
        completeError={complete.error}
      />
    ),
    taste: () => (
      <TasteStep
        {...stepProps}
        onFinished={() => {
          setHasFinished(true);
          enterLibrary.mutate();
        }}
      />
    ),
  };

  return (
    <StageContext value={stage}>
      <main data-still-images className="relative h-full overflow-hidden bg-canvas">
        {hasFinished ? (
          <div
            className="absolute inset-0 flex items-center justify-center p-8"
            aria-busy={!enterLibrary.isError}
          >
            {enterLibrary.isError ? (
              <QueryError error={enterLibrary.error} onRetry={() => enterLibrary.mutate()} />
            ) : (
              // Shows late: the library usually opens before it is needed.
              <p role="status" className="launch-late text-fg-muted text-lg">
                {t("onboarding-opening")}
              </p>
            )}
          </div>
        ) : (
          <>
            {/* First, so a step's own layers (the finale's box) can cover it. */}
            {/* The finale hides the logo and draws its own; the pips go with it. */}
            <div
              className={cx(
                "transition-opacity duration-(--duration-slow)",
                stage.logo.placement === "hidden" && "opacity-0",
              )}
            >
              <Progress step={step} />
            </div>
            {/* Not wrapped: a wrapper with its own stacking context would trap a step's layers. */}
            {steps[step]()}
            <StageLogo />
          </>
        )}
        {/* For the Depot link, the only text field of setup. It reads the games for its
            suggestions, so it must not mount before the first import. */}
        {step === "depot" && <OnScreenKeyboard />}
        <ReorganizeDialog
          isOpen={isOrganizing}
          onClose={() => {
            setIsOrganizing(false);
            void goTo("drive", "taste");
          }}
        />
      </main>
    </StageContext>
  );
}

/** Arrow keys and controllers, which the shell only installs once setup is over. */
function useFocusNavigation(onBack: () => void) {
  const goBack = useEffectEvent(onBack);
  useEffect(() => installKeyboardNavigation(), []);
  useEffect(() => installGamepadNavigation({ onBack: () => goBack() }), []);
}

/** The current step, its phase, the logo's state, and the way from one step to the next. */
function useStage() {
  const [step, setStep] = useState<StepId>("welcome");
  const [phase, setPhase] = useState<StepPhase>("enter");
  const [logo, setLogoState] = useState<StageLogoState>(INITIAL_LOGO);
  // Refs, not state: two calls in the same tick must see each other.
  const shownStep = useRef<StepId>("welcome");
  const isLeaving = useRef(false);
  const spinEndWaiters = useRef(new Set<() => void>());

  const setLogo = useCallback(
    (change: Partial<StageLogoState>) => setLogoState((current) => ({ ...current, ...change })),
    [],
  );

  const goTo = useCallback(
    async (from: StepId, target: StepId) => {
      // A second click while the step leaves changes nothing, and neither does
      // a step that is already gone. Leaving during the entrance is fine:
      // nobody has to wait for an animation to end.
      if (isLeaving.current || from !== shownStep.current) return;
      isLeaving.current = true;
      setPhase("exit");
      await waitForMotion(TIMING.stepExit);
      isLeaving.current = false;
      shownStep.current = target;
      setStep(target);
      setPhase("enter");
      setLogo(STEP_LOGO[target]);
      await waitForMotion(TIMING.stepEnter);
      if (shownStep.current === target && !isLeaving.current) setPhase("idle");
    },
    [setLogo],
  );

  const waitForSpinEnd = useCallback(
    () =>
      Promise.race([
        new Promise<void>((resolve) => spinEndWaiters.current.add(resolve)),
        waitForMotion(TIMING.spinEnd),
      ]),
    [],
  );
  const reportSpinEnd = useCallback(() => {
    for (const resolve of spinEndWaiters.current) resolve();
    spinEndWaiters.current.clear();
  }, []);

  const stage = useMemo(
    () => ({ logo, setLogo, waitForSpinEnd, reportSpinEnd }),
    [logo, setLogo, waitForSpinEnd, reportSpinEnd],
  );
  return { step, phase, goTo, stage };
}
