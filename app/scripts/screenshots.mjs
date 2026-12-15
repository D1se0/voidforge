// Drives the built UI (in-browser mock helper) with Playwright and stores screenshots in docs/screenshots.
import { chromium } from "playwright";
import { spawn } from "node:child_process";
import { setTimeout as sleep } from "node:timers/promises";
const out = new URL("../../docs/screenshots/", import.meta.url).pathname;
const srv = spawn("npx", ["vite", "preview", "--port", "4173", "--strictPort"], { stdio: "ignore" });
try {
  await sleep(2500);
  const b = await chromium.launch();
  const p = await b.newPage({ viewport: { width: 1280, height: 800 } });
  await p.emulateMedia({ reducedMotion: "no-preference" });
  const base = "http://localhost:4173/";
  const shot = (n) => p.screenshot({ path: `${out}${n}.png` });
  await p.goto(base + "?fast=1&tab=devices"); await p.waitForSelector("text=DISK-2"); await p.selectOption("nav select", "es"); await sleep(200); await shot("01-devices-es");
  await p.selectOption("nav select", "en"); await sleep(200); await shot("02-devices-en");
  await p.selectOption("nav select", "es");
  await p.getByRole("button", { name: /Borrado seguro/ }).click(); await p.waitForSelector("text=DISK-1");
  await p.getByRole("button", { name: /DISK-1/ }).click(); await shot("03-wipe-device");
  await p.getByRole("button", { name: /Siguiente/ }).click(); await p.waitForSelector("text=Método de borrado"); await shot("04-wipe-method");
  await p.getByRole("button", { name: /Siguiente/ }).click(); await p.waitForSelector("text=Revisa lo que va a ocurrir"); await shot("05-wipe-review");
  await p.getByRole("button", { name: /Siguiente/ }).click(); await p.waitForSelector("role=checkbox");
  await p.getByRole("checkbox").check(); await p.getByRole("textbox").fill("DISK-1"); await shot("06-wipe-confirm");
  await p.getByRole("button", { name: /Iniciar/ }).click(); await sleep(1500);
  await p.waitForSelector("[role=progressbar]"); await sleep(1200); await shot("07-wipe-running-heatmap");
  await p.waitForSelector("text=Completado", { timeout: 60000 }); await shot("08-wipe-done");
  await p.getByRole("button", { name: /Recuperación/ }).click(); await p.getByRole("button", { name: /^Escanear$/ }).click(); await p.waitForSelector("role=tree"); await sleep(600);
  await p.getByRole("button", { name: /Fotos/ }).first().click(); await p.getByText("boda.png").click(); await p.waitForSelector("img[alt='boda.png']"); await sleep(500); await shot("09-recover");
  await p.getByRole("button", { name: /Formato/ }).click(); await shot("10-format");

  // ---- v1.2: start-up privileges dialog, hot-plug toast, disk type chips + SMART health
  const g = await b.newPage({ viewport: { width: 1360, height: 900 } });
  await g.goto(base + "?fast=1&gate=1&tab=devices"); await g.waitForSelector("role=dialog"); await g.selectOption("nav select", "es").catch(() => {}); await sleep(600); await g.screenshot({ path: `${out}21-elevation-gate.png` });
  await g.getByRole("button", { name: /contraseña de sudo|sudo password/i }).click(); await sleep(500); await g.screenshot({ path: `${out}22-elevation-sudo.png` });
  const h = await b.newPage({ viewport: { width: 1360, height: 900 } });
  await h.goto(base + "?fast=1&tab=devices&plug=1500"); await h.waitForSelector("text=DISK-2"); await h.selectOption("nav select", "es"); await h.waitForSelector("text=DISK-3", { timeout: 15000 }); await sleep(500); await h.screenshot({ path: `${out}23-hotplug-new-disk.png` });
  await h.getByRole("button", { name: /Leer salud/i }).first().click().catch(() => {}); await sleep(900); await h.screenshot({ path: `${out}24-disk-health.png` });
  // ---- v1.2.1: QUIT, locked navigation while a process runs, prepare a wiped disk (table + filesystem + mount)
  const r = await b.newPage({ viewport: { width: 1360, height: 900 } });
  const nx = async () => { await r.getByRole("button", { name: /Siguiente/ }).click(); await sleep(450); };
  await r.goto(base + "?fast=1&speed=40000&real=1&tab=wipe"); await r.waitForSelector("text=DISK-2"); await r.selectOption("nav select", "es"); await sleep(500);
  await r.getByRole("button", { name: /DISK-1/ }).click(); await nx(); await nx(); await nx();
  await r.getByRole("checkbox").check(); await r.getByRole("textbox").fill("DISK-1"); await r.getByRole("button", { name: /Iniciar/ }).click();
  await r.waitForSelector("text=Completado", { timeout: 60000 });
  await r.getByRole("button", { name: /Preparar disco/ }).first().click(); await r.getByRole("button", { name: /DISK-1/ }).click(); await nx(); await sleep(300);
  await r.getByLabel(/Nombre del volumen/).fill("MiUSB"); await r.getByLabel(/Sistema de archivos/).selectOption("exfat"); await r.getByRole("checkbox", { name: /Montar el disco/ }).check(); await sleep(300); await r.screenshot({ path: `${out}25-prepare-blank-disk.png` });
  await nx(); await nx(); await r.getByRole("checkbox").check(); await r.getByRole("textbox").fill("DISK-1"); await r.getByRole("button", { name: /Iniciar/ }).click();
  await r.waitForSelector("text=Montado en", { timeout: 60000 }); await sleep(400); await r.screenshot({ path: `${out}26-prepare-mounted.png` });
  const k = await b.newPage({ viewport: { width: 1360, height: 900 } });
  await k.goto(base + "?fast=1&speed=5&tab=wipe"); await k.waitForSelector("text=DISK-2"); await k.selectOption("nav select", "es"); await sleep(300);
  await k.getByRole("button", { name: /DISK-1/ }).click();
  for (let i = 0; i < 3; i++) { await k.getByRole("button", { name: /Siguiente/ }).click(); await sleep(450); }
  await k.getByRole("checkbox").check(); await k.getByRole("textbox").fill("DISK-1"); await k.getByRole("button", { name: /Iniciar/ }).click();
  await k.waitForSelector("[role=progressbar]", { timeout: 20000 }); await sleep(1500); await k.screenshot({ path: `${out}27-nav-locked-while-running.png` });
  await k.getByRole("button", { name: "QUIT" }).click(); await k.waitForSelector("role=dialog"); await sleep(400); await k.screenshot({ path: `${out}28-quit-dialog-running.png` });
  // ---- phase 10: real mode, unlock, verification, recovery explorer (fresh page: fast wipe speed)
  const q = await b.newPage({ viewport: { width: 1360, height: 900 } });
  const shot2 = (n) => q.screenshot({ path: `${out}${n}.png` });
  await q.goto(base + "?fast=1&speed=40000&tab=devices"); await q.waitForSelector("text=DISK-2"); await q.selectOption("nav select", "es"); await sleep(300);
  await q.getByRole("button", { name: /Activar modo real/ }).click(); await q.waitForSelector("role=dialog"); await sleep(400); await shot2("14-real-mode-dialog");
  await q.getByRole("dialog").getByRole("checkbox").check(); await q.getByRole("dialog").getByRole("textbox").fill("MODO REAL");
  await q.getByRole("dialog").getByRole("button", { name: /Activar modo real/ }).click(); await q.waitForSelector("text=MODO REAL >> nth=0"); await sleep(600);
  await q.getByRole("button", { name: /Borrado seguro/ }).click(); await q.waitForSelector("text=DISK-2"); await q.selectOption("nav select", "es"); await sleep(300); await shot2("15-unlock");
  await q.getByRole("button", { name: /Verificar disco/ }).click(); await q.waitForSelector("role=option >> nth=1", { state: "attached" });
  await q.selectOption("select >> nth=0", "DISK-1").catch(() => {}); await q.getByLabel(/Dispositivo/).selectOption("DISK-1");
  await q.getByRole("button", { name: /Inspeccionar disco/ }).click(); await sleep(700); await shot2("16a-verify-running");
  await q.waitForSelector("[data-testid=verdict]"); await sleep(1600); await shot2("16-verify-dirty");
  await q.getByRole("button", { name: /Borrado seguro/ }).click(); await q.getByRole("button", { name: /DISK-1/ }).click();
  await q.getByRole("button", { name: /Siguiente/ }).click(); await q.waitForSelector("text=Método de borrado"); await q.getByRole("button", { name: /Siguiente/ }).click();
  await q.waitForSelector("text=Revisa lo que va a ocurrir"); await q.getByRole("button", { name: /Siguiente/ }).click(); await q.waitForSelector("role=checkbox"); await q.getByRole("checkbox").check(); await q.getByRole("textbox").fill("DISK-1");
  await q.getByRole("button", { name: /Iniciar/ }).click(); await q.waitForSelector("text=Completado", { timeout: 60000 });
  await q.getByRole("button", { name: /Verificar ahora/ }).click(); await q.waitForSelector("[data-testid=verdict]"); await sleep(2200); await shot2("17-verify-clean");
  await q.getByRole("button", { name: /Recuperación/ }).click(); await q.getByLabel(/Dispositivo/).selectOption("DISK-1"); await q.getByRole("button", { name: /^Escanear$/ }).click(); await sleep(500); await shot2("18a-recover-scanning");
  await q.waitForSelector("role=tree"); await sleep(500); await q.getByRole("button", { name: /Fotos/ }).first().click(); await q.getByText("boda.png").click(); await q.waitForSelector("img[alt='boda.png']"); await sleep(500); await shot2("18-recover-explorer");
  await q.getByRole("checkbox", { name: "IMG_0001.jpg" }).check(); await q.getByRole("checkbox", { name: "boda.png" }).check();
  await q.getByRole("button", { name: /Recuperar seleccionados/ }).click(); await q.waitForSelector("text=recuperados"); await sleep(500); await shot2("19-recover-extracted");
  await b.close();
} finally { srv.kill(); }
