import { useEffect } from "react";
import { api } from "./ipc";

/** The backend needs to hear about input at most this often to tell online from away. */
const REPORT_EVERY_MS = 60_000;
const INPUT_EVENTS = ["keydown", "pointerdown", "pointermove", "wheel", "focusin"] as const;

/** Tells the backend the person is here, for presence on the Depot. */
export function useActivityReport() {
  useEffect(() => {
    let lastReport = 0;
    const onInput = () => {
      const now = Date.now();
      if (now - lastReport < REPORT_EVERY_MS) return;
      lastReport = now;
      api.reportActivity().catch((error: unknown) => console.debug("activity not reported", error));
    };
    for (const name of INPUT_EVENTS) window.addEventListener(name, onInput, { passive: true });
    onInput();
    return () => {
      for (const name of INPUT_EVENTS) window.removeEventListener(name, onInput);
    };
  }, []);
}
