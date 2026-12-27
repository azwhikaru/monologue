import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import "./index.css";
import App from "./App";
import ScreenGlowOverlay from "./components/ScreenGlowOverlay";

let isGlowView = false;
try {
  isGlowView = getCurrentWebviewWindow().label === "glow";
} catch {
  isGlowView = new URLSearchParams(window.location.search).get("view") === "glow";
}

if (isGlowView) {
  document.documentElement.classList.add("glow-mode");
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>{isGlowView ? <ScreenGlowOverlay /> : <App />}</StrictMode>
);
