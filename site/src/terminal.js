// The terminal page: vedi itself, the size of the window, reading its own docs.

import { mount } from "./vedi/pager.js";

const screen = document.querySelector("pre");
const touch = document.querySelector(".touch");

// q goes back to the page that led here, or to the docs.
function quit() {
  const from = document.referrer && new URL(document.referrer);
  if (from && from.origin === location.origin && from.pathname !== location.pathname && history.length > 1) history.back();
  else location.href = "docs/";
}

try {
  const text = await fetch("docs.json").then((r) => (r.ok ? r.json() : Promise.reject(new Error(r.status))));
  const pager = await mount(screen, { text, config: "theme vedi\nwrap_style word\n", maxCols: 400, maxRows: 200, below: () => touch.offsetHeight, quit });
  // With a mouse vedi has the keys at once; a phone asks for them with the Keyboard button.
  if (matchMedia("(pointer: fine)").matches) pager.keyboard();
  for (const b of touch.children) {
    // The keyboard stays up: the button does not take the focus.
    b.addEventListener("pointerdown", (e) => e.preventDefault());
    b.addEventListener("click", () => (b.dataset.key ? pager.key(b.dataset.key) : pager.keyboard()));
  }
} catch {
  touch.remove();
  screen.replaceWith(Object.assign(document.createElement("p"), { innerHTML: 'vedi did not load. <a href="docs/">Read the docs as pages.</a>' }));
}
