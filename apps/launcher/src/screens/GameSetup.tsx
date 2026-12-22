import type { SetupPlan } from "@patina/bindings/SetupPlan";
import type { SetupStep } from "@patina/bindings/SetupStep";
import { Badge, Button, Checkbox, Dialog } from "@patina/ui";
import { useMutation } from "@tanstack/react-query";
import { CircleAlert, CircleCheck, Play, Wrench } from "lucide-react";
import { useRef, useState } from "react";
import { describeError } from "../components/ErrorMessage";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";

type StepState = "todo" | "running" | "done" | "failed";

type GameSetupProps = {
  gameId: string;
  plan: SetupPlan;
  isOpen: boolean;
  onClose: () => void;
  /** Called once setup is recorded, to start the game. */
  onFinished: () => void;
};

/**
 * Steps a PC game needs before its first launch. A Depot manifest is run as
 * written; a detected list is a checklist the player can send to the owner.
 */
export function GameSetup({ gameId, plan, isOpen, onClose, onFinished }: GameSetupProps) {
  const { t } = useI18n();
  const [states, setStates] = useState<StepState[]>(() => plan.steps.map(() => "todo"));
  const [errors, setErrors] = useState<Record<number, string>>({});
  const [isReporting, setIsReporting] = useState(plan.can_report);
  const setState = (index: number, value: StepState) =>
    setStates((previous) => previous.map((state, at) => (at === index ? value : state)));

  const run = useMutation({
    mutationFn: (index: number) => api.runSetupStep(gameId, index),
    onMutate: (index) => setState(index, "running"),
    onSuccess: (_data, index) => {
      setState(index, "done");
      // The Run button turns into a badge: move on to the next step, or Play.
      if (isRunningAll.current) return;
      requestAnimationFrame(() => {
        const next = document.querySelector<HTMLElement>("[data-setup-run]:not([disabled])");
        (next ?? document.querySelector<HTMLElement>("[data-setup-play]"))?.focus();
      });
    },
    onError: (error, index) => {
      setState(index, "failed");
      setErrors((previous) => ({ ...previous, [index]: describeError(t, error) }));
    },
  });
  const finish = useMutation({
    mutationFn: (report: boolean) =>
      api.finishSetup(
        gameId,
        states.flatMap((state, index) => (state === "done" ? [index] : [])),
        report,
      ),
    onSuccess: onFinished,
  });
  const isBusy = run.isPending || finish.isPending;
  const runnable = plan.steps.flatMap((step, index) =>
    step.kind === "run" || (step.kind === "winetricks" && plan.can_run_winetricks) ? [index] : [],
  );
  const isRunningAll = useRef(false);
  // A Depot manifest runs in one go, in order, and stops at the first failure.
  const runAll = async (): Promise<boolean> => {
    isRunningAll.current = true;
    try {
      for (const index of runnable) {
        if (states[index] === "done") continue;
        await run.mutateAsync(index);
      }
      return true;
    } catch {
      return false;
    } finally {
      isRunningAll.current = false;
    }
  };
  const hasStepsLeft =
    plan.origin === "depot" && runnable.some((index) => states[index] !== "done");
  const play = async () => {
    if (hasStepsLeft && !(await runAll())) return;
    finish.mutate(plan.can_report && isReporting);
  };
  const isDone = (index: number) => states[index] === "done";

  return (
    <Dialog
      isOpen={isOpen}
      size="lg"
      title={t("setup-title")}
      closeLabel={t("action-close")}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" disabled={isBusy} onClick={() => finish.mutate(false)}>
            {t("action-skip-setup")}
          </Button>
          <Button
            variant="primary"
            icon={Play}
            data-autofocus
            data-setup-play
            isLoading={finish.isPending || run.isPending}
            onClick={() => void play()}
          >
            {hasStepsLeft ? t("action-setup-and-play") : t("action-finish-and-play")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <p className="text-fg-muted">
          {plan.origin === "depot" ? t("setup-from-depot") : t("setup-detected")}
        </p>
        <ol className="flex flex-col gap-2">
          {plan.steps.map((step, index) => (
            <li
              // Steps have no id and the list never reorders.
              // biome-ignore lint/suspicious/noArrayIndexKey: the plan is fixed while the dialog is open
              key={index}
              className="flex flex-col gap-2 rounded-md border border-border bg-surface px-4 py-3"
            >
              <div className="flex min-h-10 items-center justify-between gap-4">
                <StepLabel step={step} />
                <StepAction
                  step={step}
                  state={states[index] ?? "todo"}
                  canRunWinetricks={plan.can_run_winetricks}
                  isBusy={isBusy}
                  onRun={() => run.mutate(index)}
                  onToggle={(checked) => setState(index, checked ? "done" : "todo")}
                  isChecked={isDone(index)}
                />
              </div>
              {states[index] === "failed" && errors[index] && (
                <p role="alert" className="flex items-center gap-2 text-danger text-sm">
                  <CircleAlert aria-hidden size={14} />
                  {errors[index]}
                </p>
              )}
            </li>
          ))}
        </ol>
        {plan.can_report && (
          <Checkbox
            label={t("setup-report")}
            description={t("setup-report-help")}
            checked={isReporting}
            onChange={setIsReporting}
          />
        )}
        {finish.isError && (
          <p role="alert" className="flex items-center gap-2 text-danger">
            <CircleAlert aria-hidden size={16} />
            {describeError(t, finish.error)}
          </p>
        )}
      </div>
    </Dialog>
  );
}

function StepLabel({ step }: { step: SetupStep }) {
  const { t } = useI18n();
  if (step.kind === "winetricks") {
    return (
      <div className="min-w-0">
        <p className="font-semibold text-fg">{t("setup-winetricks")}</p>
        <p className="truncate text-fg-subtle text-sm">{step.verbs.join(" ")}</p>
      </div>
    );
  }
  return (
    <div className="min-w-0">
      <p className="font-semibold text-fg">{step.label}</p>
      {step.kind === "run" && <p className="truncate text-fg-subtle text-sm">{step.path}</p>}
    </div>
  );
}

function StepAction({
  step,
  state,
  canRunWinetricks,
  isBusy,
  isChecked,
  onRun,
  onToggle,
}: {
  step: SetupStep;
  state: StepState;
  canRunWinetricks: boolean;
  isBusy: boolean;
  isChecked: boolean;
  onRun: () => void;
  onToggle: (checked: boolean) => void;
}) {
  const { t } = useI18n();
  if (step.kind === "manual") {
    return <Checkbox label={t("setup-manual-done")} checked={isChecked} onChange={onToggle} />;
  }
  if (step.kind === "winetricks" && !canRunWinetricks) {
    return <Badge>{t("setup-linux-only")}</Badge>;
  }
  if (state === "done") {
    return (
      <Badge tone="success" icon={CircleCheck} className="land-in">
        {t("setup-step-done")}
      </Badge>
    );
  }
  return (
    <Button
      data-setup-run
      icon={Wrench}
      isLoading={state === "running"}
      disabled={isBusy && state !== "running"}
      onClick={onRun}
    >
      {state === "failed" ? t("action-retry") : t("action-run-step")}
    </Button>
  );
}
