// Serves dist/ under the real base path, loads every section in Chromium, fails on console errors, overflow or empty canvas; saves screenshots.
import { chromium } from "playwright";
import { createServer } from "node:http";
import { readFileSync, existsSync, mkdirSync } from "node:fs";
import { extname, join } from "node:path";
const BASE = process.env.BASE_PATH ?? "/voidforge/"; const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".png": "image/png", ".woff2": "font/woff2", ".woff": "font/woff" };
const srv = createServer((q, r) => { let p = decodeURIComponent(q.url.split("?")[0]); if (!p.startsWith(BASE)) { r.writeHead(404).end(); return; } p = p.slice(BASE.length) || "index.html"; const f = join("dist", p); if (!existsSync(f)) { r.writeHead(404).end(); return; } r.writeHead(200, { "content-type": types[extname(f)] ?? "application/octet-stream" }).end(readFileSync(f)); }).listen(4177);
mkdirSync("shots", { recursive: true });
const b = await chromium.launch(); let fail = 0; const bad = (m) => { fail++; console.log("FAIL", m); };
for (const [name, vp] of [["desktop", { width: 1440, height: 900 }], ["mobile", { width: 390, height: 844 }]]) {
  const pg = await b.newPage({ viewport: vp }); const errs = [];
  pg.on("console", (m) => m.type() === "error" && errs.push(m.text())); pg.on("pageerror", (e) => errs.push(String(e))); pg.on("requestfailed", (r) => errs.push("reqfail " + r.url()));
  pg.on("response", (r) => r.status() >= 400 && errs.push(r.status() + " " + r.url()));
  await pg.goto(`http://localhost:4177${BASE}`); await pg.waitForTimeout(2600);
  await pg.screenshot({ path: `shots/${name}-hero.png` });
  const ids = await pg.$$eval("section[id]", (s) => s.map((x) => x.id)); if (ids.length !== 14) bad(`${name}: expected 14 sections, got ${ids.length}`);
  for (const id of ids) { await pg.evaluate((i) => document.getElementById(i).scrollIntoView(), id); await pg.waitForTimeout(900); if (id !== "inicio") await pg.screenshot({ path: `shots/${name}-${id}.png` }); }
  const ov = await pg.evaluate(() => document.documentElement.scrollWidth - innerWidth); if (ov > 2) bad(`${name}: horizontal overflow ${ov}px`);
  const imgs = await pg.$$eval("img", (a) => a.filter((i) => !i.complete || i.naturalWidth === 0).length); if (imgs) bad(`${name}: ${imgs} broken images`);
  const px = await pg.evaluate(() => { const c = document.querySelector("canvas.platter"); const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data; let n = 0; for (let i = 3; i < d.length; i += 400) if (d[i]) n++; return n; }); if (px < 50) bad(`${name}: canvas looks empty`);
  if (errs.length) bad(`${name}: console/network errors: ${errs.join(" | ")}`);
  // interactions
  await pg.evaluate(() => document.getElementById("borrado").scrollIntoView()); await pg.click("button[role=tab]:has-text('gutmann')"); const t = await pg.textContent("#borrado .chip.sig"); if (!/\/35/.test(t)) bad(`${name}: gutmann not 35 passes (${t})`);
  await pg.evaluate(() => document.getElementById("cli").scrollIntoView()); await pg.click("#cli button[role=tab]:has-text('format')"); await pg.waitForTimeout(400); await pg.check("#cli input[aria-label='Usar --full']"); if (!(await pg.textContent("#cli pre.code")).includes("voidforge format --full")) bad(`${name}: cli builder`);
  await pg.evaluate(() => document.getElementById("faq").scrollIntoView()); await pg.click("#faq button[aria-expanded=false]"); await pg.waitForTimeout(500);
  console.log(name, "sections", ids.length, "ok");
  await pg.close();
}
// reduced motion must still render
const ctx = await b.newContext({ reducedMotion: "reduce", viewport: { width: 1280, height: 800 } }); const rp = await ctx.newPage(); await rp.goto(`http://localhost:4177${BASE}`); await rp.waitForTimeout(800); if (!(await rp.textContent("h1")).includes("VOIDFORGE")) bad("reduced-motion hero");
await b.close(); srv.close(); console.log(fail ? `visual: ${fail} FAILED` : "visual: all passed"); process.exit(fail ? 1 : 0);
