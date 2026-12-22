import { cx, EASE_OUT_SOFT, GLIDE_MS, glideList, isMotionReduced } from "@patina/ui";
import { CircleCheck } from "lucide-react";
import { type ReactNode, useLayoutEffect, useRef, useState } from "react";
import { describeError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import "./settings.css";

/** How long a cross-fade may hold the old picture while the new theme is saved. */
const THEME_WAIT_MS = 300;

/**
 * Starts an element where it was, `from` pixels away, and lets it settle where
 * the layout already put it. Added to any move still running, so quick
 * toggles never make it jump.
 */
function glide(element: Element, from: number) {
  element.animate([{ transform: `translateY(${from}px)` }, { transform: "translateY(0)" }], {
    duration: GLIDE_MS,
    easing: EASE_OUT_SOFT,
    composite: "add",
  });
}

/** Everything under `start`, up to the page's own sections, glides from where it was. */
function glideFollowers(start: Element, from: number) {
  // A dialog is centred: its height changes on both sides, so gliding would look wrong.
  if (from === 0 || isMotionReduced() || start.closest("dialog") || !start.closest("[data-page]")) {
    return;
  }
  for (
    let level: Element | null = start;
    level && !level.matches("[data-page]");
    level = level.parentElement
  ) {
    for (let next = level.nextElementSibling; next; next = next.nextElementSibling) {
      if (!(next instanceof HTMLDialogElement)) glide(next, from);
    }
  }
}

/** Whether `value` is no longer the one from the first render: then its arrival is worth showing. */
export function useChanged(value: unknown): boolean {
  const [first] = useState(value);
  const [hasChanged, setHasChanged] = useState(false);
  if (!hasChanged && value !== first) setHasChanged(true);
  return hasChanged;
}

/**
 * Content that a choice shows or hides, in a column. Shown from the start, it
 * arrives with its page. Shown later, it comes out while the rows below glide
 * down to make room; hidden again, they glide back.
 */
export function Reveal({
  when,
  className,
  children,
}: {
  when: boolean;
  className?: string;
  children: ReactNode;
}) {
  const box = useRef<HTMLDivElement>(null);
  const wasShown = useRef(when);
  const room = useRef(0);
  const hasChanged = useChanged(when);

  useLayoutEffect(() => {
    const element = box.current;
    if (!element) return;
    if (when) {
      const parent = element.parentElement;
      const gap = parent ? Number.parseFloat(getComputedStyle(parent).rowGap) || 0 : 0;
      room.current = element.offsetHeight + gap;
    }
    if (wasShown.current === when) return;
    wasShown.current = when;
    glideFollowers(element, when ? -room.current : room.current);
  });

  // Hidden, not absent: it takes no room, and marks the place the rows below start from.
  return (
    <div ref={box} hidden={!when} className={cx(hasChanged && "reveal-in", className)}>
      {when && children}
    </div>
  );
}

/** What went wrong, under the control that caused it. Nothing while `error` is null. */
export function ErrorLine({ error }: { error: unknown }) {
  const { t } = useI18n();
  const hasError = error !== null && error !== undefined;
  return (
    <Reveal when={hasError}>
      <p role="alert" className="text-danger">
        {describeError(t, error)}
      </p>
    </Reveal>
  );
}

/** One state that replaces another in the same place. The first one is still; the next ones land. */
export function Swap({
  id,
  as: Tag = "span",
  arrival = "land-in",
  className = "inline-flex",
  children,
}: {
  /** Names the state: a new one brings new content in. */
  id: string;
  as?: "span" | "div";
  arrival?: "land-in" | "fade-in";
  className?: string;
  children: ReactNode;
}) {
  const hasChanged = useChanged(id);
  return (
    <Tag key={id} className={cx(hasChanged && arrival, className)}>
      {children}
    </Tag>
  );
}

/** Beside a Save button, until the field is edited again. */
export function SavedMark({ isSaved }: { isSaved: boolean }) {
  const { t } = useI18n();
  return (
    <span role="status" className="inline-flex">
      {isSaved && (
        <span className="reveal-in flex items-center gap-2 text-fg-muted">
          <CircleCheck aria-hidden size={16} className="land-in text-success" />
          {t("saved")}
        </span>
      )}
    </span>
  );
}

/**
 * A short list whose rows can be added and removed: its rows slide as in
 * every other list (`glideList`), and everything below glides with them.
 */
export function MotionList({ className, children }: { className?: string; children: ReactNode }) {
  const list = useRef<HTMLUListElement>(null);
  const before = useRef<{ height: number; rows: number } | null>(null);
  useLayoutEffect(() => glideList(list.current), []);
  useLayoutEffect(() => {
    const element = list.current;
    if (!element) return;
    const last = before.current;
    const now = { height: element.offsetHeight, rows: element.children.length };
    before.current = now;
    // Only a row that came or went: a row that grows brings its own reveal.
    if (last && last.rows !== now.rows) glideFollowers(element, last.height - now.height);
  });

  return (
    <ul ref={list} className={className}>
      {children}
    </ul>
  );
}

/**
 * Cross-fades the whole app to the theme about to be applied. Call it with the
 * change: the old picture stays until the colours on <html> change, for at most
 * THEME_WAIT_MS. Without view transitions the theme simply switches.
 */
export function crossFadeTheme(): void {
  if (!("startViewTransition" in document) || isMotionReduced()) return;
  const root = document.documentElement;
  const look = () => [root.dataset.theme, root.dataset.accent, root.style.cssText].join("|");
  const before = look();
  const transition = document.startViewTransition(
    () =>
      new Promise<void>((resolve) => {
        if (look() !== before) {
          resolve();
          return;
        }
        const finish = () => {
          observer.disconnect();
          window.clearTimeout(timer);
          resolve();
        };
        const observer = new MutationObserver(() => {
          if (look() !== before) finish();
        });
        observer.observe(root, { attributeFilter: ["data-theme", "data-accent", "style"] });
        const timer = window.setTimeout(finish, THEME_WAIT_MS);
      }),
  );
  // The browser may skip the fade, in a hidden window for one. The theme changes all the same.
  transition.ready.catch(() => undefined);
}
