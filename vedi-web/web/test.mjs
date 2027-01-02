// Runs the module `make web` wrote as the page would, without a page:
//   node vedi-web/web/test.mjs target/vedi-web site/src/log.txt

import assert from "node:assert/strict";
import { readdir, readFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const dir = resolve(process.argv[2]);
// What a site is given: each file the package names, and no other code.
const pkg = JSON.parse(await readFile(join(dir, "package.json"), "utf8"));
const named = Object.values(pkg.exports).map((p) => p.slice(2));
assert.deepEqual((await readdir(dir)).sort(), [...named, "LICENSE", "README.md", "package.json"].sort());
const { keyName, kept, fingers } = await import(pathToFileURL(join(dir, "pager.js")));
const { load } = await import(pathToFileURL(join(dir, "vedi.js")));

const v = await load(await readFile(join(dir, "vedi_web.wasm")));
const log = await readFile(process.argv[3], "utf8");
const lines = log.split("\n");
// Goes on until vedi has nothing under way, as the page's timers would.
const settle = () => {
  for (let n = 0; v.pump() === 0; n++) assert.ok(n < 1e6, "never settles");
};
const keys = (...names) => {
  for (const k of names) v.key(k);
  settle();
};
const sized = (cols, rows) => {
  const got = v.rows();
  assert.equal(got.length, rows);
  for (const r of got) assert.equal([...r].length, cols, r);
  return got;
};

v.open(log, "theme vedi\n", 72, 12, "log.txt");
let rows = sized(72, 12);
assert.match(rows.at(-1), /^log\.txt /);
// The last column is the scrollbar's.
assert.equal(rows[0].slice(0, -1).trimEnd(), lines[0]);
assert.equal(v.html().split("\n").length - 1, 12);
assert.equal(v.copied(), null);

keys("Shift+Right", "Shift+Right", "Shift+Right", "y");
const first = v.copied();
assert.equal(first.text, lines[0].slice(0, 3));
assert.equal(v.copied(), null);
// vedi says how the copy went once the page has tried it.
assert.doesNotMatch(v.rows().at(-1), /copied/);
first.done(true);
assert.match(v.rows().at(-1), /copied 3 chars/);
keys("y");
const second = v.copied();
keys("Shift+Right", "y");
const third = v.copied();
// The second copy's write ends after the third began: its result is not said.
second.done(true);
assert.doesNotMatch(v.rows().at(-1), /copied/);
third.done(false);
assert.match(v.rows().at(-1), /copy failed: the browser refused/);
keys("Escape");

// A drag selects to where it ends; with Alt, the block between.
const drag = (alt, from = [0, 0], to = [2, 1]) => {
  v.mouse(0, ...from);
  v.mouse(2, ...to, { alt });
  v.mouse(1, ...to, { alt });
  keys("y");
  const got = v.copied().text;
  keys("Escape");
  return got;
};
assert.equal(drag(false), lines[0] + "\n" + lines[1].slice(0, 3));
assert.equal(drag(true), lines[0].slice(0, 3) + "\n" + lines[1].slice(0, 3));
// A drag past the left edge ends at the line's start.
assert.equal(drag(false, [4, 0], [-1, 0]), lines[0].slice(0, 5));

// A scroll by rows moves a row for each, and back.
const top = () => v.rows()[0].slice(0, -1).trimEnd();
v.mouse(5, 0, 0, { dy: 2 });
assert.equal(top(), lines[2]);
v.mouse(5, 0, 0, { dy: -2 });
assert.equal(top(), lines[0]);

// A hint labels each line with text; its label goes there.
const texted = lines.flatMap((l, i) => (l.trim() ? [i + 1] : []));
keys("s", "3");
assert.match(v.rows().at(-1), new RegExp(`\\bline ${texted[2]}/`));
keys("g");

const found = log.match(/fix/gi).length;
keys("/", "f", "i", "x", "Enter");
assert.match(sized(72, 12).at(-1), new RegExp(`\\b1/${found}\\b`));

// A regex search is made with no thread to give it to. The cursor's line is the first match.
keys("/", "Alt+r", ..."^commit", "Enter");
const commits = lines.flatMap((l, i) => (l.startsWith("commit") ? [i] : []));
// The search goes on from the first fix, to the commit under it.
const next = commits.findIndex((i) => i > lines.findIndex((l) => /fix/i.test(l))) + 1;
assert.match(sized(72, 12).at(-1), new RegExp(`\\b${next}/${commits.length}\\b`));
keys("/", "Alt+r", ..."fix", "Enter");

// `&` starts with the search pattern.
keys("&", "Enter");
assert.equal(sized(72, 12)[0].slice(0, -1).trimEnd(), lines.find((l) => /fix/i.test(l)));

v.resize(40, 6);
settle();
sized(40, 6);
const cells = v.cells();
assert.equal(cells.length, 6);
for (const row of cells) {
  assert.equal(row.length, 40);
  for (const cell of row) assert.equal(cell.length, 5);
}
assert.equal(v.key("q"), true);

const count = 300000;
v.open(Array.from({ length: count }, (_, i) => `\x1b[3${(i % 7) + 1}mline ${i}\x1b[0m`).join("\n"), "", 100, 40);
keys("G");
rows = sized(100, 40);
assert.match(rows.at(-1), new RegExp(`\\b${count}/${count}\\b`));
assert.ok(rows.some((r) => r.trimEnd().startsWith(`line ${count - 1}`)), rows.at(-2));

// Unwrapped, a scroll by columns moves a column for each.
v.open("0123456789".repeat(6) + "\n", "", 40, 6);
keys("w");
v.mouse(5, 0, 0, { dx: 3 });
assert.match(v.rows()[0], /^3456789012/);
v.mouse(5, 0, 0, { dx: -3 });
assert.match(v.rows()[0], /^0123456789/);

// A list of texts opens as files do: each has the screen, and the index lists them.
v.open([{ name: "a.md", text: "one\n" }, { name: "b.md", text: "two\n" }], "", 40, 6);
rows = sized(40, 6);
assert.equal(rows[0].trimEnd(), "one");
assert.match(rows.at(-1), /^a\.md 1\/2 /);
keys(".");
rows = sized(40, 6);
assert.equal(rows[0].trimEnd(), "two");
assert.match(rows.at(-1), /^b\.md 2\/2 /);
keys("i");
rows = sized(40, 6);
assert.equal(rows[1].trimEnd(), "b.md");
assert.match(rows.at(-1), /^index /);

// A browser's key event, and the key and text vedi is given.
for (const [event, want] of [
  [{ key: "2", code: "Digit2" }, ["2", ""]],
  [{ key: "G", code: "KeyG", shiftKey: true }, ["G", ""]],
  [{ key: "ArrowDown", code: "ArrowDown", shiftKey: true }, ["Shift+Down", ""]],
  [{ key: "c", code: "KeyC", ctrlKey: true }, ["Ctrl+c", ""]],
  [{ key: "r", code: "KeyR", altKey: true }, ["Alt+r", ""]],
  // Option on a Mac types another character.
  [{ key: "®", code: "KeyR", altKey: true }, ["Alt+r", "®"]],
  [{ key: "‰", code: "KeyR", altKey: true, shiftKey: true }, ["Alt+Shift+r", "‰"]],
  [{ key: "Shift", code: "ShiftLeft", shiftKey: true }, null],
]) {
  assert.deepEqual(keyName(event), want);
}

// The browser keeps its paste and its zoom; Ctrl+v is vedi's page down.
for (const [event, want] of [
  [{ key: "v", metaKey: true }, true],
  [{ key: "V", ctrlKey: true, shiftKey: true }, true],
  [{ key: "v", ctrlKey: true }, false],
  [{ key: "=", ctrlKey: true }, true],
  [{ key: "0", metaKey: true }, true],
  [{ key: "c", metaKey: true }, false],
  [{ key: "0" }, false],
]) {
  assert.equal(kept(event), want, JSON.stringify(event));
}

// A finger, without a browser: a screen of 10px cells that records what
// fingers() asks of vedi and of the page.
globalThis.requestAnimationFrame ??= (f) => setTimeout(() => f(performance.now()), 16);
globalThis.cancelAnimationFrame ??= clearTimeout;
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
function touched({ takes = () => true, ended = [0, 0], glides = true } = {}) {
  const screen = Object.assign(new EventTarget(), { contains: () => true, focused: 0, focus() { this.focused++; } });
  const got = { across: 0, down: 0, mouse: [], taps: [], screen };
  const touch = fingers(screen, (target, type, f) => target.addEventListener(type, f), {
    cell: (t) => [Math.floor(t.clientX / 10), Math.floor(t.clientY / 10)],
    cellPx: () => [10, 10],
    takes,
    scroll: (at, axis, by) => { got[axis ? "down" : "across"] += by; },
    mouse: (kind, at) => got.mouse.push([kind, ...at]),
    tap: (at) => got.taps.push(at),
    ended: () => ended,
    glides: () => glides,
  });
  // Sends a touch event; true when the page was refused the move.
  const send = (type, x, y, { id = 1, down = type === "touchend" ? 0 : 1 } = {}) => {
    const at = { identifier: id, clientX: x, clientY: y };
    const e = Object.assign(new Event(type, { cancelable: true }), { changedTouches: [at], touches: Array(down).fill(at) });
    screen.dispatchEvent(e);
    return e.defaultPrevented;
  };
  return { got, send, touch };
}

// A swipe up the screen scrolls down a row for each row it crosses, and its
// first move is taken from the page, however short.
{
  const { got, send, touch } = touched();
  send("touchstart", 50, 100);
  assert.equal(send("touchmove", 50, 99), true);
  for (const y of [90, 80, 70]) assert.equal(send("touchmove", 50, y), true);
  assert.equal(got.down, 3);
  assert.equal(got.across, 0);
  // The finger stops before it lifts: nothing glides, and it was no tap.
  await wait(100);
  send("touchend", 50, 70);
  await wait(50);
  assert.equal(got.down, 3);
  assert.deepEqual(got.taps, []);
  touch.forget();
}

// A flick glides on after the finger, until a key settles it.
{
  const { got, send, touch } = touched();
  send("touchstart", 50, 200);
  for (const y of [180, 160, 140, 120]) {
    await wait(8);
    send("touchmove", 50, y);
  }
  send("touchend", 50, 120);
  const lifted = got.down;
  await wait(100);
  assert.ok(got.down > lifted, "no glide");
  touch.settle();
  const settled = got.down;
  await wait(100);
  assert.equal(got.down, settled);
}

// Where the page asks for less motion, a flick ends with the finger.
{
  const { got, send, touch } = touched({ glides: false });
  send("touchstart", 50, 200);
  for (const y of [180, 160, 140, 120]) {
    await wait(8);
    send("touchmove", 50, y);
  }
  send("touchend", 50, 120);
  const lifted = got.down;
  await wait(100);
  assert.equal(got.down, lifted);
  touch.forget();
}

// A tap is a click and gives vedi the focus, though the finger shook.
{
  const { got, send, touch } = touched();
  send("touchstart", 55, 25);
  send("touchmove", 57, 26);
  send("touchend", 57, 26);
  assert.deepEqual(got.taps, [[5, 2]]);
  assert.equal(got.screen.focused, 1);
  touch.forget();
}

// The page's swipe is left to it from the first move, and its lift is no tap.
{
  const { got, send, touch } = touched({ takes: () => false });
  send("touchstart", 50, 100);
  assert.equal(send("touchmove", 50, 99), false);
  assert.equal(send("touchmove", 50, 20), false);
  send("touchend", 50, 20);
  assert.equal(got.down, 0);
  assert.deepEqual(got.taps, []);
  touch.forget();
}

// A second finger makes it a pinch: no scroll, and no tap as the fingers lift.
{
  const { got, send, touch } = touched();
  send("touchstart", 50, 100);
  send("touchstart", 80, 100, { id: 2, down: 2 });
  send("touchend", 80, 100, { id: 2, down: 1 });
  send("touchend", 50, 100);
  assert.deepEqual(got.taps, []);
  assert.deepEqual(got.mouse, []);
  touch.forget();
}

// A swipe that sets off the wrong way at the text's end turns back and scrolls.
{
  const { got, send, touch } = touched({ ended: [0, 1] });
  send("touchstart", 50, 100);
  send("touchmove", 50, 99);
  send("touchmove", 50, 150);
  assert.equal(got.down, -5);
  touch.forget();
}

// Across only once the finger has strayed 24px, and then by all it has gone.
{
  const { got, send, touch } = touched();
  send("touchstart", 100, 100);
  send("touchmove", 80, 100);
  assert.equal(got.across, 0);
  send("touchmove", 70, 100);
  assert.equal(got.across, 3);
  send("touchmove", 50, 100);
  assert.equal(got.across, 5);
  touch.forget();
}

// A finger held still presses; it then drags, and its lift releases.
{
  const { got, send, touch } = touched();
  send("touchstart", 15, 15);
  await wait(500);
  assert.deepEqual(got.mouse, [[0, 1, 1]]);
  assert.equal(send("touchmove", 45, 35), true);
  send("touchend", 45, 35);
  assert.deepEqual(got.mouse, [[0, 1, 1], [2, 4, 3], [1, 4, 3]]);
  assert.equal(got.down, 0);
  assert.deepEqual(got.taps, []);
  touch.forget();
}

// The browser uses the native tutorial, alone or over an existing view.
v.tutorial("", 80, 24);
assert.match(v.rows()[0], /^1\. Select and copy/);
assert.match(v.rows()[9], /^Copy just the number 104\./);
assert.match(v.rows()[11], /^Practice on sample text/);
keys("Down");
assert.match(v.rows()[9], /^Copy all four job numbers\./);
keys("3", "/", ..."fail", "Enter", "n");
assert.match(v.rows().join("\n"), /Go back to job 205/);
keys("4");
assert.match(v.rows().join("\n"), /q for lessons/);
keys("N", "Esc");
assert.match(v.rows().join("\n"), /4  Next: Filter matching lines/);
keys("4", "&", ..."failed", "Enter", "Ctrl+a", "Ctrl+c");
const failures = v.copied();
assert.equal(failures.text, "105  test    failed\n107  deploy  failed\n");
failures.done(true);
keys("Esc", "Esc", "5");
assert.equal(v.html().match(/text-decoration: underline;">log<\/span>/g)?.length, 4);
keys("S", "Esc", "2", "S", "2", "2", "o");
assert.doesNotMatch(v.html(), /<a\b/);
assert.equal(v.link(), null);
assert.match(v.rows().join("\n"), /would open https:\/\/example\.com\/logs\/105/);
keys("Y");
const logAddress = v.copied();
assert.equal(logAddress.text, "https://example.com/logs/105");
assert.equal(v.link(), null);
logAddress.done(true);
assert.match(v.rows().join("\n"), /6  Next: Pin a header/);
keys("6");
assert.match(v.rows().join("\n"), /6\/8  Pin a header/);
keys("q");
assert.equal(v.key("q"), true);
v.open("one\ntwo\n", "", 80, 12);
keys("Down");
const beforeLesson = v.rows();
keys(":", ..."tutorial", "Enter", "7", "i");
assert.match(v.rows().join("\n"), /deploy\.log/);
keys("Esc", "q");
assert.equal(v.key("q"), false);
assert.deepEqual(v.rows(), beforeLesson);

// The docs open as vedi --docs opens them, a page to an input.
v.docs("", 80, 6);
rows = sized(80, 6);
assert.match(rows[0], /^vedi's docs /);
assert.match(rows.at(-1), /^hello\.md /);
// They are all there is: q quits.
assert.equal(v.key("q"), true);

// :docs opens them over the text, which q comes back to as it was left.
v.open("one\ntwo\nthree\n", "", 80, 6, "f");
keys("j");
keys(":", ..."docs", "Enter");
assert.match(sized(80, 6).at(-1), /^hello\.md /);
// There, :docs has nowhere to go.
keys(":", ..."docs", "Enter");
assert.match(v.rows().at(-1), /these are the docs/);
// A link within them goes to its page without the page's help, and one to
// the web is the page's to open, once.
keys(...Array(11).fill("Down"), "Home", ...Array(16).fill("Right"), "o");
assert.match(v.rows().at(-1), /^search\.md /);
assert.equal(v.link(), null);
keys("'", "'", ...Array(5).fill("Down"), "Home", ...Array(48).fill("Right"), "o");
assert.equal(v.link(), "https://vedi.dlh.dev");
assert.equal(v.link(), null);
// The screen resized over the docs is the text's too.
v.resize(40, 5);
settle();
assert.equal(v.key("q"), false);
rows = sized(40, 5);
assert.match(rows[0], /^one /);
assert.match(rows.at(-1), /^f  line 2\/3 /);
// A copy the page is still writing when the docs open is the text's to
// hear of: back there, it says how the copy went.
keys("Shift+Right", "y");
const under = v.copied();
keys(":", ..."docs", "Enter");
assert.equal(under.done(true), false);
assert.doesNotMatch(v.rows().at(-1), /copied/);
assert.equal(v.key("q"), false);
assert.match(v.rows().at(-1), /copied 1 char/);
keys("Escape");
// The exit key in the docs leaves the text too.
keys(":", ..."docs", "Enter");
assert.equal(v.key("Ctrl+q"), true);

console.log("ok");
