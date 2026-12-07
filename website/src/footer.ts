// footer: the giant wordmark is lit where the pointer is (a tap on touch); on first view a light runs once from "Desk" to "Link"
const word = document.querySelector<HTMLElement>(".fx-word");
const foot = word?.closest("footer");
if (word && foot) {
  let raf = 0;
  const set = (x: number, y: number) => { word.style.setProperty("--fx", `${x}%`); word.style.setProperty("--fy", `${y}%`); };
  const aim = (e: PointerEvent) => {
    cancelAnimationFrame(raf);
    raf = requestAnimationFrame(() => {
      const r = word.getBoundingClientRect();
      set(Math.round(((e.clientX - r.left) / r.width) * 100), Math.round(((e.clientY - r.top) / r.height) * 100));
    });
  };
  foot.addEventListener("pointermove", aim, { passive: true });
  foot.addEventListener("pointerdown", aim, { passive: true });
  foot.addEventListener("pointerleave", () => { cancelAnimationFrame(raf); set(50, 35); });
  new IntersectionObserver(([en], io) => {
    if (!en.isIntersecting) return;
    io.disconnect();
    word.classList.add("lit");   // CSS runs it only without prefers-reduced-motion
    word.addEventListener("animationend", () => word.classList.remove("lit"), { once: true });
  }, { threshold: 0.5 }).observe(word);
}
export {};
