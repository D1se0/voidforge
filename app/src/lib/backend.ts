import type { Backend, HelperEvent, Reply } from "./types";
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
  };
}

export function createBackend(): Backend {
  const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
  return inTauri ? createTauri() : createMock();
}
