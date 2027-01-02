import { follow } from "./fold.js";
import { DEMOS } from "./demos.js";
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
// The word the Search and Filter buttons type: one the text on the screen has.
let query = "menu";
// Counts the demos started: a demo stops once another has its turn, or the visitor takes the keys.
let turn = 0;
// The opening shows a copy the page may not make unasked.
let staged = false;

// The visitor has the keys: the leaders point at the opening pose, so they go.
function take() {
  turn++;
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

// Copies as the key would, for show.
function yank(pager) {
  staged = true;
  pager.key(YANK);
  // The copy is asked for before this turn ends, if at all: a later one is the visitor's.
  Promise.resolve().then(() => Promise.resolve()).then(() => { staged = false; });
}

// Selects a commit's subject, then copies it, as the keys would.
async function play(pager, slowly) {
  const copy = () => yank(pager);
  if (!slowly) {
    pager.key(SELECT);
    return copy();
  }
  const mine = turn;
  const on = () => playing && turn === mine;
  playing = true;
  hero.classList.add("playing");
  await wait(900);
  const end = () => pager.vedi.rows()[TO.filter((k) => k === "j").length].trimEnd().length;
  for (let c = TO.filter((k) => k === "Right").length; on() && c < end(); c++) {
    pager.key("Shift+Right");
    await wait(30);
  }
  if (on()) hero.classList.add("selected");
  await wait(900);
  if (on()) copy();
  // A later turn has the screen, and its own classes.
  if (turn !== mine) return;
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
    $(".demos", demo).hidden = true;
  },
);
for (const type of ["keydown", "pointerdown"]) box.addEventListener(type, take, { capture: true });

for (const b of $$(".keys button", demo)) {
  b.addEventListener("click", async () => {
    const pager = await ready.catch(() => null);
    if (!pager) return;
    take();
    if (b.dataset.key) return pager.key(b.dataset.key);
    // Out of a prompt, a filter and a selection. Ctrl+u clears the prompt: & opens on the last search.
    for (const k of ["Esc", "Esc", "Esc", b.dataset.find, "Ctrl+u", ...query, "Enter"]) pager.key(k);
  });
}

// Demos: each opens a text in the screen and presses keys, as a visitor would.

const sample = (name) => fetch(new URL(`demo/${name}`, import.meta.url)).then((r) => (r.ok ? r.text() : Promise.reject(new Error(r.status))));
// What a demo opens, by its name in demos.js.
const TEXTS = {
  log: () => text,
  table: () => sample("sample-table.txt"),
  docs: () => sample("docs.json").then(JSON.parse),
};
// The status line names a lone file.
const NAMES = { table: "sample-table.txt" };
// What the Search and Filter buttons look for: a word the text shown has.
const QUERIES = { log: "menu", table: "worker-a", docs: "clipboard" };
// What a screen reader is told the screen shows.
const SHOWS = { log: "part of its own git log", table: "a table of a cluster's nodes", docs: "its own docs" };

const choices = $$(".demos button", demo);
// The screen fades in on a demo's text: two demos may open the same one.
function swap() {
  demo.classList.remove("swap");
  void demo.offsetWidth;
  demo.classList.add("swap");
}
async function show(which) {
  const pager = await ready.catch(() => null);
  if (!pager) return;
  const mine = ++turn;
  const chosen = DEMOS[which];
  playing = false;
  hero.classList.remove("playing", "selected");
  const opened = await Promise.resolve(TEXTS[chosen.opens]()).catch(() => null);
  if (turn !== mine) return;
  // The choice and its command stay the last demo's, as the screen does.
  if (opened == null) return (live.textContent = "The demo's text did not load.");
  for (const b of choices) b.setAttribute("aria-pressed", String(b.dataset.demo === which));
  $(".ran b", demo).textContent = chosen.ran;
  $(".says", demo).textContent = chosen.says;
  query = QUERIES[chosen.opens];
  screen.setAttribute("aria-label", `vedi, showing ${SHOWS[chosen.opens]}`);
  $(".ran span", demo).hidden = which !== "log";
  // The leaders point at the log's commit alone.
  hero.classList.toggle("taken", which !== "log");
  swap();
  pager.open(opened, NAMES[chosen.opens] ?? "");
  if (which === "log") {
    for (const k of TO) pager.key(k);
    return play(pager, !still.matches);
  }
  for (const k of chosen.set ?? []) pager.key(k);
  if (!still.matches) await wait(900);
  for (const [k, ms] of chosen.keys) {
    if (turn !== mine) return;
    if (k === YANK) yank(pager);
    else pager.key(k);
    if (ms && !still.matches) await wait(ms);
  }
}
for (const b of choices) b.addEventListener("click", () => show(b.dataset.demo));

// The rail marks the stop the page is at.

follow(() => innerHeight / 3);

import "./copy.js";
import "./scheme.js";
import "./run.js";
