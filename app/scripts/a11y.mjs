// Runs axe-core (WCAG 2 A/AA rules) on the main screens of the built UI.
import { chromium } from "playwright";
import { spawn } from "node:child_process";
import { readFileSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";
const axe = readFileSync(new URL("../node_modules/axe-core/axe.min.js", import.meta.url), "utf8");
const srv = spawn("npx", ["vite", "preview", "--port", "4174", "--strictPort"], { stdio: "ignore" });
let bad = 0;
try {
  await sleep(2500);
  const b = await chromium.launch(); const p = await b.newPage();
  for (const tab of ["devices", "wipe", "format", "prepare", "verify", "recover", "activity"]) {
    await p.goto(`http://localhost:4174/?fast=1&tab=${tab}`); await p.waitForSelector("main"); await sleep(500);
    await p.evaluate(axe);
    const r = await p.evaluate(() => axe.run(document, { runOnly: ["wcag2a", "wcag2aa"] }));
    for (const v of r.violations) { bad++; console.log(`[${tab}] ${v.id} (${v.impact}): ${v.help} — ${v.nodes.length} node(s)\n   ${v.nodes[0].html.slice(0, 140)}`); }
    console.log(`${tab}: ${r.violations.length} violations, ${r.passes.length} rules passed`);
  }
  // elevation gate (start-up dialog) and the disk-health panel
  await p.goto("http://localhost:4174/?fast=1&gate=1&tab=devices"); await p.waitForSelector("role=dialog"); await sleep(500);
  await p.evaluate(axe); { const r = await p.evaluate(() => axe.run(document, { runOnly: ["wcag2a", "wcag2aa"] }));
    for (const v of r.violations) { bad++; console.log(`[gate] ${v.id}: ${v.help}\n   ${v.nodes[0].html.slice(0, 140)}`); } console.log(`gate: ${r.violations.length} violations`); }
  await p.goto("http://localhost:4174/?fast=1&tab=devices&plug=300"); await p.waitForSelector("text=DISK-3"); await p.getByRole("button", { name: /SMART|salud|health/i }).first().click().catch(() => {}); await sleep(900);
  await p.evaluate(axe); { const r = await p.evaluate(() => axe.run(document, { runOnly: ["wcag2a", "wcag2aa"] }));
    for (const v of r.violations) { bad++; console.log(`[health] ${v.id}: ${v.help}\n   ${v.nodes[0].html.slice(0, 140)}`); } console.log(`devices+health+hotplug: ${r.violations.length} violations`); }
  // QUIT dialog, the prepare wizard's options step, and the sidebar while a process runs (sections locked)
  const check = async (name) => { await p.evaluate(axe); const r = await p.evaluate(() => axe.run(document, { runOnly: ["wcag2a", "wcag2aa"] }));
    for (const v of r.violations) { bad++; console.log(`[${name}] ${v.id}: ${v.help}\n   ${v.nodes[0].html.slice(0, 140)}`); } console.log(`${name}: ${r.violations.length} violations`); };
  await p.goto("http://localhost:4174/?fast=1&tab=devices"); await p.waitForSelector("text=DISK-2"); await p.getByRole("button", { name: "QUIT" }).click(); await p.waitForSelector("role=dialog"); await sleep(400); await check("quit-dialog");
  { // the dialog must be on top of everything (a sticky sidebar once trapped it under the disk cards): probe a grid of points over it
    const hit = await p.evaluate(() => { const r = document.querySelector("[role=dialog]").getBoundingClientRect(); let out = 0, n = 0;
      for (let i = 1; i < 6; i++) for (let j = 1; j < 6; j++) { n++; const e = document.elementFromPoint(r.left + (r.width * i) / 6, r.top + (r.height * j) / 6); if (!e || !e.closest("[role=dialog]")) out++; } return { out, n }; });
    if (hit.out) { bad++; console.log(`[quit-dialog-on-top] ${hit.out}/${hit.n} probe points over the dialog hit something else (it is covered)`); } else console.log("quit-dialog-on-top: OK, nothing covers the dialog"); }
  await p.goto("http://localhost:4174/?fast=1&tab=prepare"); await p.getByRole("button", { name: /DISK-1/ }).click(); await p.getByRole("button", { name: /Next|Siguiente/ }).click(); await p.waitForSelector("text=/Partition table|Tabla de particiones/"); await p.getByLabel(/Volume name|Nombre del volumen/).fill("bad;name"); await sleep(300); await check("prepare-options-invalid-label");
  await p.goto("http://localhost:4174/?fast=1&speed=5&tab=wipe"); await p.getByRole("button", { name: /DISK-1/ }).click();
  for (let i = 0; i < 3; i++) { await p.getByRole("button", { name: /Next|Siguiente/ }).click(); await sleep(450); }
  await p.getByRole("checkbox").check(); await p.getByRole("textbox").fill("DISK-1"); await p.getByRole("button", { name: /Start|Iniciar/ }).click(); await p.waitForSelector("[role=progressbar]", { timeout: 20000 }); await sleep(500);
  if (!(await p.getByRole("button", { name: /Devices|Dispositivos/ }).first().isDisabled())) { bad++; console.log("[locked] sidebar sections are NOT disabled while a process runs"); }
  await check("sidebar-locked-while-running");
  // QUIT must always be reachable: the sidebar stays put even when the page is taller than the window
  { const q = await b.newPage({ viewport: { width: 1180, height: 600 } });
    await q.goto("http://localhost:4174/?fast=1&tab=devices&plug=100"); await q.waitForSelector("text=DISK-3"); await sleep(300);
    const tall = await q.evaluate(() => document.documentElement.scrollHeight); const bx = await q.getByRole("button", { name: "QUIT" }).boundingBox();
    if (tall <= 600 || bx.y + bx.height > 600) { bad++; console.log(`[quit-visible] page ${tall}px in a 600px window, QUIT at y=${Math.round(bx.y)}: not reachable without scrolling`); } else console.log(`quit-visible: page ${tall}px in a 600px window, QUIT at y=${Math.round(bx.y)}: OK`); }
  await b.close();
} finally { srv.kill(); }
process.exit(bad ? 1 : 0);
