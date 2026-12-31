import "./copy.js";
import "./scheme.js";
import "./run.js";
import { follow } from "./fold.js";

// Search over the docs pages, less the changelog. `/` opens it, as in vedi.

const input = document.querySelector("#q");
const results = document.querySelector("#results");
let index;
let at = -1;
let turn = 0; // Counts searches and dismissals: a search is stale once it moves.

const load = () => (index ??= fetch("search.json").then((r) => {
  if (!r.ok) throw new Error(r.statusText);
  return r.json();
}).catch((e) => {
  index = undefined;
  throw e;
}));

function mark(text, words) {
  const out = document.createDocumentFragment();
  const low = text.toLowerCase();
  let i = 0;
  while (i < text.length) {
    const hit = words
      .map((w) => [low.indexOf(w, i), w.length])
      .filter(([p]) => p >= 0)
      .sort((a, b) => a[0] - b[0] || b[1] - a[1])[0];
    if (!hit) break;
    out.append(text.slice(i, hit[0]));
    const m = document.createElement("mark");
    m.textContent = text.slice(hit[0], hit[0] + hit[1]);
    out.append(m);
    i = hit[0] + hit[1];
  }
  out.append(text.slice(i));
  return out;
}

function close() {
  turn++;
  results.hidden = true;
  input.setAttribute("aria-expanded", "false");
  input.removeAttribute("aria-activedescendant");
  at = -1;
}

function point(to) {
  const all = [...results.querySelectorAll("a")];
  if (results.hidden || !all.length) return;
  at = (to + all.length) % all.length;
  all.forEach((a, i) => a.setAttribute("aria-selected", i === at));
  all[at].scrollIntoView({ block: "nearest" });
  input.setAttribute("aria-activedescendant", all[at].id);
}

function say(text) {
  const p = document.createElement("p");
  p.textContent = text;
  results.replaceChildren(p);
}

async function search() {
  const words = input.value.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return close();
  const mine = ++turn;
  let sections;
  try {
    sections = await load();
  } catch {
    if (mine !== turn) return;
    results.hidden = false;
    return say("The search index did not load. Check the connection, then type again.");
  }
  if (mine !== turn) return;

  const found = sections
    .map((s) => {
      const title = s.title.toLowerCase();
      const body = s.lines.join("\n").toLowerCase();
      if (!words.every((w) => title.includes(w) || body.includes(w))) return null;
      // A section about the words says them often for its length.
      const phrase = words.join(" ");
      const often = ((body.split(phrase).length - 1) * phrase.length * 100) / (body.length + 400);
      const score = words.reduce(
        (n, w) => n + (title === w ? 20 : title.startsWith(w) ? 10 : title.includes(w) ? 6 : 0),
        Math.min(often, 8),
      );
      const line =
        s.lines.find((l) => l.toLowerCase().includes(phrase)) ??
        s.lines.find((l) => words.some((w) => l.toLowerCase().includes(w))) ?? s.lines[0] ?? "";
      return { s, score, line };
    })
    .filter(Boolean)
    .sort((a, b) => b.score - a.score)
    .slice(0, 12);

  results.hidden = false;
  input.setAttribute("aria-expanded", "true");
  if (!found.length) return say(`Nothing matches “${input.value.trim()}”. Try a key, a setting or one word.`);
  results.replaceChildren(
    ...found.map(({ s, line }, i) => {
      const a = document.createElement("a");
      a.href = s.url;
      a.id = `r${i}`;
      a.setAttribute("role", "option");
      a.tabIndex = -1;
      const b = document.createElement("b");
      b.append(mark(s.title, words));
      const page = document.createElement("span");
      page.textContent = s.page === s.title ? "" : s.page;
      const first = Math.min(...words.map((w) => line.toLowerCase().indexOf(w)).filter((n) => n >= 0), Infinity);
      const from = first > 60 && first < Infinity ? first - 40 : 0;
      const p = document.createElement("p");
      p.append(from ? "…" : "", mark(line.slice(from, from + 130), words));
      a.append(b, page, p);
      return a;
    }),
  );
  point(0);
}

input.addEventListener("input", search);
input.addEventListener("focus", () => {
  load().catch(() => {});
  if (input.value) search();
});
input.addEventListener("keydown", (e) => {
  if (e.key === "ArrowDown" || (e.ctrlKey && e.key === "n")) point(at + 1);
  else if (e.key === "ArrowUp" || (e.ctrlKey && e.key === "p")) point(at - 1);
  else if (e.key === "Enter") {
    if (!results.hidden) results.querySelectorAll("a")[Math.max(at, 0)]?.click();
  } else if (e.key === "Escape") {
    if (results.hidden) input.blur();
    close();
  } else return;
  e.preventDefault();
});
document.addEventListener("pointerdown", (e) => {
  if (!e.target.closest(".find")) close();
});
input.addEventListener("blur", close);
// A press on a result would blur the input, and close the results before the click.
results.addEventListener("mousedown", (e) => e.preventDefault());
results.addEventListener("click", (e) => {
  if (e.target.closest("a")) close();
});
addEventListener("keydown", (e) => {
  if (e.key !== "/" || e.ctrlKey || e.metaKey || e.altKey) return;
  if (e.target.closest("input, textarea, [contenteditable]")) return;
  e.preventDefault();
  input.focus();
  input.select();
});

// A link to a heading unfolds the section folded under it.
function unfold() {
  const at = location.hash && document.getElementById(decodeURIComponent(location.hash.slice(1)));
  const under = at?.nextElementSibling;
  if (under instanceof HTMLDetailsElement) under.open = true;
}
addEventListener("hashchange", unfold);
unfold();

// A mark's link unfolds the notes its note is folded in. The press does it, not
// the address: a page that opens at the note leaves them folded.
addEventListener("click", (e) => {
  const a = e.target.closest('a[href^="#"]');
  const fold = a && document.getElementById(decodeURIComponent(a.hash.slice(1)))?.closest("details");
  if (fold) fold.open = true;
});

// The contents mark the section being read.

// A heading jumped to rests as low as 140px, its scroll margin.
follow(() => 145);
