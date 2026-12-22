import { installImageFade } from "@patina/ui";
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

createRoot(rootElement).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
