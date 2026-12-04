// node scripts/shoot.mjs <outdir> [url]: viewport shots at scroll stops, desktop and phone.
import { chromium } from "playwright-core";
const out = process.argv[2] ?? "shots-review";
const url = process.argv[3] ?? "http://localhost:4173/";
const stops = [0, 0.06, 0.12, 0.2, 0.28, 0.36, 0.44, 0.52, 0.6, 0.7, 0.8, 0.9, 1];
const browser = await chromium.launch({ executablePath: "/usr/bin/chromium", args: ["--use-gl=swiftshader", "--enable-unsafe-swiftshader"] });
for (const [name, viewport, reduce] of [["desktop", { width: 1440, height: 900 }, false], ["phone", { width: 390, height: 844 }, false], ["desktop-reduced", { width: 1440, height: 900 }, true]]) {
  const page = await browser.newPage({ viewport, deviceScaleFactor: 1, reducedMotion: reduce ? "reduce" : "no-preference" });
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
  await page.goto(url, { waitUntil: "networkidle" });
  await page.waitForTimeout(3200);
  const h = await page.evaluate(() => document.documentElement.scrollHeight - innerHeight);
  for (const [i, f] of stops.entries()) {
    await page.evaluate((y) => window.scrollTo(0, y), Math.round(h * f));
    await page.waitForTimeout(1600);
    await page.screenshot({ path: `${out}/${name}-${String(i).padStart(2, "0")}.png` });
  }
  console.log(name, "height", h, "errors", errors.length ? errors : "none");
  await page.close();
}
await browser.close();
