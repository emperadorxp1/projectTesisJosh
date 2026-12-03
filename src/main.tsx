import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";

import { ErrorBoundary } from "./components/ErrorBoundary";
import { TeleprompterWindow } from "./features/teleprompter/TeleprompterWindow";
import "./index.css";

// La misma interfaz sirve a las dos ventanas; la del teleprompter solo pinta el teleprompter.
function isTeleprompterWindow(): boolean {
  try {
    return getCurrentWebviewWindow().label === "teleprompter";
  } catch {
    return false;
  }
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary>
      {isTeleprompterWindow() ? <TeleprompterWindow /> : <App />}
    </ErrorBoundary>
  </React.StrictMode>,
);
