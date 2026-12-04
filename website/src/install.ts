/** The distribution picker: how to install DeskLink there, in the README's own commands. */
interface Way { lead: string; cmd: string; after?: string }

const WAYS: Record<string, Way> = {
  flatpak: {
    lead: "The Flatpak bundle runs on every distribution. Download it from the release page, then:",
    cmd: "flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo\nflatpak install --user ./desklink-0.3.0-x86_64.flatpak",
    after: "Screen capture on Cinnamon, MATE and Xfce needs a native package instead.",
  },
  arch: {
    lead: "From the AUR, built from the tagged release or as the prebuilt package:",
    cmd: "yay -S desklink        # builds from source\nyay -S desklink-bin    # prebuilt",
  },
  nix: {
    lead: "Straight from the repository's flake:",
    cmd: "nix run github:derpx06/DeskLink",
  },
  debian: {
    lead: "Debian 13 and Ubuntu 24.04 or newer: build a native package from the recipe in the repository, or use the Flatpak bundle today.",
    cmd: "git clone https://github.com/derpx06/DeskLink && cd DeskLink\ndpkg-buildpackage -us -uc -b   # recipe in packaging/debian",
    after: "Ready-made .deb packages are on the way.",
  },
  fedora: {
    lead: "Fedora 43 or newer and openSUSE Tumbleweed: build an RPM from the recipe in the repository, or use the Flatpak bundle today.",
    cmd: "git clone https://github.com/derpx06/DeskLink && cd DeskLink\nrpmbuild -ba packaging/obs/desklink.spec",
    after: "H.264 needs gstreamer1-plugin-openh264 (Fedora) or gstreamer-plugins-libav (openSUSE); without it DeskLink uses VP8.",
  },
};

const escape = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;");
const mark = (cmd: string) => cmd.split("\n").map((line) => {
  const i = line.indexOf("#");
  return i < 0 ? escape(line) : `${escape(line.slice(0, i))}<span class="c">${escape(line.slice(i))}</span>`;
}).join("\n");

export function installPicker(root: Document) {
  const tabs = [...root.querySelectorAll<HTMLButtonElement>("[data-distro]")];
  const panel = root.querySelector<HTMLElement>("[data-install]");
  if (!panel || !tabs.length) return;

  const render = (key: string) => {
    const w = WAYS[key];
    const plain = w.cmd.replace(/\s+#.*$/gm, "");
    panel.innerHTML = `<p>${w.lead}</p><div class="cmd"><pre><code>${mark(w.cmd)}</code></pre><button type="button" data-copy>Copy</button></div>${w.after ? `<p class="note">${w.after}</p>` : ""}`;
    panel.querySelector<HTMLButtonElement>("[data-copy]")!.addEventListener("click", async (e) => {
      const b = e.currentTarget as HTMLButtonElement;
      try { await navigator.clipboard.writeText(plain); b.textContent = "Copied"; b.dataset.done = ""; }
      catch { b.textContent = "Select it"; }
      b.setAttribute("aria-live", "polite");
      setTimeout(() => { b.textContent = "Copy"; delete b.dataset.done; }, 1800);
    });
  };

  const select = (t: HTMLButtonElement, focus = false) => {
    tabs.forEach((x) => { x.setAttribute("aria-selected", String(x === t)); x.tabIndex = x === t ? 0 : -1; });
    if (focus) t.focus();
    render(t.dataset.distro!);
  };

  tabs.forEach((t, i) => {
    t.addEventListener("click", () => select(t));
    t.addEventListener("keydown", (e) => {
      const n = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
      if (n) { e.preventDefault(); select(tabs[(i + n + tabs.length) % tabs.length], true); }
    });
  });

  // A first guess from the browser: Arch- and Nix-based browsers seldom say so, so Flatpak (works everywhere) leads.
  select(tabs[0]);
}
