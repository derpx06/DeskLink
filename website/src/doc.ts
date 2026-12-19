// The reading pages (privacy, terms, support, download, security, press, 404): fonts, the site's styles, the footer's
// wordmark light and copy buttons. None of the home page's 3D hero, GSAP story or smooth scrolling.
import "@fontsource-variable/mona-sans";
import "@fontsource-variable/fraunces/opsz.css";
import "@fontsource-variable/fraunces/opsz-italic.css";
import "@fontsource-variable/jetbrains-mono";
import "./page.css";
import "./doc.css";
import "./footer";
import "./theme";

document.addEventListener("click", (e) => {
  const b = (e.target as Element).closest<HTMLButtonElement>("button[data-copy]");
  if (!b) return;
  navigator.clipboard?.writeText(b.dataset.copy!).then(() => {
    b.textContent = "Copied"; b.classList.add("ok");
    setTimeout(() => { b.textContent = "Copy"; b.classList.remove("ok"); }, 1500);
  }, () => {});
});

// 404.html sets <base href="/"> so it works at any depth; keep its in-page links (skip, back to top) on this page.
if (document.querySelector("base")) {
  for (const a of document.querySelectorAll<HTMLAnchorElement>('a[href^="#"]')) a.href = location.pathname + location.search + a.getAttribute("href");
}
