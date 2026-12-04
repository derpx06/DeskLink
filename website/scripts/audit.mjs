// Quick checks without extra downloads: share image, console errors, tab order, image alt, load weight.
import { chromium } from "playwright-core";
const b = await chromium.launch({ executablePath: "/usr/bin/chromium", args: ["--no-sandbox"] });
const p = await b.newPage({ viewport: { width: 1600, height: 840 }, deviceScaleFactor: 0.75 });
const errs = []; let bytes = 0;
p.on("console", (m) => m.type() === "error" && errs.push(m.text()));
p.on("response", async (r) => { try { bytes += (await r.body()).length; } catch {} });
await p.goto("http://localhost:4173", { waitUntil: "networkidle" });
await p.waitForTimeout(3500);
await p.screenshot({ path: "public/og.png" });
const tabs = [];
for (let i = 0; i < 14; i++) { await p.keyboard.press("Tab"); tabs.push(await p.evaluate(() => { const e = document.activeElement; return e.tagName + ":" + (e.getAttribute("aria-label") || e.textContent.trim().slice(0, 24)); })); }
const info = await p.evaluate(() => ({
  h1: document.querySelectorAll("h1").length,
  imgNoAlt: [...document.images].filter((i) => !i.hasAttribute("alt")).length,
  lang: document.documentElement.lang,
  title: document.title,
  desc: !!document.querySelector('meta[name=description]'),
  tinyTargets: [...document.querySelectorAll("a,button")].filter((e) => { const r = e.getBoundingClientRect(); return r.width && (r.height < 24 || r.width < 24); }).map((e) => e.textContent.trim().slice(0, 20)),
}));
console.log(JSON.stringify({ errs, kb: Math.round(bytes / 1024), tabs, info }, null, 1));
await b.close();
