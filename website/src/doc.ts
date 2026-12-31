// The reading pages (privacy, terms, support, download, security, press, 404): styles, the theme switch and copy buttons.
import "./site.css";
import "./doc.css";
import "./theme";
import "./copy";
import { STORE, platform } from "./platform";

// 404.html sets <base href="/"> so it works at any depth; keep its in-page links (skip, back to top) on this page.
if (document.querySelector("base")) {
  for (const a of document.querySelectorAll<HTMLAnchorElement>('a[href^="#"]')) a.href = location.pathname + location.search + a.getAttribute("href");
}

// The download page: on Windows its part comes before Linux; the Play Store link shows once there is one.
const win = document.querySelector("#windows"), first = document.querySelector("#linux + h3");
if (win && first && platform === "windows") {
  const part: Element[] = [];
  for (let e: Element | null = win; e && e.tagName !== "H2"; e = e.nextElementSibling) part.push(e);
  first.before(...part);
}
const app = document.querySelector("#android");
if (app && STORE) {
  app.querySelector(".soon")?.remove();
  const a = Object.assign(document.createElement("a"), { href: STORE, textContent: "Get DeskLink on Google Play" });
  app.nextElementSibling!.replaceChildren(a, ". It works on phones and tablets with Android 7 or newer.");
}
