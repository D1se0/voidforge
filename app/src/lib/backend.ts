import type { Backend, Elevation, HelperEvent, Reply } from "./types";
import { createMock } from "./mock";

/** Real backend: the Tauri (unprivileged) process relays JSON lines to the helper; it never touches a disk. */
function createTauri(): Backend {
  const listeners = new Set<(e: HelperEvent) => void>();
  let started = false;
  const start = async () => {
    if (started) return;
    started = true;
    const { listen } = await import("@tauri-apps/api/event");
    await listen<HelperEvent>("helper-event", (ev) => listeners.forEach((l) => l(ev.payload)));
  };
  return {
    name: "tauri",
    async call(req) {
      await start();
      const { invoke } = await import("@tauri-apps/api/core");
      return (await invoke("helper_call", { request: req })) as Reply;
    },
    onEvent(cb) { void start(); listeners.add(cb); return () => listeners.delete(cb); },
    async setMode(real, password) {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("set_helper_mode", { real, password: password ?? null });
    },
    async elevation() {
      const { invoke } = await import("@tauri-apps/api/core");
      return (await invoke("elevation_status")) as Elevation;
    },
    async elevate(method, password) {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("elevate", { method, password: password ?? null });
    },
    async quit() {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("quit");
    },
    async info() {
      const { invoke } = await import("@tauri-apps/api/core");
      return (await invoke("app_info")) as { out_root: string; platform: string };
    },
  };
}

export function createBackend(): Backend {
  const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
  return inTauri ? createTauri() : createMock();
}
