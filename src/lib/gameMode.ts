import { listen } from "@tauri-apps/api/event";

/**
 * v0.9 Game mode: true while a fullscreen app hides the bar. Network polls (Twitch, tooltips)
 * skip their turn while it's on. One listener per window, shared by every widget.
 */
let on = false;
void listen<boolean>("game-mode", (e) => {
  on = e.payload;
}).catch(() => {});

export const gameModeOn = () => on;
