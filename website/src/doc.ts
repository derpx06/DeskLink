// The reading pages (privacy, terms, support, download, security, press, 404): styles, the theme switch and copy buttons.
import "./site.css";
import "./doc.css";
import "./theme";

document.addEventListener("click", (e) => {
  const b = (e.target as Element).closest<HTMLButtonElement>("button[data-copy]");
  if (!b) return;
  const say = (text: string, ok: boolean, ms: number) => {
    b.textContent = text; b.classList.toggle("ok", ok);
    setTimeout(() => { b.textContent = "Copy"; b.classList.remove("ok"); }, ms);
  };
  // the browser may refuse the clipboard (no https, or blocked): select the command, so one key copies it
  const byHand = () => { getSelection()?.selectAllChildren(b.previousElementSibling!); say("Press Ctrl+C", false, 4000); };
  if (navigator.clipboard) navigator.clipboard.writeText(b.dataset.copy!).then(() => say("Copied", true, 1500), byHand); else byHand();
});

// 404.html sets <base href="/"> so it works at any depth; keep its in-page links (skip, back to top) on this page.
if (document.querySelector("base")) {
  for (const a of document.querySelectorAll<HTMLAnchorElement>('a[href^="#"]')) a.href = location.pathname + location.search + a.getAttribute("href");
}
