import React from "react";
import ReactDOM from "react-dom/client";

import App from "./App";
// Self-hosted variable fonts (offline-first: no runtime CDN calls).
// Matches the marketing site: Bricolage Grotesque (display), Hanken Grotesk
// (UI/body), JetBrains Mono (time/data). Weight-axis subsets keep the bundle small.
import "@fontsource-variable/bricolage-grotesque/wght.css";
import "@fontsource-variable/hanken-grotesk/index.css";
import "@fontsource-variable/jetbrains-mono/wght.css";
import "./design/tokens.css";
import { BreakOverlay } from "./routes/BreakOverlay";
import { FocusMode } from "./routes/FocusMode";

/** Hash routing selects the window content (main vs. focus vs. break window). */
function selectView() {
  const hash = window.location.hash;
  if (hash.startsWith("#/focus")) return <FocusMode />;
  if (hash.startsWith("#/break")) return <BreakOverlay />;
  return <App />;
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>{selectView()}</React.StrictMode>,
);
