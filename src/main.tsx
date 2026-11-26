import React from "react";
import ReactDOM from "react-dom/client";
import "@fontsource/pixelify-sans/400.css";
import "@fontsource/pixelify-sans/700.css";
import "./index.css";
import Hub from "./hub/Hub";
import CompanionHost from "./popup/CompanionHost";
import PopupHost from "./popup/PopupHost";
import { api } from "./lib/api";
import AppBar from "./widgets/AppBar";
import WidgetHost from "./widgets/WidgetHost";

// One bundle, three kinds of windows:
//   ?view=hub                  the settings hub
//   ?view=widget&id=<id>       one window per widget instance (the tile itself)
//   ?view=popup                the single shared popup (hover drawer / context menu)
const params = new URLSearchParams(window.location.search);
const view = params.get("view");
document.addEventListener("click", (e) => {
  if (
    document.documentElement.dataset.buttonSound === "on" &&
    e.isTrusted &&
    e.target instanceof Element &&
    e.target.closest("button:not(:disabled)")
  )
    void api.playUiSound("button").catch(() => {});
});

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {view === "companion" ? (
      <CompanionHost slot={Number(params.get("slot"))} />
    ) : view === "appbar" ? (
      <AppBar />
    ) : view === "widget" ? (
      <WidgetHost id={params.get("id") ?? ""} />
    ) : view === "popup" ? (
      <PopupHost />
    ) : (
      <Hub />
    )}
  </React.StrictMode>,
);
