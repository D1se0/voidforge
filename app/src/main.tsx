import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { createMock } from "./lib/mock";
import "./index.css";

// ?tab=wipe&fast=1 : used by the screenshot script against the in-browser mock
const q = new URLSearchParams(location.search);
const backend = q.get("fast")
  ? createMock({ delaySecs: 1, speedMiBs: Number(q.get("speed") ?? 1024), ...(q.get("platform") ? { platform: q.get("platform")! } : {}), ...(q.get("real") ? { real: true } : {}), ...(q.get("gate") ? { elevated: false, methods: ["polkit", "sudo"], polkit: "ok" } : {}) })
  : undefined;
// demo / screenshot hooks: ?real=1 starts the mock in real mode; ?plug=<ms> plugs a new disk in
// demo / screenshot hook: ?plug=<ms> plugs the mock "new disk" in while the app is open
if (backend && q.get("plug")) setTimeout(() => (backend as unknown as { plug(): void }).plug(), Number(q.get("plug")));
ReactDOM.createRoot(document.getElementById("root")!).render(<React.StrictMode><App backend={backend} initialTab={q.get("tab") ?? undefined} /></React.StrictMode>);
