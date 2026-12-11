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
  await p.getByRole("button", { name: /Recuperación/ }).click(); await p.getByRole("button", { name: /Escanear/ }).click(); await p.waitForSelector("text=holiday.jpg"); await shot("09-recover");
  await p.getByRole("button", { name: /Formato/ }).click(); await shot("10-format");
  await b.close();
} finally { srv.kill(); }
