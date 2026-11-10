import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./index.css";


// WebView2 ships Chromium's default right-click menu (Back / Refresh / Save as
// / Print). None of it belongs in a desktop clipboard app — Refresh reloads the
// webview and wipes the list state — so suppress it outside dev, where the
// native menu is still useful for inspecting elements.
if (!import.meta.env.DEV) {
  document.addEventListener("contextmenu", (e) => e.preventDefault());
}
ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
