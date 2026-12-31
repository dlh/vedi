// Typing vedi on a page runs it: the terminal page, vedi reading the docs.

const WORD = "vedi";
let typed = "";
addEventListener("keydown", (e) => {
  if (e.ctrlKey || e.metaKey || e.altKey || e.target.closest?.("input, textarea, select, [contenteditable], [role=application]")) return (typed = "");
  typed = (typed + e.key).slice(-WORD.length);
  if (typed === WORD) location.href = new URL("terminal.html", import.meta.url);
});
