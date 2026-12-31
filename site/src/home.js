import { follow } from "./fold.js";
import { colored, COLS, CONFIG, ROWS, SELECT, TO, YANK } from "./pose.js";

const $ = (s, root = document) => root.querySelector(s);
const $$ = (s, root = document) => [...root.querySelectorAll(s)];
const still = matchMedia("(prefers-reduced-motion: reduce)");

// The pager: vedi itself, over the frame of it the build drew.

const demo = $(".demo");
const hero = $(".hero");
const box = $(".screen", demo);
const screen = $(".vedi", box);
const live = $(".live", demo);
const text = colored(demo.dataset.log);

// As many cells as fit the screen, its text set a hair larger or smaller so
// that they fill it: the scrollbar is the last of them, at the screen's edge.
function cells() {
  screen.style.fontSize = "";
  const cell = $(".cell", box).getBoundingClientRect().width / 50;
  const wide = box.clientWidth;
  const cols = Math.max(COLS, Math.round(wide / cell));
  screen.style.fontSize = (parseFloat(getComputedStyle(screen).fontSize) * (wide + 0.5)) / (cols * cell) + "px";
  return cols;
}

let playing = false;
// The opening shows a copy the page may not make unasked.
let staged = false;

// The visitor has the keys: the leaders point at the opening pose, so they go.
function take() {
  playing = false;
  hero.classList.add("taken");
}

async function start() {
  const [{ mount }, wasm] = await Promise.all([
    import("./vedi/pager.js"),
    fetch("vedi/vedi_web.wasm").then((r) => (r.ok ? r.arrayBuffer() : Promise.reject(new Error(r.status)))),
  ]);
  const pager = await mount(screen, {
    wasm,
    text,
    config: CONFIG,
    cols: cells(),
    rows: ROWS,
    // q gives the page its keys back, and vedi stays as it is. The focus goes
    // to the demo: vedi takes back a focus that went to nothing.
    quit: () => demo.focus({ preventScroll: true }),
    copy(s) {
      const shown = staged;
      staged = false;
      return shown ? Promise.resolve() : navigator.clipboard.writeText(s);
    },
  });
  $(".vedi-keys", box)?.setAttribute("aria-describedby", "demo-help");
  new ResizeObserver(() => pager.resize(cells(), ROWS)).observe(box);
  new MutationObserver(() => {
    const said = pager.vedi.rows().at(-1).trim().replace(/\s+/g, " ");
    if (live.textContent !== said) live.textContent = said;
  }).observe(screen, { childList: true });
  for (const k of TO) pager.key(k);
  return pager;
}

const wait = (ms) => new Promise((r) => setTimeout(r, ms));

// Selects a commit's subject, then copies it, as the keys would.
async function play(pager, slowly) {
  const copy = () => {
    staged = true;
    pager.key(YANK);
    // The copy is asked for before this turn ends, if at all: a later one is the visitor's.
    Promise.resolve().then(() => Promise.resolve()).then(() => { staged = false; });
  };
  if (!slowly) {
    pager.key(SELECT);
    return copy();
  }
  playing = true;
  hero.classList.add("playing");
  await wait(900);
  const end = () => pager.vedi.rows()[TO.filter((k) => k === "j").length].trimEnd().length;
  for (let c = TO.filter((k) => k === "Right").length; playing && c < end(); c++) {
    pager.key("Shift+Right");
    await wait(30);
  }
  if (playing) hero.classList.add("selected");
  await wait(900);
  if (playing) copy();
  playing = false;
  hero.classList.remove("playing", "selected");
}

const ready = start();
ready.then(
  (pager) => play(pager, !still.matches && scrollY < 200),
  // The frame the build drew stays.
  () => {
    $("#demo-help").textContent = "vedi did not load, so this is a picture of it. Reload the page to try it.";
    $(".keys", demo).hidden = true;
  },
);
for (const type of ["keydown", "pointerdown"]) box.addEventListener(type, take, { capture: true });

for (const b of $$(".keys button", demo)) {
  b.addEventListener("click", async () => {
    const pager = await ready.catch(() => null);
    if (!pager) return;
    take();
    if (b.dataset.key) return pager.key(b.dataset.key);
    // Out of a prompt, a filter and a selection.
    for (const k of ["Esc", "Esc", "Esc", b.dataset.find, ...b.dataset.query, "Enter"]) pager.key(k);
  });
}

// The rail marks the stop the page is at.

follow(() => innerHeight / 3);

// Recordings play when asked, and pause on the frame they are at when asked
// again.

for (const b of $$(".recording button")) {
  const video = $("video", b);
  const label = b.getAttribute("aria-label");
  b.addEventListener("click", () => (video.paused ? video.play() : video.pause()));
  // The button shows the video's state, which a browser may also change.
  const show = () => {
    b.classList.toggle("on", !video.paused);
    b.setAttribute("aria-label", video.paused ? label : label.replace("Play", "Pause"));
  };
  video.addEventListener("play", show);
  video.addEventListener("pause", show);
}

// Themes.

const shot = $("#theme-shot");
const themes = $$(".themes input");
const showTheme = (r) => {
  const src = `media/themes/${r.value}.png`;
  if (shot.getAttribute("src") !== src) shot.src = src;
  const preset = !r.value.startsWith("default-");
  const colors = preset ? `the ${r.dataset.name} theme` : `its default colors on a ${r.value.slice(8)} terminal`;
  shot.alt = `vedi in ${colors}, with a search, a selection and a mark`;
  $("#theme-line").textContent = preset ? `theme ${r.value}` : "# no line needed: this is the default";
};
// Until a theme is picked, the default shown is the one for the page's own colors.
const system = matchMedia("(prefers-color-scheme: dark)");
const root = document.documentElement;
let picked = false;
const suit = () => {
  if (picked) return;
  const scheme = root.dataset.scheme ?? (system.matches ? "dark" : "light");
  const r = themes.find((t) => t.value === `default-${scheme}`);
  r.checked = true;
  showTheme(r);
};
for (const r of themes) {
  r.addEventListener("change", () => {
    picked = true;
    showTheme(r);
  });
}
system.addEventListener("change", suit);
new MutationObserver(suit).observe(root, { attributeFilter: ["data-scheme"] });
// A reload starts over: the browser restores the radio that was checked, after this has run in some.
addEventListener("pageshow", suit);
suit();

import "./copy.js";
import "./scheme.js";
import "./run.js";
