// The reading pages (privacy, terms, support, download, security, press, 404): styles, the theme switch and copy buttons.
import "./site.css";
import "./doc.css";
import "./theme";
import "./copy";

// 404.html sets <base href="/"> so it works at any depth; keep its in-page links (skip, back to top) on this page.
if (document.querySelector("base")) {
  for (const a of document.querySelectorAll<HTMLAnchorElement>('a[href^="#"]')) a.href = location.pathname + location.search + a.getAttribute("href");
}
