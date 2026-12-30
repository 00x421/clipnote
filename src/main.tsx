// SPDX-License-Identifier: GPL-3.0-or-later
import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "./index.css";


// WebView2 ships Chromium's default right-click menu (Back / Refresh / Save as
// / Print). None of it belongs in a desktop clipboard app — Refresh reloads the
// webview and wipes the list state — so suppress it outside dev, where the
// native menu is still useful for inspecting elements.
if (!import.meta.env.DEV) {
  document.addEventListener("contextmenu", (e) => e.preventDefault());
}
const root = ReactDOM.createRoot(document.getElementById("root") as HTMLElement);
if ("__TAURI_INTERNALS__" in window && getCurrentWindow().label === 'image-viewer') {
  void import('./components/ImageViewer').then(({ default: Viewer }) => root.render(<Viewer />));
} else {
  void import('./App').then(({ default: App }) => root.render(<React.StrictMode><App /></React.StrictMode>));
}
