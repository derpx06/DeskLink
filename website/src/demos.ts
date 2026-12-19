/* The Get it switcher: Linux or Android, then the distribution, with the exact commands and copy buttons. */
const REL = "https://github.com/derpx06/DeskLink/releases";
const $ = <T extends HTMLElement>(sel: string, r: ParentNode = document) => r.querySelector<T>(sel)!;

/* Get it: Linux or Android, then the distribution; the exact commands, with copy buttons */
const DIST: [string, string, string][] = [["ubuntu", "Ubuntu", "ubuntu"], ["mint", "Linux Mint", "linuxmint"], ["popos", "Pop!_OS", "popos"], ["debian", "Debian", "debian"],
  ["fedora", "Fedora", "fedora"], ["opensuse", "openSUSE", "opensuse"], ["arch", "Arch Linux", "archlinux"], ["endeavour", "EndeavourOS", "endeavouros"], ["manjaro", "Manjaro", "manjaro"],
  ["nixos", "NixOS", "nixos"], ["other", "Any other", "flatpak"]];
const FLATPAK = ["flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo", "flatpak install --user ./desklink-*-x86_64.flatpak"];
const esc = (t: string) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/"/g, "&quot;");
// shown with each short word kept whole (a flag never splits at its hyphen); long ones (URLs) may still break anywhere.
// Display only: the copy button carries the exact command in data-copy.
const words = (c: string) => c.split(/(\s+)/).map((w) => (/\s/.test(w) || w.length > 24 ? esc(w).replace(/\//g, "/<wbr>") : `<span class="w">${esc(w)}</span>`)).join("");
const line = (c: string) => `<div class="line"><code>${words(c)}</code><button type="button" data-copy="${esc(c)}" aria-label="Copy command: ${esc(c)}">Copy</button></div>`;
function how(id: string, name: string) {
  if (id === "arch" || id === "manjaro" || id === "endeavour") return `<h3>${name}</h3><p>The AUR package is coming soon. Until then, build the package from the repository (it builds the tagged release from source):</p>${line("git clone https://github.com/derpx06/DeskLink.git && cd DeskLink/packaging/aur/desklink && makepkg -si")}<p>Or use the Flatpak: <a href="${REL}" rel="noopener">download the bundle</a> from the release page, then:</p>${FLATPAK.map(line).join("")}`;
  if (id === "nixos") return `<h3>NixOS, with the flake</h3><p>Run it straight from the repository (stock NixOS needs flakes switched on, hence the flag):</p>${line('nix --extra-experimental-features "nix-command flakes" run github:derpx06/DeskLink')}<p>To keep it, add the flake\'s <code>packages.default</code> to <code>environment.systemPackages</code> or home-manager.</p>`;
  const native = id === "other" ? ` On RHEL 9, AlmaLinux 9, Rocky 9, Debian 12 and Ubuntu 22.04 the Flatpak is the only way: their libadwaita is too old for a native build.` : ` Prefer a native package? Build one with the recipes in <a href="https://github.com/derpx06/DeskLink/tree/master/packaging" rel="noopener">packaging/</a>.`;
  return `<h3>${name}, with the Flatpak</h3><p><a href="${REL}" rel="noopener">Download the Flatpak bundle</a> from the release page. It needs Flatpak: on Ubuntu and Debian run <code>sudo apt install flatpak</code> and log out and in, elsewhere see <a href="https://flatpak.org/setup/" rel="noopener">flatpak.org/setup</a>. Then:</p>${FLATPAK.map(line).join("")}<p>Everything it needs is bundled.${native}</p>`;
}
export function initGet() {
  const get = document.getElementById("get"); if (!get) return;
  const pills = $(".pills", get), cmd = $("#cmd", get), tabs = [...get.querySelectorAll<HTMLButtonElement>(".tabs button")];
  const pick = (id: string) => { const d = DIST.find((x) => x[0] === id)!; pills.querySelectorAll("button").forEach((b) => { b.setAttribute("aria-checked", String(b.dataset.d === id)); b.tabIndex = b.dataset.d === id ? 0 : -1; }); cmd.innerHTML = how(id, d[1]); };
  for (const [id, name, logo] of DIST) {
    const b = document.createElement("button"); b.type = "button"; b.dataset.d = id; b.setAttribute("role", "radio"); b.innerHTML = `<img src="os/${logo}.svg" alt="" width="16" height="16">${name}`;
    b.addEventListener("click", () => pick(id));
    // radio group: arrow keys move the choice, only the checked one is in the Tab order
    b.addEventListener("keydown", (e) => {
      const k = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0; if (!k) return;
      const i = DIST.findIndex((x) => x[0] === id), n = DIST[(i + k + DIST.length) % DIST.length][0]; pick(n); pills.querySelector<HTMLElement>(`[data-d="${n}"]`)!.focus(); e.preventDefault(); });
    pills.appendChild(b);
  }
  const ua = navigator.userAgent;
  pick(/Fedora/i.test(ua) ? "fedora" : /Ubuntu/i.test(ua) ? "ubuntu" : /Manjaro/i.test(ua) ? "manjaro" : "ubuntu");
  cmd.addEventListener("click", (e) => {
    const b = (e.target as HTMLElement).closest<HTMLButtonElement>("button[data-copy]"); if (!b) return;
    navigator.clipboard?.writeText(b.dataset.copy!).then(() => { b.textContent = "Copied"; b.classList.add("ok"); setTimeout(() => { b.textContent = "Copy"; b.classList.remove("ok"); }, 1500); }, () => {});
  });
  const tab = (t: string) => { tabs.forEach((b) => { b.setAttribute("aria-selected", String(b.dataset.t === t)); b.tabIndex = b.dataset.t === t ? 0 : -1; });
    $(".tp-linux", get).hidden = t !== "linux"; $(".tp-android", get).hidden = t !== "android"; pills.hidden = t !== "linux"; };
  tabs.forEach((b) => b.addEventListener("click", () => tab(b.dataset.t!)));
  // arrow keys move between the two tabs, as in any tab list
  tabs.forEach((b, i) => b.addEventListener("keydown", (e) => {
    if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
    const n = tabs[(i + (e.key === "ArrowRight" ? 1 : tabs.length - 1)) % tabs.length]; tab(n.dataset.t!); n.focus(); e.preventDefault(); }));
  document.querySelectorAll<HTMLAnchorElement>('a[href="#get"][data-t]').forEach((a) => a.addEventListener("click", () => tab(a.dataset.t!)));
  if (/Android/i.test(ua)) {
    tab("android");
    // on a phone the phone app comes first: the two hero buttons swap roles
    const [pri, sec] = document.querySelectorAll<HTMLAnchorElement>(".go a");
    if (pri && sec) { const lab = (a: HTMLElement) => a.querySelector<HTMLElement>("span") ?? a; [lab(pri).textContent, lab(sec).textContent] = [lab(sec).textContent, lab(pri).textContent]; [pri.dataset.t, sec.dataset.t] = [sec.dataset.t, pri.dataset.t]; }
  }
}
