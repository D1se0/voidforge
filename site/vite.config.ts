import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
// GitHub Pages serves project sites from /<repo>/ : the workflow passes BASE_PATH=/<repo>/
export default defineConfig({
  base: process.env.BASE_PATH ?? "/",
  plugins: [react()],
  test: { environment: "jsdom", globals: true },
});
