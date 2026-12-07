import { defineConfig } from "vite";

export default defineConfig({
  base: "./",
  build: { target: "es2022", cssMinify: true, assetsInlineLimit: 2048, chunkSizeWarningLimit: 600 },   // three.js is one lazy chunk, loaded only for the WebGL scenes
  server: { host: true },
});
