import type { Drive } from "@patina/bindings/Drive";
import { Badge, Button, CARTRIDGE, isMotionReduced, Logo, Skeleton } from "@patina/ui";
import { useMutation, useQuery } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { ArrowLeft, FolderOpen, HardDrive, Usb } from "lucide-react";
import {
  type CSSProperties,
  type Dispatch,
  type KeyboardEvent,
  type ReactNode,
  type SetStateAction,
  useEffect,
  useRef,
  useState,
} from "react";
import { describeError, QueryError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import { formatBytes } from "../../lib/format";
import { api } from "../../lib/ipc";
import { keys } from "../../lib/queries";
import { ArrowButton } from "./ArrowButton";
import { type StepProps, useStageLogo } from "./stage";
import "./drive.css";

/** The folder picked for the library. The orchestrator keeps it while steps come and go. */
export type FolderChoice = {
  /** Null while nobody picked one: the suggested folder stands. */
  pickedPath: string | null;
  /** Folders picked earlier, by mount point: going back to a drive needs no second dialog. */
  pathByMount: Record<string, string>;
};

export const NO_FOLDER_CHOICE: FolderChoice = { pickedPath: null, pathByMount: {} };

type DriveStepProps = StepProps & {
  folderChoice: FolderChoice;
  onFolderChoice: Dispatch<SetStateAction<FolderChoice>>;
  /** The chosen library folder, or null to continue without one. */
  onComplete: (path: string | null) => void;
  isCompleting: boolean;
  completeError: unknown;
};

/** `before` holds the starting offsets, `shown` runs the entrance, `leaving` the exit. */
type RevealState = "before" | "shown" | "leaving";

/** The cartridge silhouette with room for its outline, in the logo's 256 grid. */
const SLOT_VIEWBOX = "52 20 152 216";
/** The contacts in the slot's connector, left edges in the same grid. */
const PINS = [85, 104, 123, 142, 161];
const PIN = { y: 215, width: 10, height: 11 };

const SKELETON_SLOTS = 3;
/** Past this many drives the bay wraps and scrolls instead of shrinking further. */
const MAX_SLOTS_PER_ROW = 10;

/** The first cartridge drops once the slots have mostly risen. */
const FIRST_SEAT_MS = 480;
const SLOT_STAGGER_MS = 70;
/** Matches --seat-hit in drive.css: when the falling cartridge lands. */
const SEAT_HIT_MS = 520;

/**
 * Step 4, the drive bay: every drive is a cartridge slot, its fill level is
 * the space used, and choosing where games go seats the P in that slot.
 */
export function DriveStep({
  phase,
  onBack,
  folderChoice: { pickedPath, pathByMount },
  onFolderChoice,
  onComplete,
  isCompleting,
  completeError,
}: DriveStepProps) {
  const { t } = useI18n();
  const { setLogo } = useStageLogo();
  const scan = useQuery({ queryKey: keys.system, queryFn: api.scanSystem });
  const isEntered = useEntered();
  const [isSkipping, setIsSkipping] = useState(false);
  const continueRef = useRef<HTMLButtonElement>(null);
  const chooseRef = useRef<HTMLButtonElement>(null);

  const drives = scan.data?.drives ?? [];
  const suggestedPath = scan.data?.suggested_library_path ?? null;
  const suggestedMount = findDrive(drives, suggestedPath)?.mount_point ?? null;
  const chosenPath = pickedPath ?? suggestedPath;
  const selectedMount = findDrive(drives, chosenPath)?.mount_point ?? null;

  const picker = useMutation({
    mutationFn: (startIn: string | undefined) =>
      open({
        directory: true,
        multiple: false,
        defaultPath: startIn,
        title: t("onboarding-folder-title"),
      }),
    onSuccess: (picked) => {
      if (typeof picked !== "string") return;
      // The dialog can wander to another drive: the folder decides, not the slot clicked.
      const drive = findDrive(drives, picked);
      onFolderChoice((choice) => ({
        pickedPath: picked,
        pathByMount: drive
          ? { ...choice.pathByMount, [drive.mount_point]: picked }
          : choice.pathByMount,
      }));
    },
  });

  const knownPath = (drive: Drive) =>
    pathByMount[drive.mount_point] ?? (drive.mount_point === suggestedMount ? suggestedPath : null);

  const isLocked = isCompleting || picker.isPending || phase === "exit";

  const pickFolder = (startIn?: string) => {
    if (!isLocked) picker.mutate(startIn);
  };
  const selectKnown = (drive: Drive) => {
    const path = knownPath(drive);
    if (isLocked || !path) return false;
    picker.reset();
    onFolderChoice((choice) => ({ ...choice, pickedPath: path }));
    return true;
  };
  const activate = (drive: Drive) => {
    // The seated drive opens the picker again, to change the folder on it.
    if (drive.mount_point !== selectedMount && selectKnown(drive)) return;
    pickFolder(drive.mount_point);
  };
  const complete = (path: string | null) => {
    if (isLocked) return;
    setIsSkipping(path === null);
    onComplete(path);
  };

  useEffect(() => {
    setLogo({ placement: "top", form: "patina", motion: "still" });
  }, [setLogo]);

  // `autoFocus` only works on mount, when Continue may still wait for the scan.
  const isScanning = scan.isPending;
  useEffect(() => {
    if (isScanning) return;
    const active = document.activeElement;
    if (active && active !== document.body) return;
    const primary = continueRef.current;
    (primary && !primary.disabled ? primary : chooseRef.current)?.focus();
  }, [isScanning]);

  const reveal: RevealState = phase === "exit" ? "leaving" : isEntered ? "shown" : "before";
  const error = completeError ?? picker.error;

  let bay: ReactNode;
  if (scan.isPending) {
    bay = <BaySkeleton />;
  } else if (scan.isLoadingError) {
    bay = <QueryError error={scan.error} onRetry={() => void scan.refetch()} />;
  } else if (drives.length === 0) {
    bay = (
      <div className="flex flex-col items-center gap-3 text-center text-fg-muted">
        <HardDrive aria-hidden size={32} className="text-fg-subtle" />
        <p>{t("onboarding-drive-none")}</p>
      </div>
    );
  } else {
    bay = (
      <DriveBay
        drives={drives}
        selectedMount={selectedMount}
        suggestedMount={suggestedMount}
        isLeaving={phase === "exit"}
        isBusy={isCompleting && !isSkipping}
        isLocked={isLocked}
        onActivate={activate}
        onArrowTo={selectKnown}
      />
    );
  }

  return (
    <div className="drive-step absolute inset-0 flex flex-col items-center" data-state={reveal}>
      {/* Room for the stage logo, which sits at 10% of the height. */}
      <div aria-hidden className="drive-logo-room shrink-0" />

      <header className="flex max-w-3xl shrink-0 flex-col items-center px-8 text-center">
        <h1 className="drive-reveal font-semibold text-3xl text-fg" style={enterDelay(60)}>
          {t("onboarding-folder-title")}
        </h1>
        <p className="drive-reveal mt-2 text-fg-muted" style={enterDelay(130)}>
          {t("onboarding-folder-body")}
        </p>
      </header>

      <div className="flex min-h-0 w-full flex-1 flex-col items-center justify-center gap-4 px-8 pt-4">
        {bay}
        <div
          className="drive-reveal flex min-h-10 max-w-3xl shrink-0 items-center justify-center gap-4"
          style={enterDelay(420)}
        >
          <div aria-live="polite" className="min-w-0">
            {error ? (
              <p role="alert" className="text-danger">
                {describeError(t, error)}
              </p>
            ) : null}
            {!scan.isPending && (
              // Keyed so a new folder fades in where the old one was.
              <p
                key={chosenPath}
                className={
                  chosenPath
                    ? "drive-path line-clamp-2 break-all font-mono text-fg text-sm"
                    : "text-fg-muted"
                }
                title={chosenPath ?? undefined}
              >
                {chosenPath
                  ? t("onboarding-drive-chosen", { path: chosenPath })
                  : t("onboarding-folder-none")}
              </p>
            )}
          </div>
          <Button
            ref={chooseRef}
            variant="secondary"
            icon={FolderOpen}
            className="shrink-0"
            isLoading={picker.isPending}
            disabled={isCompleting}
            onClick={() => pickFolder()}
          >
            {t("action-choose-folder")}
          </Button>
        </div>
      </div>

      <footer
        className="drive-reveal flex shrink-0 items-center justify-center gap-3 pt-6 pb-16"
        style={enterDelay(500)}
      >
        {onBack && (
          <Button
            variant="ghost"
            size="lg"
            icon={ArrowLeft}
            disabled={isCompleting}
            onClick={onBack}
          >
            {t("action-back")}
          </Button>
        )}
        <Button
          variant="ghost"
          size="lg"
          isLoading={isCompleting && isSkipping}
          disabled={isCompleting && !isSkipping}
          onClick={() => complete(null)}
        >
          {t("action-skip-folder")}
        </Button>
        <ArrowButton
          ref={continueRef}
          isLoading={isCompleting && !isSkipping}
          disabled={!chosenPath || (isCompleting && isSkipping)}
          onClick={() => complete(chosenPath)}
        >
          {isCompleting && !isSkipping ? t("onboarding-importing") : t("action-continue")}
        </ArrowButton>
      </footer>
    </div>
  );
}

type DriveBayProps = {
  drives: Drive[];
  selectedMount: string | null;
  suggestedMount: string | null;
  isLeaving: boolean;
  /** Setup is running: the seated slot's contacts chase, like a console reading. */
  isBusy: boolean;
  isLocked: boolean;
  onActivate: (drive: Drive) => void;
  /** Arrow keys reached this drive. Selects it when its folder is known. */
  onArrowTo: (drive: Drive) => void;
};

function DriveBay({
  drives,
  selectedMount,
  suggestedMount,
  isLeaving,
  isBusy,
  isLocked,
  onActivate,
  onArrowTo,
}: DriveBayProps) {
  const { t } = useI18n();
  const isEntered = useEntered();
  const [isReady, setIsReady] = useState(false);
  const panelRef = useRef<HTMLDivElement>(null);
  const slotRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const seatedMount = isReady && !isLeaving ? selectedMount : null;
  const slotCount = drives.length;

  // The cartridge waits for its slot to be there.
  useEffect(() => {
    const riseMs = FIRST_SEAT_MS + Math.min(slotCount, MAX_SLOTS_PER_ROW) * SLOT_STAGGER_MS;
    const timer = window.setTimeout(() => setIsReady(true), isMotionReduced() ? 0 : riseMs);
    return () => window.clearTimeout(timer);
  }, [slotCount]);

  // The whole console takes the hit. Scripted so it plays again on every seat.
  useEffect(() => {
    if (!seatedMount || isMotionReduced()) return;
    const jolt = panelRef.current?.animate(
      [
        { transform: "translateY(0)" },
        { transform: "translateY(5px)", offset: 0.18 },
        { transform: "translateY(-2px)", offset: 0.5 },
        { transform: "translateY(0)" },
      ],
      { duration: 420, delay: SEAT_HIT_MS, easing: "ease-out" },
    );
    return () => jolt?.cancel();
  }, [seatedMount]);

  const moveTo = (event: KeyboardEvent, index: number) => {
    const target = arrowTarget(event.key, index, drives.length);
    if (target === null) return;
    event.preventDefault();
    slotRefs.current[target]?.focus();
    const drive = drives[target];
    if (drive) onArrowTo(drive);
  };

  const hasSelection = drives.some((drive) => drive.mount_point === selectedMount);
  return (
    <div
      className="drive-bay max-w-full"
      data-state={isLeaving ? "leaving" : isEntered ? "shown" : "before"}
      data-busy={isBusy || undefined}
      data-many={drives.length > MAX_SLOTS_PER_ROW || undefined}
      style={bayStyle(drives.length)}
    >
      <div
        ref={panelRef}
        role="radiogroup"
        aria-label={t("onboarding-drive-label")}
        className="relative flex flex-wrap justify-center rounded-lg p-3"
      >
        <div
          aria-hidden
          className="drive-panel-back absolute inset-0 rounded-lg border border-border bg-surface"
        />
        {drives.map((drive, index) => {
          const isSelected = drive.mount_point === selectedMount;
          return (
            <DriveSlot
              key={drive.mount_point}
              ref={(element) => {
                slotRefs.current[index] = element;
              }}
              drive={drive}
              index={index}
              isSelected={isSelected}
              isSeated={drive.mount_point === seatedMount}
              isSuggested={drive.mount_point === suggestedMount}
              isTabStop={hasSelection ? isSelected : index === 0}
              isLocked={isLocked}
              onClick={() => onActivate(drive)}
              onKeyDown={(event) => moveTo(event, index)}
            />
          );
        })}
      </div>
    </div>
  );
}

type DriveSlotProps = {
  ref: (element: HTMLButtonElement | null) => void;
  drive: Drive;
  index: number;
  isSelected: boolean;
  /** The cartridge is in, or on its way in. Lags `isSelected` during the entrance. */
  isSeated: boolean;
  isSuggested: boolean;
  isTabStop: boolean;
  isLocked: boolean;
  onClick: () => void;
  onKeyDown: (event: KeyboardEvent) => void;
};

function DriveSlot({
  ref,
  drive,
  index,
  isSelected,
  isSeated,
  isSuggested,
  isTabStop,
  isLocked,
  onClick,
  onKeyDown,
}: DriveSlotProps) {
  const { t, locale } = useI18n();
  const name = driveName(drive);
  return (
    // biome-ignore lint/a11y/useSemanticElements: choosing a drive can open a folder dialog, which a native radio would do on every arrow key
    <button
      ref={ref}
      type="button"
      role="radio"
      aria-checked={isSelected}
      aria-disabled={isLocked || undefined}
      tabIndex={isTabStop ? 0 : -1}
      data-seated={isSeated || undefined}
      className="drive-slot group relative flex flex-col items-center rounded-md p-2 text-center focus-visible:ring-2 focus-visible:ring-focus"
      style={
        {
          "--slot-index": Math.min(index, MAX_SLOTS_PER_ROW),
          "--used": usedFraction(drive),
        } as CSSProperties
      }
      onClick={onClick}
      onKeyDown={onKeyDown}
    >
      <span aria-hidden className="drive-slot-shape relative block">
        <span className="drive-slot-well absolute inset-0 bg-canvas">
          <span className="drive-gauge absolute inset-0">
            <span className="absolute inset-0 border-fg-subtle border-t-2 bg-fg-subtle/20" />
            <span className="drive-lit absolute inset-0 border-brand border-t-2 bg-brand/25" />
          </span>
        </span>
        <svg
          viewBox={SLOT_VIEWBOX}
          className="absolute inset-0 size-full"
          fill="none"
          strokeWidth={3}
          strokeLinejoin="round"
          aria-hidden
        >
          <path d={CARTRIDGE} className="stroke-border-strong" />
          <path d={CARTRIDGE} className="drive-outline-hover stroke-fg-subtle" />
          <path d={CARTRIDGE} className="drive-lit stroke-brand" />
          {PINS.map((x) => (
            <rect key={x} x={x} {...PIN} rx={2} className="fill-border-strong" />
          ))}
          {PINS.map((x, pin) => (
            <rect
              key={x}
              x={x}
              {...PIN}
              rx={2}
              className="drive-pin fill-brand"
              style={{ "--pin": pin } as CSSProperties}
            />
          ))}
        </svg>
        <span className="drive-cartridge absolute block">
          <span className="drive-streaks absolute">
            <span className="absolute rounded-sm bg-brand" />
            <span className="absolute rounded-sm bg-brand" />
            <span className="absolute rounded-sm bg-brand" />
          </span>
          <span className="drive-cartridge-bounce block size-full">
            <Logo variant="mark" isAnimated={false} className="size-full" />
          </span>
        </span>
      </span>

      <span className="mt-2 block w-full truncate font-semibold text-fg text-sm" title={name}>
        {name}
      </span>
      {name !== drive.mount_point && (
        <span
          className="block w-full truncate font-mono text-fg-subtle text-xs"
          title={drive.mount_point}
        >
          {drive.mount_point}
        </span>
      )}
      <span className="block w-full text-fg-muted text-xs tabular-nums">
        {t("onboarding-drive-free", { free: formatBytes(locale, drive.free_bytes) })}
      </span>
      {(isSuggested || drive.is_removable) && (
        <span className="mt-1 flex flex-wrap justify-center gap-1">
          {isSuggested && <Badge tone="accent">{t("onboarding-drive-suggested")}</Badge>}
          {drive.is_removable && <Badge icon={Usb}>{t("onboarding-drive-removable")}</Badge>}
        </span>
      )}
    </button>
  );
}

function BaySkeleton() {
  return (
    <div className="drive-bay" data-state="shown" aria-busy="true" style={bayStyle(SKELETON_SLOTS)}>
      <div className="flex justify-center rounded-lg border border-border bg-surface p-3">
        {Array.from({ length: SKELETON_SLOTS }, (_, index) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: fixed placeholders
          <div key={index} className="drive-slot-width flex flex-col items-center p-2">
            <Skeleton className="drive-slot-shape drive-slot-well" />
            <Skeleton className="mt-3 h-4 w-20" />
            <Skeleton className="mt-2 h-3 w-16" />
          </div>
        ))}
      </div>
    </div>
  );
}

/** False for the first two frames, so transitions have a state to start from. */
function useEntered(): boolean {
  const [isEntered, setIsEntered] = useState(false);
  useEffect(() => {
    let second = 0;
    const first = window.requestAnimationFrame(() => {
      second = window.requestAnimationFrame(() => setIsEntered(true));
    });
    return () => {
      window.cancelAnimationFrame(first);
      window.cancelAnimationFrame(second);
    };
  }, []);
  return isEntered;
}

/** The drive a folder is on: the longest mount point that contains it. */
function findDrive(drives: Drive[], path: string | null): Drive | null {
  if (!path) return null;
  let best: Drive | null = null;
  for (const drive of drives) {
    if (!isInside(path, drive.mount_point)) continue;
    if (!best || drive.mount_point.length > best.mount_point.length) best = drive;
  }
  return best;
}

/** Whole folder names only: /mnt/games2 is not inside /mnt/games. */
function isInside(path: string, mount: string): boolean {
  // Windows mount points look like D:\ and ignore case.
  const isWindows = mount.includes("\\");
  const inner = isWindows ? path.toLowerCase() : path;
  const outer = isWindows ? mount.toLowerCase() : mount;
  if (inner === outer) return true;
  const separator = isWindows ? "\\" : "/";
  return inner.startsWith(outer.endsWith(separator) ? outer : outer + separator);
}

/** The volume's name; Linux reports a device path, and Windows volumes can be unnamed. */
function driveName(drive: Drive): string {
  return drive.name.replace(/^\/dev\/(mapper\/)?/, "") || drive.mount_point;
}

function usedFraction(drive: Drive): number {
  if (drive.total_bytes <= 0) return 0;
  return Math.min(1, Math.max(0, 1 - drive.free_bytes / drive.total_bytes));
}

function arrowTarget(key: string, index: number, count: number): number | null {
  if (key === "ArrowRight" || key === "ArrowDown") return (index + 1) % count;
  if (key === "ArrowLeft" || key === "ArrowUp") return (index - 1 + count) % count;
  if (key === "Home") return 0;
  if (key === "End") return count - 1;
  return null;
}

function bayStyle(slotCount: number): CSSProperties {
  return { "--slots": Math.min(slotCount, MAX_SLOTS_PER_ROW) } as CSSProperties;
}

function enterDelay(ms: number): CSSProperties {
  return { "--enter-delay": `${ms}ms` } as CSSProperties;
}
