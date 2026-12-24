// Copy buttons: <code>…</code><button data-copy="…">Copy</button>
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
