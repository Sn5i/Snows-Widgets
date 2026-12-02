import React, { lazy, Suspense } from "react";
import ReactDOM from "react-dom/client";
import "./index.css";
import "./ui/ui.css";
import { api } from "./lib/api";

// Each window loads only its own part of the app (the bar doesn't carry Home, Clips or the chat).
const ChatWindow = lazy(() => import("./chat/ChatWindow"));
const Hub = lazy(() => import("./hub/Hub"));
const CompanionHost = lazy(() => import("./popup/CompanionHost"));
const PopupHost = lazy(() => import("./popup/PopupHost"));
const AppBar = lazy(() => import("./widgets/AppBar"));
const WidgetHost = lazy(() => import("./widgets/WidgetHost"));
const TaskbarZone = lazy(() => import("./taskbar/TaskbarZone"));

// One bundle, three kinds of windows:
//   ?view=hub                  the settings hub
//   ?view=widget&id=<id>       one window per widget instance (the tile itself)
//   ?view=popup                the single shared popup (hover drawer / context menu)
//   ?view=chat&channel=<login> Snow's Chat window
//   ?view=taskbar&zone=left|right  v0.9: widgets inside the Windows taskbar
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
    <Suspense fallback={null}>
      {view === "chat" ? (
        <ChatWindow />
      ) : view === "companion" ? (
        <CompanionHost slot={Number(params.get("slot"))} />
      ) : view === "taskbar" ? (
        <TaskbarZone zone={params.get("zone") === "left" ? "left" : "right"} />
      ) : view === "appbar" ? (
        <AppBar />
      ) : view === "widget" ? (
        <WidgetHost id={params.get("id") ?? ""} />
      ) : view === "popup" ? (
        <PopupHost />
      ) : (
        <Hub />
      )}
    </Suspense>
  </React.StrictMode>,
);
