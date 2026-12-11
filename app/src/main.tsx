import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { createMock } from "./lib/mock";
import "./index.css";

// ?tab=wipe&fast=1 : used by the screenshot script against the in-browser mock
const q = new URLSearchParams(location.search);
const backend = q.get("fast") ? createMock({ delaySecs: 1, speedMiBs: Number(q.get("speed") ?? 1024) }) : undefined;
ReactDOM.createRoot(document.getElementById("root")!).render(<React.StrictMode><App backend={backend} initialTab={q.get("tab") ?? undefined} /></React.StrictMode>);
