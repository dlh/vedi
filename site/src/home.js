import { Pager, ROWS } from "./pager.js";

const $ = (s, root = document) => root.querySelector(s);
const $$ = (s, root = document) => [...root.querySelectorAll(s)];
const still = matchMedia("(prefers-reduced-motion: reduce)");

// The pager.

const demo = $(".demo");
const hero = $(".hero");
const screen = $(".screen", demo);
const parts = {
  screen: $(".rows", demo),
  scrollbar: $(".bar", demo),
  status: $(".status", demo),
};
const live = $(".live", demo);
const pager = new Pager(demo.dataset.log);
pager.pose();
pager.copy = async (text) => navigator.clipboard.writeText(text);
pager.changed = draw;

function draw() {
  for (const [part, el] of Object.entries(parts)) el.innerHTML = pager[part]();
}

let playing = false;

// The visitor has the keys: the leaders point at the opening pose, so they go.
function take() {
  playing = false;
  hero.classList.add("taken");
}

function press(key, mods) {
  const taken = pager.press(key, mods);
  if (taken) {
    take();
    draw();
    const v = pager.view;
    live.textContent = pager.message?.text ?? v.lines[v.cur.l] ?? "";
  }
  return taken;
}

// Extensions with keys of their own, such as Vimium, leave a text field alone.
screen.contentEditable = "true";
screen.spellcheck = false;
screen.inputMode = "none";
for (const type of ["beforeinput", "paste", "drop"]) screen.addEventListener(type, (e) => e.preventDefault());

screen.addEventListener("keydown", (e) => {
  const taken = press(e.key, { shift: e.shiftKey, ctrl: e.ctrlKey, alt: e.altKey, cmd: e.metaKey });
  // With Shift, the browser would select the page's own text around the screen.
  if (taken || (e.shiftKey && /^(Arrow|Page|Home|End)/.test(e.key))) e.preventDefault();
});

const place = (e) => {
  const box = parts.screen.getBoundingClientRect();
  // The text starts past the padding of the rows and of the row.
  const row = $(".r", parts.screen);
  const left = row.getBoundingClientRect().left + parseFloat(getComputedStyle(row).paddingLeft);
  const cell = $(".cell", demo).getBoundingClientRect().width / 10;
  return {
    l: pager.view.top + Math.floor(((e.clientY - box.top) * ROWS) / box.height),
    c: Math.max(0, Math.floor((e.clientX - left) / cell)),
  };
};
// The selection takes in the cell pressed and the cell under the pointer.
// Shift keeps the end it has, which is a place between cells.
let grip;
const reach = (to) => {
  const v = pager.view;
  const [from, end] = grip;
  const on = to.l > from.l || (to.l === from.l && to.c >= from.c);
  v.move(on ? { l: to.l, c: to.c + 1 } : to, true);
  v.anchor = { ...(on ? from : end) };
};
parts.screen.addEventListener("pointerdown", (e) => {
  if (e.button || pager.prompt) return;
  take();
  pager.message = null;
  const v = pager.view;
  const at = place(e);
  if (e.shiftKey) {
    grip = Array(2).fill(v.anchor ?? { ...v.cur });
    reach(at);
  } else {
    v.move(at, false);
    const { l, c } = v.cur;
    grip = [v.cur, { l, c: Math.min(c + 1, (v.lines[l] ?? "").length) }];
  }
  if (e.pointerType === "mouse") {
    e.preventDefault();
    screen.focus({ preventScroll: true });
    parts.screen.setPointerCapture(e.pointerId);
  }
  draw();
});
parts.screen.addEventListener("pointermove", (e) => {
  if (!parts.screen.hasPointerCapture(e.pointerId)) return;
  const to = place(e);
  const { anchor, cur } = pager.view;
  if (!anchor && to.l === cur.l && to.c === cur.c) return;
  reach(to);
  draw();
});

// The wheel is the page's until the visitor has clicked into the screen, and
// again at either end of the text.
let rolled = 0; // The part of a row the wheel has turned so far.
screen.addEventListener(
  "wheel",
  (e) => {
    if (document.activeElement !== screen) return;
    const v = pager.view;
    const last = Math.max(0, v.lines.length - ROWS);
    if (!e.deltaY || v.top === (e.deltaY < 0 ? 0 : last)) {
      rolled = 0;
      return;
    }
    e.preventDefault();
    // A trackpad sends many small turns, some of them backward as it settles.
    const row = parts.screen.getBoundingClientRect().height / ROWS;
    rolled += e.deltaY / [row, 1, 1 / ROWS][e.deltaMode];
    const by = Math.trunc(rolled);
    if (!by) return;
    rolled -= by;
    v.scrollTo(v.top + by);
    take();
    draw();
  },
  { passive: false },
);

for (const b of $$(".keys button", demo)) {
  b.addEventListener("click", () => {
    if (b.dataset.key) return press(b.dataset.key);
    if (pager.prompt) press("Escape");
    while (pager.view !== pager.text) press("Escape");
    pager.lit = false;
    pager.parked = null;
    press(b.dataset.find);
    for (const c of b.dataset.query) press(c);
    press("Enter");
  });
}

// Opens by selecting a commit's subject, then copying it, as the keys would. The page
// may not write the clipboard unasked, so the copy is only shown.
async function play() {
  const v = pager.text;
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const { message } = pager;
  const { anchor, cur } = v;
  playing = true;
  hero.classList.add("playing");
  v.cur = { ...anchor };
  v.anchor = null;
  pager.message = null;
  draw();
  await wait(900);
  while (playing && v.cur.c < cur.c) {
    v.move({ l: cur.l, c: v.cur.c + 1 }, true);
    draw();
    await wait(30);
  }
  if (playing) hero.classList.add("selected");
  await wait(900);
  if (playing) {
    pager.message = message;
    draw();
  }
  playing = false;
  hero.classList.remove("playing", "selected");
}
if (!still.matches && scrollY < 200) play();

// The rail marks the stop the page is at.

const stops = $$(".rail a").map((a) => [a, document.getElementById(a.hash.slice(1))]);
function mark() {
  const end = innerHeight + scrollY >= document.documentElement.scrollHeight - 4;
  const at = end
    ? stops.at(-1)
    : (stops.findLast(([, s]) => s.getBoundingClientRect().top <= innerHeight / 3) ?? stops[0]);
  for (const [a] of stops) {
    if (a === at[0]) a.setAttribute("aria-current", "location");
    else a.removeAttribute("aria-current");
  }
}
addEventListener("scroll", mark, { passive: true });
addEventListener("resize", mark);
mark();

// Recordings play when asked, and stop when asked again.

for (const b of $$("[data-gif]")) {
  const img = $("img", b);
  const poster = img.src;
  const label = b.getAttribute("aria-label");
  b.addEventListener("click", () => {
    const on = b.classList.toggle("on");
    img.src = on ? b.dataset.gif : poster;
    b.setAttribute("aria-label", on ? label.replace("Play", "Stop") : label);
  });
}

// Themes.

const shot = $("#theme-shot");
for (const r of $$(".themes input")) {
  r.addEventListener("change", () => {
    shot.src = `media/themes/${r.value}.png`;
    shot.alt = `vedi in ${r.dataset.name}, with a search, a selection and a mark`;
    $("#theme-line").textContent = r.value.startsWith("default-")
      ? "# no line needed: this is the default"
      : `theme ${r.value}`;
  });
}

import "./copy.js";
