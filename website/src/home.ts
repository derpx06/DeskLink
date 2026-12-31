/* The home page. The hero stands still until the scroll moves it; the scene (show.ts) loads when the page is idle. */
import "./site.css";
import "./home.css";
import "./theme";
import "./copy";
import { STORE, platform } from "./platform";

const $ = <T extends HTMLElement>(s: string, r: ParentNode = document) => r.querySelector<T>(s)!;
const still = matchMedia("(prefers-reduced-motion: reduce)").matches;

// one line installs DeskLink: Linux or Windows, first the one the visitor is on
const cli = $(".cli"), lines: Record<string, string> = { linux: "curl -fsSL https://desklink.derpx06.com/install.sh | sh", windows: "irm https://desklink.derpx06.com/install.ps1 | iex" };
const pick = (os: string) => {
  cli.dataset.for = os; $("code", cli).textContent = lines[os]; $("[data-copy]", cli).dataset.copy = lines[os];
  cli.querySelectorAll<HTMLElement>("[data-os]").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.os === os)));
};
cli.addEventListener("click", (e) => { const b = (e.target as Element).closest<HTMLElement>("[data-os]"); if (b) pick(b.dataset.os!); });

cli.hidden = platform === "android" || platform === "ios"; // it is for a computer's terminal

// the buttons say what there is for the visitor's own device
const cta = $<HTMLAnchorElement>("#cta"), cta2 = $<HTMLAnchorElement>("#cta2"), to = (a: HTMLAnchorElement, text: string, href: string) => { a.textContent = text; a.href = href; };
if (platform === "windows") { to(cta, "Download for Windows", "download/#windows"); pick("windows"); }
if (platform === "android") { STORE ? to(cta, "Get it on Google Play", STORE) : to(cta, "Android app: coming soon", "download/#android"); to(cta2, "Get the computer app", "download/#linux"); }
if (platform === "mac") $(".assure").textContent = "No Mac app yet. DeskLink links Android with Windows and Linux.";
if (platform === "ios") $(".assure").textContent = "No iPhone or iPad app. DeskLink links Android with Windows and Linux.";
if (platform === "mac" || platform === "ios") to(cta, "See what it runs on", "download/");

const menu = $<HTMLDetailsElement>(".menu");
document.addEventListener("click", (e) => { const t = e.target as Element; if (menu.open && (!menu.contains(t) || t.closest(".menu a"))) menu.open = false; });
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && menu.open) { menu.open = false; $("summary", menu).focus(); } });

/* the hero's devices keep their places when the window or the font changes, until the scene takes over */
declare global { interface Window { place(ask?: boolean): Record<string, [number, number, number]>; Z: Record<string, number> } }
const keep = () => { if (!$(".show").classList.contains("live")) window.place(); }; addEventListener("resize", keep); void document.fonts.ready.then(keep);

/* depth in the hero: far things follow the mouse a little, near ones lean away from it more. One loop eases every layer, so quick
   movements stay smooth, and it fades out as the page is scrolled. "important" because GSAP writes translate:none on what it moves */
if (!still && matchMedia("(hover: hover) and (pointer: fine)").matches) {
  const layers = ([[".halo", 14], [".name", 9], [".lap", -7], [".wid.t", -16], [".pho", -17], [".wid.a", -24], [".wid.n", -30]] as const).map(([s, z]) => [$(".show " + s), z, s.slice(1)] as const);
  let tx = 0, ty = 0, x = 0, y = 0, f = 0;
  const step = () => {
    const k = Math.max(0, 1 - scrollY / (innerHeight * .6)), dx = tx * k - x, dy = ty * k - y; x += dx * .085; y += dy * .085;
    for (const [e, z, n] of layers) { const q = z / (window.Z[n] ?? 1); e.style.setProperty("translate", `${(x * q).toFixed(2)}px ${(y * q * .7).toFixed(2)}px`, "important"); }
    f = Math.abs(dx) + Math.abs(dy) > .002 ? requestAnimationFrame(step) : 0;
  };
  const wake = () => { if (!f && performance.now() > 1900) f = requestAnimationFrame(step); }; // after the opening movement
  addEventListener("pointermove", (e) => { if (scrollY > innerHeight * .6) return; tx = e.clientX / innerWidth * 2 - 1; ty = e.clientY / innerHeight * 2 - 1; wake(); }, { passive: true });
  addEventListener("scroll", () => { if (x || y) wake(); }, { passive: true });
  document.documentElement.addEventListener("pointerleave", () => { tx = ty = 0; wake(); });
}

/* things answer the mouse only when the mouse itself moves: while the page scrolls, cards slide under a resting pointer and would all light up */
const root = document.documentElement; let calm = !matchMedia("(hover: hover)").matches;
addEventListener("scroll", () => { if (!calm) { calm = true; root.classList.add("scrolls"); } }, { passive: true });
addEventListener("pointermove", (e) => { if (calm && (e.movementX || e.movementY)) { calm = false; root.classList.remove("scrolls"); } }, { passive: true });

/* the light on a panel follows the mouse */
document.addEventListener("pointermove", (e) => { const p = (e.target as Element).closest<HTMLElement>(".tile,.card,.panel,.also ul"); if (!p) return; const r = p.getBoundingClientRect(); p.style.setProperty("--px", e.clientX - r.left + "px"); p.style.setProperty("--py", e.clientY - r.top + "px"); }, { passive: true });

/* the cards can be played with: pause the song, answer or end the call, send the reply. Each goes back to how it was */
const PLAY = "M7 4v16l13-8z", PAUSE = "M8 5v14M16 5v14", TICK = "M5 13l5 5L20 7", UP = "M12 19V5M6 11l6-6 6 6", back = new WeakMap<Element, number>();
const later = (w: Element, f: () => void) => { clearTimeout(back.get(w)); back.set(w, window.setTimeout(f, 2400)); };
document.addEventListener("click", (e) => {
  const hit = (e.target as Element).closest<HTMLElement>(".wid :is(.pp,.ok,.no,.re i)"), w = hit?.closest<HTMLElement>(".wid"); if (!hit || !w) return;
  const line = w.querySelector("span")!.childNodes, path = hit.querySelector("path")!;
  if (hit.matches(".pp")) { const off = w.classList.toggle("off"); path.setAttribute("d", off ? PLAY : PAUSE); line[1].textContent = off ? "Paused" : "Playing on your phone"; }
  else if (hit.matches(".re i")) { const said = w.querySelector(".re")!.firstChild!; w.classList.add("sent"); path.setAttribute("d", TICK); said.textContent = "Sent"; later(w, () => { w.classList.remove("sent"); path.setAttribute("d", UP); said.textContent = "On my way!"; }); }
  else { const yes = hit.matches(".ok"); w.classList.toggle("live", yes); w.classList.toggle("over", !yes); line[1].textContent = yes ? "On the call" : "Call ended"; later(w, () => { w.classList.remove("live", "over"); line[1].textContent = "Incoming call"; }); }
});

/* ---------- the devices that travel down the page ---------- */
if (!still && !(navigator as { connection?: { saveData?: boolean } }).connection?.saveData) { const go = () => { const f = () => void import("./show").then((m) => m.start()).catch(() => {}); if ("requestIdleCallback" in window) requestIdleCallback(f, { timeout: 1500 }); else setTimeout(f, 300); };
  if (document.readyState === "complete") go(); else addEventListener("load", go); }
