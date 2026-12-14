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
  for (const tab of ["devices", "wipe", "format", "verify", "recover", "activity"]) {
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
  await b.close();
} finally { srv.kill(); }
process.exit(bad ? 1 : 0);
