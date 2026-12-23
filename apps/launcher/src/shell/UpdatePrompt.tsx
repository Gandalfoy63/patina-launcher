import type { AppUpdateState } from "@patina/bindings/AppUpdateState";
import type { AppUpdateStatus } from "@patina/bindings/AppUpdateStatus";
import { Button, cx, Dialog, formatBytes, Progress } from "@patina/ui";
import { useMutation } from "@tanstack/react-query";
import {
  Circle,
  CircleAlert,
  CircleCheck,
  Download,
  ExternalLink,
  FileText,
  LoaderCircle,
  RotateCw,
  Wrench,
} from "lucide-react";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { describeError } from "../components/ErrorMessage";
import { type Translate, useI18n } from "../i18n/I18nProvider";
import {
  describeFailure,
  useAppUpdate,
  useAppUpdateAction,
  useAppUpdateEvents,
} from "../lib/appUpdate";
import { useBigPicture } from "../lib/bigPicture";
import { api } from "../lib/ipc";

const STEPS = ["downloading", "checking", "installing", "restarting"] as const;
type Step = (typeof STEPS)[number];
type StepState = Extract<AppUpdateState, { kind: Step }>;

const isStep = (state: AppUpdateState): state is StepState =>
  STEPS.some((step) => step === state.kind);

/** The bar, how much is here, and which of the four steps runs. */
function UpdateProgress({ state }: { state: StepState }) {
  const { t, locale } = useI18n();
  const current = STEPS.indexOf(state.kind);
  const isDownloading = state.kind === "downloading";
  const total = isDownloading ? state.total : null;
  const received = isDownloading ? state.received : 0;
  const value = total ? received / total : undefined;
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-col gap-2">
        <div className="flex items-baseline justify-between gap-4">
          <p role="status" className="font-semibold text-fg">
            {t(`app-update-step-${state.kind}`)}
          </p>
          {value !== undefined && (
            <p className="text-fg tabular-nums">
              {t("app-update-percent", { percent: Math.floor(value * 100) })}
            </p>
          )}
        </div>
        <Progress value={value} label={t("app-update-progress")} className="h-2" />
        {/* Keeps its line in every step, so the dialog never changes height. */}
        <p className="min-h-5 text-fg-muted tabular-nums">
          {total !== null &&
            t("app-update-amount", {
              received: formatBytes(locale, received),
              total: formatBytes(locale, total),
            })}
        </p>
      </div>
      <ol aria-label={t("app-update-steps")} className="flex flex-col gap-2">
        {STEPS.map((step, index) => {
          const isDone = index < current;
          const isCurrent = index === current;
          const Icon = isDone ? CircleCheck : isCurrent ? LoaderCircle : Circle;
          return (
            <li
              key={step}
              aria-current={isCurrent ? "step" : undefined}
              className={cx("flex items-center gap-2", isCurrent ? "text-fg" : "text-fg-muted")}
            >
              <Icon
                aria-hidden
                size={16}
                className={cx(isDone && "text-success", isCurrent && "animate-spin text-accent")}
              />
              {t(`app-update-step-${step}`)}
              {isDone && <span className="sr-only">{t("app-update-step-done")}</span>}
            </li>
          );
        })}
      </ol>
      <p className="text-fg-muted">
        {t(state.kind === "restarting" ? "app-update-restarting-now" : "app-update-by-itself")}
      </p>
    </div>
  );
}

/** Each paragraph takes focus, so arrow keys and a controller scroll through them. */
function Notes({ text }: { text: string }) {
  const { t } = useI18n();
  const paragraphs = text.split(/\n\s*\n/).filter((paragraph) => paragraph.trim() !== "");
  return (
    <section
      aria-label={t("action-whats-new")}
      className="reveal-in flex max-h-64 flex-col gap-3 overflow-y-auto rounded-md bg-surface p-4"
    >
      {paragraphs.map((paragraph, index) => (
        <p
          // biome-ignore lint/suspicious/noArrayIndexKey: the text never changes order
          key={index}
          // biome-ignore lint/a11y/noNoninteractiveTabindex: a controller scrolls by moving focus
          tabIndex={0}
          className="whitespace-pre-line break-words rounded-sm text-fg-muted outline-none focus-visible:ring-2 focus-visible:ring-focus"
        >
          {paragraph}
        </p>
      ))}
    </section>
  );
}

function titleOf(t: Translate, state: AppUpdateState): string {
  switch (state.kind) {
    case "available":
      return t("app-update-ready-title", { version: state.version });
    case "waiting_for_game":
      return t("app-update-waiting-title");
    case "failed":
      if (state.reason === "cannot_go_back") return t("app-update-not-undone-title");
      return t(state.is_repair ? "app-update-repair-failed-title" : "app-update-failed-title");
    case "rolled_back":
      return t("app-update-rolled-back-title", { version: state.current_version });
    case "install_missing":
      return t(state.is_damaged ? "app-update-broken-title" : "app-update-missing-title");
    case "repaired":
      return t("app-update-repaired-title");
    default:
      return t("app-update-busy-title");
  }
}

function LogButton() {
  const { t } = useI18n();
  const openLog = useMutation({ mutationFn: api.openAppUpdateLog });
  // A text editor over Big Picture would strand someone with a controller.
  if (useBigPicture().data?.is_on) return null;
  return (
    <div className="flex flex-col items-start gap-2">
      <Button
        variant="ghost"
        size="sm"
        icon={FileText}
        isLoading={openLog.isPending}
        onClick={() => openLog.mutate()}
      >
        {t("action-open-update-log")}
      </Button>
      {openLog.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, openLog.error)}
        </p>
      )}
    </div>
  );
}

function Body({ state, areNotesOpen }: { state: AppUpdateState; areNotesOpen: boolean }) {
  const { t, locale } = useI18n();
  if (isStep(state)) return <UpdateProgress state={state} />;
  switch (state.kind) {
    case "available":
      return (
        <div className="flex flex-col gap-4">
          <p className="text-fg-muted">
            {t("app-update-ready-text", { current: state.current_version })}
          </p>
          {state.has_failed && (
            <p className="flex items-start gap-2 text-warning">
              <CircleAlert aria-hidden size={16} className="mt-0.5 shrink-0" />
              {t("app-updates-failed-before")}
            </p>
          )}
          {areNotesOpen && state.notes && <Notes text={state.notes} />}
        </div>
      );
    case "waiting_for_game":
      return <p className="text-fg-muted">{t("app-update-waiting-text")}</p>;
    case "failed":
      return (
        <div className="flex flex-col gap-3">
          <p role="alert" className="flex items-start gap-2 text-fg">
            <CircleAlert aria-hidden size={16} className="mt-0.5 shrink-0 text-danger" />
            {describeFailure(t, locale, state)}
          </p>
          {state.reason !== "cannot_go_back" && (
            <p className="text-fg-muted">
              {t(state.is_repair ? "app-update-still-missing" : "app-update-unchanged")}
            </p>
          )}
          <LogButton />
        </div>
      );
    case "rolled_back":
      return (
        <div className="flex flex-col gap-3">
          <p className="text-fg">
            {t("app-update-rolled-back-text", { failed: state.failed_version })}
          </p>
          <p className="text-fg-muted">
            {t("app-update-rolled-back-next", { failed: state.failed_version })}
          </p>
          <LogButton />
        </div>
      );
    case "install_missing":
      return (
        <p className="text-fg-muted">
          {t(state.is_damaged ? "app-update-broken-text" : "app-update-missing-text")}
        </p>
      );
    case "repaired":
      return (
        <p className="flex items-center gap-2 text-fg-muted">
          <CircleCheck aria-hidden size={16} className="text-success" />
          {t("app-update-repaired-text")}
        </p>
      );
    default:
      return null;
  }
}

const PREVIEW_BYTES = 90_000_000;
const PREVIEW_DOWNLOAD_MS = 4000;
const PREVIEW_STEP_MS = 1500;
const PREVIEW_TICK_MS = 100;

/** The update window going through its steps with made-up numbers. Nothing is downloaded. */
export function UpdatePreview({ version, onDone }: { version: string; onDone: () => void }) {
  const { t } = useI18n();
  const [elapsed, setElapsed] = useState(0);
  useEffect(() => {
    const timer = window.setInterval(
      () => setElapsed((before) => before + PREVIEW_TICK_MS),
      PREVIEW_TICK_MS,
    );
    return () => window.clearInterval(timer);
  }, []);
  const later = Math.floor((elapsed - PREVIEW_DOWNLOAD_MS) / PREVIEW_STEP_MS);
  const kind = (["checking", "installing", "restarting"] as const)[later];
  const isOver = later >= STEPS.length - 1;
  useEffect(() => {
    if (isOver) onDone();
  }, [isOver, onDone]);
  const received = Math.min(elapsed / PREVIEW_DOWNLOAD_MS, 1) * PREVIEW_BYTES;
  const state: StepState = kind
    ? { kind, version }
    : isOver
      ? { kind: "restarting", version }
      : { kind: "downloading", version, received, total: PREVIEW_BYTES };
  return (
    <Dialog
      isOpen
      title={t("developer-replay-update-title")}
      closeLabel={t("action-close")}
      onClose={onDone}
      footer={
        <Button variant="ghost" data-autofocus onClick={onDone}>
          {t("action-close")}
        </Button>
      }
    >
      <UpdateProgress state={state} />
    </Dialog>
  );
}

/**
 * Asks to update Patina, then shows how it goes until Patina restarts. It
 * cannot be closed once the update runs, and tells what went wrong, or that an
 * update did not work and the version before is back.
 */
export function UpdatePrompt() {
  useAppUpdateEvents();
  const status = useAppUpdate().data;
  return status ? <UpdateDialog status={status} /> : null;
}

function UpdateDialog({ status }: { status: AppUpdateStatus }) {
  const { t } = useI18n();
  const { state, is_prompted: isOpen, download_page: downloadPage } = status;
  const [areNotesOpen, setAreNotesOpen] = useState(false);
  const install = useAppUpdateAction(() => api.installAppUpdate(false));
  const installAfterGame = useAppUpdateAction(() => api.installAppUpdate(true));
  const repair = useAppUpdateAction(api.repairApp);
  const cancel = useAppUpdateAction(api.cancelAppUpdate);
  const dismiss = useAppUpdateAction(api.dismissAppUpdate);
  const openPage = useMutation({ mutationFn: api.openLink });
  const isLocked = isStep(state);

  // Each step has its own buttons: without this, focus stays on one that is
  // gone, and a controller has nowhere to go.
  const content = useRef<HTMLDivElement>(null);
  const { kind } = state;
  const lastKind = useRef(kind);
  useEffect(() => {
    if (!isOpen || lastKind.current === kind) return;
    lastKind.current = kind;
    const dialog = content.current?.closest("dialog");
    (dialog?.querySelector<HTMLElement>("[data-autofocus]") ?? content.current)?.focus();
  }, [isOpen, kind]);

  const error = install.error ?? installAfterGame.error ?? repair.error ?? dismiss.error;
  const later = (label: string, isFirst = false) => (
    <Button
      variant="ghost"
      data-autofocus={isFirst || undefined}
      isLoading={dismiss.isPending}
      onClick={() => dismiss.mutate()}
    >
      {label}
    </Button>
  );

  let footer: ReactNode;
  switch (state.kind) {
    case "available":
      footer = (
        <>
          {state.notes && (
            <Button
              variant="ghost"
              className="mr-auto"
              aria-expanded={areNotesOpen}
              onClick={() => setAreNotesOpen((isShown) => !isShown)}
            >
              {t("action-whats-new")}
            </Button>
          )}
          {later(t("action-update-later"))}
          <Button
            variant="primary"
            icon={Download}
            data-autofocus
            isLoading={install.isPending}
            onClick={() => install.mutate()}
          >
            {t("action-update-now")}
          </Button>
        </>
      );
      break;
    case "waiting_for_game":
    case "downloading":
      footer = (
        <>
          <Button
            variant="ghost"
            data-autofocus={state.kind === "downloading" || undefined}
            onClick={() => cancel.mutate()}
          >
            {t("action-cancel-update")}
          </Button>
          {state.kind === "waiting_for_game" && later(t("action-close"), true)}
        </>
      );
      break;
    case "failed":
      footer = (
        <>
          {later(t("action-close"))}
          {(state.reason === "read_only" || state.reason === "cannot_go_back") && downloadPage && (
            <Button
              icon={ExternalLink}
              data-autofocus={state.reason === "cannot_go_back" || undefined}
              onClick={() => openPage.mutate(downloadPage)}
            >
              {t("action-open-download-page")}
            </Button>
          )}
          {state.reason === "cannot_go_back" ? null : state.reason === "game_running" ? (
            <Button
              icon={Download}
              data-autofocus
              isLoading={installAfterGame.isPending}
              onClick={() => installAfterGame.mutate()}
            >
              {t("action-update-after-game")}
            </Button>
          ) : (
            <Button
              icon={RotateCw}
              data-autofocus
              isLoading={install.isPending || repair.isPending}
              onClick={() => (state.is_repair ? repair : install).mutate()}
            >
              {t("action-retry")}
            </Button>
          )}
        </>
      );
      break;
    case "install_missing":
      footer = (
        <>
          {later(t("action-update-later"))}
          <Button
            variant="primary"
            icon={Wrench}
            data-autofocus
            isLoading={repair.isPending}
            onClick={() => repair.mutate()}
          >
            {t("action-repair-patina")}
          </Button>
        </>
      );
      break;
    case "rolled_back":
    case "repaired":
      footer = later(t("action-close"), true);
      break;
    default:
      // The button stays in its place, so the dialog does not jump at each step.
      footer = isLocked && (
        <Button variant="ghost" disabled>
          {t("action-cancel-update")}
        </Button>
      );
  }

  return (
    <Dialog
      isOpen={isOpen}
      isLocked={isLocked}
      title={titleOf(t, state)}
      closeLabel={t("action-close")}
      onClose={() => dismiss.mutate()}
      footer={footer}
    >
      <div ref={content} tabIndex={-1} className="flex flex-col gap-3 outline-none">
        <Body state={state} areNotesOpen={areNotesOpen} />
        {error && !isLocked && (
          <p role="alert" className="flex items-center gap-2 text-danger">
            <CircleAlert aria-hidden size={16} />
            {describeError(t, error)}
          </p>
        )}
      </div>
    </Dialog>
  );
}
