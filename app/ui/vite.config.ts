import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Tauri sirve dist/ en build y espera el servidor de desarrollo en 5173.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 5173, strictPort: true },
});
