import { useEffect, useRef } from "react";
import { runCursor } from "./cursorMotion";
import "./focus-cursor.css";

/** The frame, and the soft band around it. */
const RINGS = ["frame", "glow"] as const;
/** In the order cursorMotion.ts places them. */
const PIECES = [
  "top-left",
  "top-right",
  "bottom-right",
  "bottom-left",
  "top",
  "right",
  "bottom",
  "left",
] as const;

/**
 * Big Picture's cursor: one ring that glides between covers and buttons and
 * breathes at rest. In the top layer, above dialogs and past the edges of the
 * rows. Mouse users never see it.
 */
export function FocusCursor() {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => (ref.current ? runCursor(ref.current) : undefined), []);
  return (
    <div ref={ref} popover="manual" aria-hidden className="focus-cursor">
      <div data-body className="focus-cursor-body">
        {RINGS.map((ring) => (
          <div key={ring} data-ring={ring} className="focus-cursor-ring">
            {PIECES.map((piece) => (
              <i key={piece} data-piece={piece} />
            ))}
          </div>
        ))}
        <div data-breath className="focus-cursor-breath" />
      </div>
    </div>
  );
}
