import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";

import { ErrorBoundary } from "./components/ErrorBoundary";
import { AssistantWindow } from "./features/assistant/AssistantWindow";
import { TeleprompterWindow } from "./features/teleprompter/TeleprompterWindow";
import "./index.css";

// La misma interfaz sirve a las tres ventanas; cada ventana secundaria pinta solo lo suyo.
function windowLabel(): string {
  try {
    return getCurrentWebviewWindow().label;
  } catch {
    return "main";
  }
}

function Root() {
  switch (windowLabel()) {
    case "teleprompter":
      return <TeleprompterWindow />;
    case "assistant":
      return <AssistantWindow />;
    default:
      return <App />;
  }
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary>
      <Root />
    </ErrorBoundary>
  </React.StrictMode>,
);
