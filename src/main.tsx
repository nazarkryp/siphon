import { getCurrentWindow } from "@tauri-apps/api/window";
import React from "react";
import ReactDOM from "react-dom/client";
import "@fontsource-variable/inter";
import "./styles/tokens.css";
import "./styles/base.css";
import "./components/controls.css";
import "./components/overlays.css";
import "./components/window-bar.css";
import App from "./App";
import { ClipboardPromptWindow } from "./features/clipboard/ClipboardPrompt";
import { applyTheme } from "./lib/theme";

// The saved theme loads with the app state. Until then, follow the operating system.
applyTheme("system");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {/* Siphon opens the clipboard prompt in its own window in the corner of the screen. */}
    {getCurrentWindow().label === "clipboard-prompt" ? <ClipboardPromptWindow /> : <App />}
  </React.StrictMode>,
);
