// The docs and tutorial run in vedi at the size of the window.

import { mount } from "./vedi/pager.js";

const screen = document.querySelector("pre");
const touch = document.querySelector(".touch");

// q goes back to the page that led here, or to the docs.
function quit() {
  const from = document.referrer && new URL(document.referrer);
  if (from && from.origin === location.origin && from.pathname !== location.pathname && history.length > 1) history.back();
  else location.href = "docs/";
}

const tutorial = new URLSearchParams(location.search).has("tutorial");
if (tutorial) {
  document.title = "Tutorial · vedi";
  screen.setAttribute("aria-label", "vedi tutorial. q goes back.");
  touch.querySelector('[data-key="q"]').innerHTML = "<kbd>q</kbd> Back";
}
try {
  const pager = await mount(screen, { tutorial, docs: !tutorial, config: "theme vedi\nwrap no\nwrap_style word\n", maxCols: 400, maxRows: 200, below: () => touch.offsetHeight, quit });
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
