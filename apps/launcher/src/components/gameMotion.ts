import { useState } from "react";
import "./game-motion.css";

/**
 * True once `value` turned true while on screen, not when it already was on
 * mount: an unlock is news, an old one is not. `subject` is what the value is
 * about; a new subject starts over.
 */
export function useBecameTrue(value: boolean, subject = ""): boolean {
  const [seen, setSeen] = useState({ value, subject, hasTurned: false });
  if (seen.subject !== subject) {
    setSeen({ value, subject, hasTurned: false });
    return false;
  }
  if (seen.value !== value) {
    setSeen({ value, subject, hasTurned: value });
    return value;
  }
  return seen.hasTurned;
}
