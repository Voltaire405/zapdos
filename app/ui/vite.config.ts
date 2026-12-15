import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Tauri sirve dist/ en build y espera el servidor de desarrollo en 5180 (no 5173, que usan otros proyectos Vite).
export default defineConfig({
  // `TAURI_ENV_DEBUG` (`tauri build --debug`, los e2e) deja los ganchos `debug://`, que la
  // build de release quita.
  envPrefix: ["VITE_", "TAURI_ENV_"],
  plugins: [react()],
  clearScreen: false,
  server: { port: 5180, strictPort: true },
});
