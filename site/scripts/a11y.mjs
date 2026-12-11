import { chromium } from "playwright"; import { createServer } from "node:http"; import { readFileSync, existsSync } from "node:fs"; import { extname, join } from "node:path";
const BASE = process.env.BASE_PATH ?? "/voidforge/"; const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".png": "image/png", ".woff2": "font/woff2", ".woff": "font/woff" };
const srv = createServer((q, r) => { let p = q.url.split("?")[0].slice(BASE.length) || "index.html"; const f = join("dist", p); if (!existsSync(f)) { r.writeHead(404).end(); return; } r.writeHead(200, { "content-type": types[extname(f)] ?? "x" }).end(readFileSync(f)); }).listen(4178);
const axe = readFileSync("node_modules/axe-core/axe.min.js", "utf8"); const b = await chromium.launch(); const pg = await b.newPage({ viewport: { width: 1440, height: 900 } });
await pg.goto(`http://localhost:4178${BASE}`); await pg.waitForTimeout(3000); await pg.addScriptTag({ content: axe });
const r = await pg.evaluate(() => axe.run(document, { runOnly: ["wcag2a", "wcag2aa"] })); let n = 0;
for (const v of r.violations) { n++; console.log(v.impact, v.id, v.help, v.nodes.slice(0, 3).map((x) => x.target.join(" ")).join(" ; ")); }
console.log(`axe: ${r.violations.length} violations, ${r.passes.length} rules passed`); await b.close(); srv.close(); process.exit(n ? 1 : 0);
