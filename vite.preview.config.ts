// Design preview: renders the real Hub in a normal browser with demo data, so themes and page
// layouts can be checked without launching the desktop app.
//   npm run preview:design  ->  http://localhost:1430/preview.html?theme=windows
// URL options: theme=<system|dark|light|windows|windows-dark|windows-light|background>,
//              light=1, accent=%23e81123, mica=1, bg=1
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { fileURLToPath } from "node:url";

const mock = fileURLToPath(new URL("./src/preview/tauri-mock.ts", import.meta.url));

export default defineConfig({
  plugins: [react(), tailwindcss()],
  publicDir: "preview-assets",
  resolve: {
    alias: {
      "@tauri-apps/api/core": mock,
      "@tauri-apps/api/event": mock,
      "@tauri-apps/api/window": mock,
      "@tauri-apps/api/webview": mock,
      "@tauri-apps/plugin-dialog": mock,
    },
  },
  server: { port: 1430, strictPort: true },
});
