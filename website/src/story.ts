/* The page: plain sections, one feature each, with the app's real screens. All motion is CSS (a load-in for the opening
   picture, a scroll-driven settle for the rest), so nothing here runs per frame. */
import "@fontsource-variable/mona-sans";
import "@fontsource-variable/fraunces/opsz.css";
import "@fontsource-variable/fraunces/opsz-italic.css";
import "@fontsource-variable/jetbrains-mono";
import "./page.css";
import { initGet } from "./demos";
import "./travel";
import "./micro";
import "./beacon";

// native packages exist for these (README "Supported distributions"; Mint and Pop!_OS run the Ubuntu 24.04 .deb,
// EndeavourOS the AUR); everything else is the Flatpak
const OS = [["ubuntu", "Ubuntu"], ["debian", "Debian"], ["fedora", "Fedora"], ["opensuse", "openSUSE"], ["archlinux", "Arch Linux"], ["manjaro", "Manjaro"],
  ["nixos", "NixOS"], ["linuxmint", "Linux Mint"], ["popos", "Pop!_OS"], ["endeavouros", "EndeavourOS"], ["flatpak", "Any other (x86_64), with the Flatpak"]];

export function initStory() {
  const os = document.querySelector(".os"); if (os) os.innerHTML = OS.map(([f, n]) => `<li><img src="os/${f}.svg" alt="" width="20" height="20" loading="lazy">${n}</li>`).join("");
  initGet();
  // the clipboard preview: what is typed here shows up in the phone card, as it would after a copy
  const tin = document.querySelector<HTMLInputElement>("#try-in"), tout = document.querySelector<HTMLElement>("#try-out");
  let tt = 0;
  tin?.addEventListener("input", () => { clearTimeout(tt); tt = window.setTimeout(() => {
    tout!.textContent = tin.value.trim() || tin.placeholder; tout!.parentElement!.classList.remove("got"); void tout!.offsetWidth; tout!.parentElement!.classList.add("got"); }, 180); });
  // the phone menu closes once a place in it is chosen
  const menu = document.querySelector<HTMLDetailsElement>(".menu");
  menu?.addEventListener("click", (e) => { if ((e.target as Element).closest("a")) menu.open = false; });
  // the page colour follows the section in the middle of the screen (see page.css); dark until the first one arrives
  const parts = [...document.querySelectorAll<HTMLElement>("[data-bg]")];
  let tone = "", queued = false;
  const pick = () => {
    queued = false; const mid = innerHeight * 0.75; let t = "ink";
    for (const s of parts) if (s.getBoundingClientRect().top <= mid) t = s.dataset.bg!;
    if (t !== tone) { tone = t; document.body.dataset.bg = t; }
  };
  addEventListener("scroll", () => { if (!queued) { queued = true; requestAnimationFrame(pick); } }, { passive: true });
  addEventListener("resize", pick); pick();
}

// features: which page the held window shows follows how far the reader has scrolled through it
{
  const carry = document.querySelector<HTMLElement>(".carry");
  if (carry) {
    const says = [...carry.querySelectorAll(".says>div")], pics = [...carry.querySelectorAll(".dots3 button, .cphone img")];
    let at = 0;
    const turn = () => {
      const r = carry.getBoundingClientRect(), p = -r.top / Math.max(1, r.height - innerHeight);
      const i = Math.min(says.length - 1, Math.max(0, Math.floor(p * says.length)));
      if (i === at) return;
      at = i; carry.dataset.step = String(i); says.forEach((d, k) => d.classList.toggle("on", k === i)); pics.forEach((d) => d.classList.toggle("on", [...d.parentElement!.children].indexOf(d) === i));
    };
    addEventListener("scroll", turn, { passive: true }); addEventListener("resize", turn); turn();
  }
}

// the step dots jump to their stop
{
  const carry = document.querySelector<HTMLElement>(".carry");
  carry?.querySelectorAll<HTMLButtonElement>(".dots3 button").forEach((b, k, all) => b.addEventListener("click", () => {
    const top = carry.getBoundingClientRect().top + scrollY, len = carry.offsetHeight - innerHeight;
    scrollTo({ top: top + len * (k + 0.5) / all.length, behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
  }));
}
