// Checks the demo page's pixels against vedi's own cells: a screenshot of
// each scene from headless Firefox, and for each cell what its edges must
// show. Catches a background or a block that does not fill its cell.
//
//   node vedi-web/web/check.mjs target/vedi-web

import { execFile } from "node:child_process";
import { createServer } from "node:http";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { inflateSync } from "node:zlib";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "../..");
// The module as `make web` wrote it: what a site would serve.
const built = resolve(process.argv[2]);
const { load } = await import(pathToFileURL(join(built, "vedi.js")));
const [COLS, ROWS] = [90, 24];
// Font and row heights in pixels: a cell is a different fraction of a pixel wide at each.
const SIZES = [[20, 27], [17, 23], [13, 18]];
const PAGE = { fg: "#eaf4e6", bg: "#10261e", around: "#0a1913" };

const SCENES = [
  { name: "first frame", keys: [] },
  { name: "selection", keys: ["j", "j", "j", ..."Shift+Down ".repeat(6).trim().split(" ")] },
  { name: "search", keys: ["/", "f", "i", "x", "Enter"] },
  { name: "menu", keys: ["Tab"] },
  { name: "line numbers", keys: [..."::set line_numbers".split("").slice(1).map((c) => (c === " " ? "Space" : c)), "Enter"] },
];

// The page's files, and the two requests the page times the screenshot by.
const FILES = {
  "/demo.html": join(here, "demo.html"),
  "/vedi.js": join(built, "vedi.js"),
  "/pager.js": join(built, "pager.js"),
  "/vedi.css": join(built, "vedi.css"),
  "/vedi_web.wasm": join(built, "vedi_web.wasm"),
  "/log.txt": join(root, "site/src/log.txt"),
};
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".woff2": "font/woff2", ".txt": "text/plain" };
let held = [];
const server = createServer(async (req, res) => {
  const path = new URL(req.url, "http://x").pathname;
  if (path === "/drawn") return held.push(res);
  if (path === "/draw") {
    for (const r of held.splice(0)) r.writeHead(204).end();
    return res.writeHead(204).end();
  }
  const file = FILES[path] ?? (/^\/fonts\/[\w-]+\.woff2$/.test(path) ? join(root, "site/src", path) : null);
  try {
    res.writeHead(200, { "content-type": TYPES[extname(path)] }).end(await readFile(file));
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));
const base = "http://127.0.0.1:" + server.address().port;

// A PNG's pixels: 8 bits a channel, not interlaced, which is what Firefox writes.
function decode(png) {
  let at = 8, w, h, channels;
  const data = [];
  while (at < png.length) {
    const len = png.readUInt32BE(at), type = png.toString("latin1", at + 4, at + 8);
    const body = png.subarray(at + 8, at + 8 + len);
    if (type === "IHDR") {
      [w, h] = [body.readUInt32BE(0), body.readUInt32BE(4)];
      channels = { 2: 3, 6: 4 }[body[9]];
      if (body[8] !== 8 || !channels || body[12]) throw new Error("a PNG this cannot read");
    }
    if (type === "IDAT") data.push(body);
    at += 12 + len;
  }
  const raw = inflateSync(Buffer.concat(data));
  const stride = w * channels, px = Buffer.alloc(h * stride);
  for (let y = 0; y < h; y++) {
    const filter = raw[y * (stride + 1)];
    for (let i = 0; i < stride; i++) {
      const a = i >= channels ? px[y * stride + i - channels] : 0;
      const b = y ? px[(y - 1) * stride + i] : 0;
      const c = y && i >= channels ? px[(y - 1) * stride + i - channels] : 0;
      const p = a + b - c, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c);
      const pred = [0, a, b, (a + b) >> 1, pa <= pb && pa <= pc ? a : pb <= pc ? b : c][filter];
      px[y * stride + i] = (raw[y * (stride + 1) + 1 + i] + pred) & 255;
    }
  }
  return { w, h, at: (x, y) => [0, 1, 2].map((i) => px[y * stride + x * channels + i]) };
}

const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const same = (a, b) => a.every((v, i) => Math.abs(v - b[i]) <= 3);
const hex = (c) => "#" + c.map((v) => v.toString(16).padStart(2, "0")).join("");

function shoot(url, profile, out) {
  return new Promise((done, fail) =>
    execFile("firefox", ["--headless", "--no-remote", "--profile", profile, "--window-size", "1300,700", "--screenshot", out, url],
      { timeout: 60000 }, (err) => (err ? fail(err) : done())));
}

// What the pixel row dy of a cell shows at fx of its width: its ink or its
// ground, or null where a font's glyph may be.
const TOP = 0, MID = 1, BOTTOM = 2;
function shows(text, where, fx) {
  if (text === "█") return "fg";
  if (text === "▌") return fx < 0.5 ? "fg" : "bg";
  if (text === "▛") return where === BOTTOM ? (fx < 0.5 ? "fg" : "bg") : "fg";
  if (text === "━") return where === MID ? "fg" : "bg";
  if (text === "│" || text === "┃") return Math.abs(fx - 0.5) < 0.04 ? "fg" : where === MID ? null : "bg";
  return where === MID ? null : "bg";
}

async function checkScene(v, scene, [font, rowPx], profile, dir) {
  const log = await readFile(FILES["/log.txt"], "utf8");
  v.open(log, "theme vedi\n", COLS, ROWS, "log.txt");
  for (const k of scene.keys) {
    v.key(k);
    for (let n = 0; v.pump() === 0 && n < 1e5; n++);
  }
  const cells = v.cells();
  const out = join(dir, scene.name.replace(/ /g, "-") + "-" + font + "px.png");
  await shoot(base + "/demo.html?check=" + font + "," + rowPx + "&cols=" + COLS + "&rows=" + ROWS + "&keys=" + encodeURIComponent(scene.keys.join(",")), profile, out);
  const img = decode(await readFile(out));
  // The status line is drawn to the screen's right edge, where the page begins.
  const yStatus = (ROWS - 1) * rowPx + 2;
  let width = 0;
  while (width < img.w && !same(img.at(width, yStatus), rgb(PAGE.around))) width++;
  const cw = width / COLS;
  if (!width || width === img.w || img.h < ROWS * rowPx) throw new Error("the screen is not all in " + out);
  // A color is the page's own when empty, or when reverse names it.
  const named = { "var(--fg)": PAGE.fg, "var(--bg)": PAGE.bg };
  const want = (cell, which) => {
    const c = (which === "fg" ? cell[2] : cell[3]) || PAGE[which];
    return rgb(named[c] ?? c);
  };
  const bad = [];
  for (let r = 0; r < ROWS; r++) {
    // Each cell's first cell: a wide cluster's second has no text of its own.
    const owner = cells[r].map((c, i) => (c[1] === 0 && i ? i - 1 : i));
    for (const [where, y] of [[TOP, r * rowPx], [MID, r * rowPx + (rowPx >> 1)], [BOTTOM, (r + 1) * rowPx - 1]]) {
      for (let x = 0; x < width; x++) {
        // Near a cell's edge, either neighbor's: a cell is not a whole number of pixels wide.
        const cands = [];
        for (const dx of [-1, 0, 1]) {
          const fxAll = (x + 0.5 + dx * 0.75) / cw, i = Math.min(COLS - 1, Math.max(0, Math.floor(fxAll)));
          const cell = cells[r][owner[i]];
          const span = Math.max(1, cell[1]);
          const which = shows(cell[0], where, (fxAll - owner[i]) / span);
          if (which === null || (cell[4] && where !== TOP)) { cands.length = 0; cands.push(null); break; }
          cands.push(want(cell, which));
        }
        if (cands[0] === null) continue;
        const got = img.at(x, y);
        if (!cands.some((c) => same(c, got))) bad.push({ row: r, col: Math.floor(x / cw), where: ["top", "middle", "bottom"][where], want: hex(cands[1]), got: hex(got), text: cells[r][Math.floor(x / cw)][0] });
      }
    }
  }
  return { bad, out, cw };
}

const dir = await mkdtemp(join(tmpdir(), "vedi-check-"));
const profile = await mkdtemp(join(dir, "profile-"));
const v = await load(await readFile(FILES["/vedi_web.wasm"]));
let failed = 0;
for (const size of SIZES) {
  for (const scene of SCENES) {
    const { bad, out, cw } = await checkScene(v, scene, size, profile, dir);
    const edges = new Map(bad.map((b) => [b.row + "," + b.col + "," + b.where, b]));
    console.log((bad.length ? "FAIL " : "ok   ") + scene.name + " at " + size[0] + "px, cell " + cw.toFixed(2) + "px" + (bad.length ? ": " + bad.length + " pixels on " + edges.size + " cell edges, " + out : ""));
    for (const b of [...edges.values()].slice(0, 5)) console.log("       row " + b.row + " col " + b.col + " " + JSON.stringify(b.text) + " " + b.where + ": want " + b.want + ", got " + b.got);
    failed += bad.length ? 1 : 0;
  }
}
server.close();
server.closeAllConnections();
if (!failed) await rm(dir, { recursive: true });
process.exit(failed ? 1 : 0);
