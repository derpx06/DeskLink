export {};
// Day and night: the head script picks before paint (a saved choice, else the system's); the switch swaps and saves it.
// Until someone chooses, the page follows the system as it changes.
const root = document.documentElement, dark = matchMedia("(prefers-color-scheme: dark)");
const label = () => document.querySelectorAll<HTMLButtonElement>(".theme").forEach((b) =>
  b.setAttribute("aria-label", root.dataset.theme === "night" ? "Switch to day theme" : "Switch to night theme"));
const saved = () => { try { return localStorage.getItem("theme"); } catch { return null; } };
dark.addEventListener("change", () => { if (!saved()) { root.dataset.theme = dark.matches ? "night" : "day"; label(); } });
for (const b of document.querySelectorAll<HTMLButtonElement>(".theme")) b.addEventListener("click", () => {
  root.dataset.theme = root.dataset.theme === "night" ? "day" : "night";
  try { localStorage.setItem("theme", root.dataset.theme); } catch {}
  label();
});
label();
