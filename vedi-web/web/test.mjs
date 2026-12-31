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
const { keyName, kept } = await import(pathToFileURL(join(dir, "pager.js")));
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
assert.match(sized(72, 12).at(-1), new RegExp(`\\b2/${log.match(/^commit/gm).length}\\b`));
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

// A list of texts opens as files do: a row names each, and the index lists them.
v.open([{ name: "a.md", text: "one\n" }, { name: "b.md", text: "two\n" }], "", 40, 6);
rows = sized(40, 6);
assert.match(rows[0], /^━━ a\.md ━/);
assert.equal(rows[1].trimEnd(), "one");
assert.match(rows[2], /^━━ b\.md ━/);
assert.match(rows.at(-1), /^a\.md 1\/2 /);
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

console.log("ok");
