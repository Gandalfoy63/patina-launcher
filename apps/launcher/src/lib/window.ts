import { getCurrentWindow } from "@tauri-apps/api/window";

/** The label the backend gives the in-game overlay window (`overlay.rs`). */
const OVERLAY_LABEL = "overlay";

/** True in the overlay window shown over a running game. */
export const isOverlayWindow = getCurrentWindow().label === OVERLAY_LABEL;
