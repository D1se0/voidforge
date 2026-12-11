// every in-page anchor must have a target; every public asset referenced must exist.
import { readFileSync, existsSync } from "node:fs"; import { readdirSync } from "node:fs";
const src = readdirSync("src/components").map((f) => readFileSync("src/components/" + f, "utf8")).join("\n"); const ids = new Set([...src.matchAll(/id="([a-z]+)"/g)].map((m) => m[1]));
let bad = 0; for (const m of src.matchAll(/href="#([a-z]+)"/g)) if (!ids.has(m[1])) { console.log("missing anchor", m[1]); bad++; }
for (const m of src.matchAll(/\["(\d\d-[a-z0-9-]+)"/g)) if (!existsSync(`public/shots/${m[1]}.png`)) { console.log("missing shot", m[1]); bad++; }
console.log(bad ? `links: ${bad} problems` : "links: ok"); process.exit(bad ? 1 : 0);
