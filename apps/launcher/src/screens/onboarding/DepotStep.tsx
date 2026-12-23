import type { DepotStatus } from "@patina/bindings/DepotStatus";
import { Badge, Button, cx, Skeleton, waitForMotion } from "@patina/ui";
import {
  ArrowLeft,
  CalendarDays,
  CircleCheck,
  HardDriveDownload,
  type LucideIcon,
  Network,
  Save,
  Search,
  Server,
  Users,
} from "lucide-react";
import { type CSSProperties, type ReactNode, useEffect, useId, useRef, useState } from "react";
import { QueryError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import { useDepotStatus } from "../../lib/queries";
import { LinkForm } from "../settings/Depot";
import { ArrowButton } from "./ArrowButton";
import { type StepProps, useStageLogo } from "./stage";
import "./depot.css";

type Side = "left" | "right";

type Feature = {
  icon: LucideIcon;
  title: string;
  body: string;
  /** Idle drift: a full up and down cycle, its offset into the cycle, and its travel. */
  drift: { periodMs: number; offsetMs: number; distancePx: number };
};

/*
 * Periods and offsets are spread by hand so no two cards ever line up: the
 * columns read as floating, not as one block bobbing together.
 */
const FEATURES: Record<Side, Feature[]> = {
  left: [
    {
      icon: HardDriveDownload,
      title: "onboarding-depot-collection-title",
      body: "onboarding-depot-collection-body",
      drift: { periodMs: 5200, offsetMs: 1300, distancePx: 5 },
    },
    {
      icon: Search,
      title: "onboarding-depot-requests-title",
      body: "onboarding-depot-requests-body",
      drift: { periodMs: 4400, offsetMs: 3100, distancePx: 4 },
    },
    {
      icon: Save,
      title: "onboarding-depot-saves-title",
      body: "onboarding-depot-saves-body",
      drift: { periodMs: 5800, offsetMs: 400, distancePx: 6 },
    },
  ],
  right: [
    {
      icon: Users,
      title: "onboarding-depot-friends-title",
      body: "onboarding-depot-friends-body",
      drift: { periodMs: 4800, offsetMs: 2300, distancePx: 6 },
    },
    {
      icon: CalendarDays,
      title: "onboarding-depot-groups-title",
      body: "onboarding-depot-groups-body",
      drift: { periodMs: 5500, offsetMs: 4100, distancePx: 4 },
    },
    {
      icon: Network,
      title: "onboarding-depot-lan-title",
      body: "onboarding-depot-lan-body",
      drift: { periodMs: 4200, offsetMs: 1800, distancePx: 5 },
    },
  ],
};

/** How long the entrance runs, after which `will-change` is dropped. */
const ENTRANCE_MS = 1400;
/** Lets the cards start sliding out before the stage takes over the exit. */
const LEAVE_HEAD_START_MS = 150;

/**
 * `before` holds everything at its starting offset for the first frames,
 * `shown` runs the entrance, `rest` is the same picture without layer
 * hints, `leaving` sends the cards back out to their sides.
 */
type RevealState = "before" | "shown" | "rest" | "leaving";

/**
 * Step 3: link a Depot. The stage logo sits on top in its Depot form; the
 * link prompt is in the middle and what a Depot brings floats on both sides.
 */
export function DepotStep({ phase, onNext, onBack }: StepProps) {
  const { t } = useI18n();
  const { setLogo } = useStageLogo();
  const [reveal, setReveal] = useState<RevealState>("before");
  const [isLeaving, setIsLeaving] = useState(false);
  // Bumped when a link succeeds here, to replay the "the features woke up" wave.
  const [wakeCount, setWakeCount] = useState(0);
  const hasSetLogo = useRef(false);
  const isLeavingRef = useRef(false);
  const continueRef = useRef<HTMLButtonElement>(null);

  const { scrollRef, layoutRef, isScrollable } = useIsScrollable();

  // Once on entering: the logo may still be on its way from the gather step.
  useEffect(() => {
    if (hasSetLogo.current) return;
    hasSetLogo.current = true;
    setLogo({ placement: "top", form: "depot", motion: "still" });
  }, [setLogo]);

  // Two frames at the starting offsets so the transitions have a from state.
  useEffect(() => {
    let second = 0;
    const first = window.requestAnimationFrame(() => {
      second = window.requestAnimationFrame(() => setReveal("shown"));
    });
    const rest = window.setTimeout(() => setReveal("rest"), ENTRANCE_MS);
    return () => {
      window.cancelAnimationFrame(first);
      window.cancelAnimationFrame(second);
      window.clearTimeout(rest);
    };
  }, []);

  const handleLinked = () => {
    setWakeCount((count) => count + 1);
    // The form is about to go away with the focus in it: hand it to the next action.
    continueRef.current?.focus();
  };

  const leave = async (then: () => void) => {
    // The controller's B leaves without coming through here.
    if (isLeavingRef.current || phase === "exit") return;
    isLeavingRef.current = true;
    setIsLeaving(true);
    // The stack folds back into the single cartridge while the cards fly out.
    setLogo({ form: "patina" });
    await waitForMotion(LEAVE_HEAD_START_MS);
    then();
  };

  const state: RevealState = phase === "exit" || isLeaving ? "leaving" : reveal;

  return (
    <div className="depot-step absolute inset-0 flex flex-col items-center" data-state={state}>
      {/* Room for the stage logo, which sits at 10% of the height. */}
      <div aria-hidden className="depot-logo-room shrink-0" />

      <header className="flex flex-col items-center px-8 text-center">
        <h1
          className="depot-reveal depot-from-below font-semibold text-3xl text-fg"
          style={revealDelays(60, 0)}
        >
          {t("onboarding-depot-title")}
        </h1>
        <p
          className="depot-reveal depot-from-below mt-3 max-w-xl text-balance text-fg-muted"
          style={revealDelays(140, 20)}
        >
          {t("onboarding-depot-body")}
        </p>
      </header>

      <section
        ref={scrollRef}
        aria-label={t("onboarding-depot-title")}
        // Arrow keys go through what is in here before the footer, which is
        // often nearer than a card still below the fold.
        data-nav-region
        className="depot-scroll mt-8 flex min-h-0 w-full flex-1 flex-col px-8"
      >
        <div ref={layoutRef} className="depot-layout mx-auto my-auto w-full">
          <div className="depot-panel-area">
            <div className="depot-reveal depot-from-panel" style={revealDelays(220, 0)}>
              <LinkPanel onLinked={handleLinked} isScrollable={isScrollable} />
            </div>
          </div>
          <FeatureColumn side="left" wakeCount={wakeCount} isScrollable={isScrollable} />
          <FeatureColumn side="right" wakeCount={wakeCount} isScrollable={isScrollable} />
        </div>
      </section>

      <footer
        className="depot-reveal depot-from-below flex shrink-0 items-center justify-center gap-3 pt-6 pb-16"
        style={revealDelays(560, 0)}
      >
        {onBack && (
          <Button variant="ghost" size="lg" icon={ArrowLeft} onClick={() => void leave(onBack)}>
            {t("action-back")}
          </Button>
        )}
        <ArrowButton ref={continueRef} autoFocus onClick={() => void leave(onNext)}>
          {t("action-continue")}
        </ArrowButton>
      </footer>
    </div>
  );
}

/**
 * Whether the middle is taller than its room: a small window, or a long
 * translation. Its cards then take focus, which is what scrolls them into
 * view for the arrow keys and controllers.
 */
function useIsScrollable() {
  const scrollRef = useRef<HTMLElement>(null);
  const layoutRef = useRef<HTMLDivElement>(null);
  const [isScrollable, setIsScrollable] = useState(false);
  useEffect(() => {
    const scroll = scrollRef.current;
    const layout = layoutRef.current;
    if (!scroll || !layout) return;
    const observer = new ResizeObserver(() =>
      setIsScrollable(scroll.scrollHeight > scroll.clientHeight + 1),
    );
    observer.observe(scroll);
    observer.observe(layout);
    return () => observer.disconnect();
  }, []);
  return { scrollRef, layoutRef, isScrollable };
}

/** The link form, or the Depot already linked, in the centre panel. */
function LinkPanel({ onLinked, isScrollable }: { onLinked: () => void; isScrollable: boolean }) {
  const { t } = useI18n();
  const status = useDepotStatus();
  // Only a link made on this screen gets the swap-in; one linked earlier is just there.
  const [wasLinkedHere, setWasLinkedHere] = useState(false);

  let content: ReactNode;
  if (status.isPending) {
    content = (
      <div className="flex flex-col gap-3" aria-busy="true">
        <Skeleton className="h-5 w-3/4" />
        <Skeleton className="h-10" />
        <Skeleton className="h-10 w-40" />
      </div>
    );
  } else if (status.isLoadingError) {
    content = <QueryError error={status.error} onRetry={() => void status.refetch()} />;
  } else if (status.data.is_linked) {
    content = (
      <div className={cx(wasLinkedHere && "depot-swap-in")}>
        <LinkedCard status={status.data} isFresh={wasLinkedHere} isScrollable={isScrollable} />
      </div>
    );
  } else {
    content = (
      <LinkForm
        onLinked={() => {
          setWasLinkedHere(true);
          onLinked();
        }}
      />
    );
  }

  return (
    <div className="rounded-lg border border-border bg-surface p-6">
      {content}
      {/* Always mounted: a live region only announces text that arrives later. */}
      <p aria-live="polite" className="sr-only">
        {wasLinkedHere && status.data?.is_linked
          ? `${status.data.depot_name ?? ""} ${t("onboarding-depot-linked")}`
          : ""}
      </p>
    </div>
  );
}

function LinkedCard({
  status,
  isFresh,
  isScrollable,
}: {
  status: DepotStatus;
  isFresh: boolean;
  isScrollable: boolean;
}) {
  const { t } = useI18n();
  return (
    <div
      // The way from the footer up to the cards when there is no form to go through.
      tabIndex={isScrollable ? 0 : undefined}
      className="flex items-center gap-3 rounded-md border border-border bg-surface-raised p-4 outline-none focus-visible:ring-2 focus-visible:ring-focus"
    >
      <Server aria-hidden size={20} className="shrink-0 text-brand" />
      <div className="min-w-0 flex-1">
        <p className="truncate font-semibold text-fg">{status.depot_name}</p>
        <p className="truncate text-fg-muted text-sm">{status.url}</p>
      </div>
      <span className={cx("inline-flex shrink-0", isFresh && "depot-stamp")}>
        <Badge tone="success" icon={CircleCheck}>
          {t("onboarding-depot-linked")}
        </Badge>
      </span>
    </div>
  );
}

function FeatureColumn({
  side,
  wakeCount,
  isScrollable,
}: {
  side: Side;
  wakeCount: number;
  isScrollable: boolean;
}) {
  const { t } = useI18n();
  const headingId = useId();
  const from = side === "left" ? "depot-from-left" : "depot-from-right";
  return (
    <section aria-labelledby={headingId} className={`depot-column depot-column-${side}`}>
      <h2
        id={headingId}
        className={cx("depot-reveal mb-3 font-semibold text-fg-muted text-sm", from)}
        style={revealDelays(280, 0)}
      >
        {t(side === "left" ? "onboarding-depot-features-left" : "onboarding-depot-features-right")}
      </h2>
      <ul className="flex flex-col gap-3">
        {FEATURES[side].map((feature, index) => (
          <li
            key={feature.title}
            tabIndex={isScrollable ? 0 : undefined}
            className={cx(
              "depot-reveal rounded-lg outline-none focus-visible:ring-2 focus-visible:ring-focus",
              from,
            )}
            style={revealDelays(340 + index * 90, index * 35)}
          >
            <FeatureCard feature={feature} index={index} wakeCount={wakeCount} />
          </li>
        ))}
      </ul>
    </section>
  );
}

function FeatureCard({
  feature,
  index,
  wakeCount,
}: {
  feature: Feature;
  index: number;
  wakeCount: number;
}) {
  const { t } = useI18n();
  const Icon = feature.icon;
  const style = {
    "--drift-half": `${feature.drift.periodMs / 2}ms`,
    "--drift-offset": `-${feature.drift.offsetMs}ms`,
    "--drift-distance": `${feature.drift.distancePx}px`,
    "--wake-delay": `${index * 110}ms`,
  } as CSSProperties;
  return (
    <div
      className="depot-card flex gap-3 rounded-lg border border-border bg-surface p-4"
      style={style}
    >
      <span className="relative flex size-9 shrink-0 items-center justify-center rounded-md bg-brand/15 text-brand">
        {/* Keyed by link so the bump and the ping play once each time. */}
        <span key={`icon-${wakeCount}`} className={cx("flex", wakeCount > 0 && "depot-card-bump")}>
          <Icon aria-hidden size={18} />
        </span>
        {wakeCount > 0 && (
          <span
            key={`ping-${wakeCount}`}
            aria-hidden
            className="depot-card-ping absolute inset-0 rounded-md border-2 border-brand"
          />
        )}
      </span>
      <div className="min-w-0">
        <p className="font-semibold text-fg text-sm">{t(feature.title)}</p>
        <p className="mt-1 text-fg-muted text-sm">{t(feature.body)}</p>
      </div>
    </div>
  );
}

/** Per element entrance and leave delays, read by depot.css. */
function revealDelays(enterMs: number, leaveMs: number): CSSProperties {
  return { "--enter-delay": `${enterMs}ms`, "--leave-delay": `${leaveMs}ms` } as CSSProperties;
}
