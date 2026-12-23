import { Button, cx } from "@patina/ui";
import { Gamepad2, Square } from "lucide-react";
import { useEffect, useState } from "react";
import { useT } from "../i18n/I18nProvider";
import { bridgedPad, suspendGamepadNavigation } from "../lib/gamepad";
import { ButtonGlyph, type GlyphButton } from "./ButtonGlyph";

/** By index in the standard mapping. */
const FACE_AND_SHOULDERS: GlyphButton[] = [
  "a",
  "b",
  "x",
  "y",
  "lb",
  "rb",
  "lt",
  "rt",
  "select",
  "start",
];
/** Without a printed glyph: their names are Fluent ids. */
const NAMED_BUTTONS = [
  [10, "controller-test-left-stick"],
  [11, "controller-test-right-stick"],
  [12, "controller-test-up"],
  [13, "controller-test-down"],
  [14, "controller-test-left"],
  [15, "controller-test-right"],
  [16, "controller-test-home"],
] as const;
const BUTTON_BACK = 1;
const HOLD_TO_STOP_MS = 1000;

type Reading = { name: string; held: number[]; axes: string[] };

function read(): Reading | null {
  const pad = navigator.getGamepads().find((candidate) => candidate?.connected) ?? bridgedPad();
  if (!pad) return null;
  return {
    name: pad.id,
    held: pad.buttons.flatMap((button, index) => (button.pressed ? [index] : [])),
    axes: pad.axes.slice(0, 4).map((axis) => axis.toFixed(1)),
  };
}

/** Shows what the controller sends. Meanwhile its buttons do nothing else. */
export function ControllerTest() {
  const t = useT();
  const [isRunning, setIsRunning] = useState(false);
  return (
    <div className="flex flex-col items-start gap-4">
      <Button
        variant="secondary"
        icon={isRunning ? Square : Gamepad2}
        onClick={() => setIsRunning(!isRunning)}
      >
        {t(isRunning ? "action-stop" : "controller-test-start")}
      </Button>
      {isRunning && <Readout onStop={() => setIsRunning(false)} />}
    </div>
  );
}

function Readout({ onStop }: { onStop: () => void }) {
  const t = useT();
  const [reading, setReading] = useState(read);
  useEffect(() => suspendGamepadNavigation(), []);
  useEffect(() => {
    let last = "";
    let backSince: number | null = null;
    let frame = requestAnimationFrame(function poll(now) {
      const next = read();
      const seen = JSON.stringify(next);
      if (seen !== last) {
        last = seen;
        setReading(next);
      }
      if (!next?.held.includes(BUTTON_BACK)) backSince = null;
      else backSince ??= now;
      if (backSince !== null && now - backSince >= HOLD_TO_STOP_MS) onStop();
      else frame = requestAnimationFrame(poll);
    });
    return () => cancelAnimationFrame(frame);
  }, [onStop]);

  if (!reading) return <p className="text-fg-muted">{t("controller-test-none")}</p>;
  const chip = (index: number) =>
    cx(
      "flex h-10 min-w-12 items-center justify-center rounded-md border px-2",
      reading.held.includes(index)
        ? "border-accent bg-surface-hover text-fg"
        : "border-border text-fg-muted",
    );
  return (
    <div className="flex flex-col gap-3">
      <p className="text-fg">{reading.name}</p>
      <ul className="flex flex-wrap gap-2">
        {FACE_AND_SHOULDERS.map((button, index) => (
          <li key={button} className={chip(index)}>
            <ButtonGlyph button={button} />
          </li>
        ))}
        {NAMED_BUTTONS.map(([index, name]) => (
          <li key={index} className={chip(index)}>
            {t(name)}
          </li>
        ))}
      </ul>
      <p className="text-fg-muted tabular-nums">
        {t("controller-test-sticks", { values: reading.axes.join("  ") })}
      </p>
      <p className="text-fg-subtle text-sm">{t("controller-test-stop-help")}</p>
    </div>
  );
}
