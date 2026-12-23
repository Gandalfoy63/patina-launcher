import { cx } from "@patina/ui";
import { Circle, Copy, type LucideIcon, Menu, Square, Triangle, X } from "lucide-react";
import { useT } from "../i18n/I18nProvider";
import { type ControllerFamily, useControllerFamily } from "../lib/gamepad";

export type GlyphButton = "a" | "b" | "x" | "y" | "lb" | "rb" | "lt" | "rt" | "start" | "select";

/** `text` is printed on the button itself; `name` is a Fluent id. */
type Glyph = { text: string } | { icon: LucideIcon; name: string };

// By position: "a" is the bottom face button, "b" the right one, "x" the
// left one, "y" the top one, as in the standard gamepad mapping.
const GLYPHS: Record<ControllerFamily, Record<GlyphButton, Glyph>> = {
  xbox: {
    a: { text: "A" },
    b: { text: "B" },
    x: { text: "X" },
    y: { text: "Y" },
    lb: { text: "LB" },
    rb: { text: "RB" },
    lt: { text: "LT" },
    rt: { text: "RT" },
    start: { icon: Menu, name: "glyph-menu" },
    select: { icon: Copy, name: "glyph-view" },
  },
  playstation: {
    a: { icon: X, name: "glyph-cross" },
    b: { icon: Circle, name: "glyph-circle" },
    x: { icon: Square, name: "glyph-square" },
    y: { icon: Triangle, name: "glyph-triangle" },
    lb: { text: "L1" },
    rb: { text: "R1" },
    lt: { text: "L2" },
    rt: { text: "R2" },
    start: { text: "Options" },
    select: { text: "Create" },
  },
  nintendo: {
    a: { text: "B" },
    b: { text: "A" },
    x: { text: "Y" },
    y: { text: "X" },
    lb: { text: "L" },
    rb: { text: "R" },
    lt: { text: "ZL" },
    rt: { text: "ZR" },
    start: { text: "+" },
    select: { text: "-" },
  },
};

const FACE_BUTTONS = new Set<GlyphButton>(["a", "b", "x", "y"]);

/** A controller button as printed on the controller in use. */
export function ButtonGlyph({ button }: { button: GlyphButton }) {
  const t = useT();
  const family = useControllerFamily();
  const glyph = GLYPHS[family][button];
  const isRound = FACE_BUTTONS.has(button);
  const shape = cx(
    "inline-flex h-6 min-w-6 shrink-0 items-center justify-center border border-border-strong bg-surface-raised font-semibold text-fg text-xs",
    isRound ? "rounded-full" : "rounded-sm px-1.5",
  );
  if ("icon" in glyph) {
    const Icon = glyph.icon;
    return (
      <span className={shape} role="img" aria-label={t(glyph.name)}>
        <Icon aria-hidden size="0.75rem" strokeWidth={3} />
      </span>
    );
  }
  return <kbd className={shape}>{glyph.text}</kbd>;
}
