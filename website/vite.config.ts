import { defineConfig } from "vite";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { relative, dirname } from "node:path";

const at = (p: string) => fileURLToPath(new URL(p, import.meta.url));
const ROOT = at("./");
// {{version}} in a page is the released version (package.json): the download links point at that release's files.
const VERSION: string = JSON.parse(readFileSync(at("package.json"), "utf8")).version;
const PAGES = ["privacy", "terms", "support", "download", "security", "press"];

// The reading pages share one header and footer: `<!-- @header -->` / `<!-- @footer -->` in a page's HTML is replaced by
// partials/<name>.html, with {{up}} set to the way back to the site root ("../" from privacy/index.html, "" from 404.html).
const partials = {
  name: "partials",
  transformIndexHtml: {
    order: "pre" as const,
    handler(html: string, ctx: { filename: string }) {
      const rel = relative(ROOT, dirname(ctx.filename));
      const up = rel ? "../".repeat(rel.split(/[\\/]/).length) : "";
      return html.replace(/<!-- @(\w+) -->/g, (_, name: string) => readFileSync(at(`partials/${name}.html`), "utf8").replaceAll("{{up}}", up)).replaceAll("{{version}}", VERSION);
    },
  },
};

export default defineConfig({
  base: "./",
  plugins: [partials],
  build: {
    target: "es2022", cssMinify: true, assetsInlineLimit: 2048,
    rollupOptions: { input: { main: at("index.html"), notfound: at("404.html"), ...Object.fromEntries(PAGES.map((p) => [p, at(`${p}/index.html`)])) } },
  },
  server: { host: true },
});
