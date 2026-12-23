import { installImageFade } from "@patina/ui";
import { LucideProvider } from "lucide-react";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { isOverlayWindow } from "./lib/window";
import "./styles.css";

// The overlay window is transparent: only its panel covers the game.
if (isOverlayWindow) document.documentElement.dataset.window = "overlay";

const rootElement = document.getElementById("root");
if (!rootElement) {
  throw new Error("The #root element is missing from index.html.");
}

installImageFade();

/** Lucide's 2 falls between pixels at 16 px and looks grey; this comes close to one and a half. */
const ICON_STROKE = 2.25;

createRoot(rootElement).render(
  <StrictMode>
    <LucideProvider strokeWidth={ICON_STROKE}>
      <App />
    </LucideProvider>
  </StrictMode>,
);
