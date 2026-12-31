// Checks whose a swipe is, vedi's or the page's, on the demo page in
// headless Firefox: the page sends itself touches and the wheel, and says
// what scrolled. The events are made up, so this is vedi's part of a touch
// and not a phone's browser's.
//
//   node vedi-web/web/touch.mjs target/vedi-web

import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const built = resolve(process.argv[2]);
const [COLS, ROWS] = [40, 12];
// Each line is known by its start, and is wider than the screen.
const line = (n) => "line " + n + " " + "0123456789".repeat(8);
const TEXT = Array.from({ length: 200 }, (_, n) => line(n)).join("\n") + "\n";

// Runs on the page. Returns each case as [name, what went wrong or ""].
async function page(COLS, ROWS, lineSrc) {
  const line = eval(lineSrc);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const screen = document.getElementById("screen");
  while (document.getElementById("said").textContent !== "Loaded.") await sleep(20);
  const cases = [];
  const check = (name, ...wrong) => cases.push([name, wrong.filter(Boolean).join("; ")]);
  const top = () => screen.textContent.split("\n")[0];
  const starts = (text) => (top().startsWith(text) ? "" : "the first row is " + JSON.stringify(top().slice(0, 16)) + ", not " + JSON.stringify(text));
  const taken = (got, want) => (got === want ? "" : "vedi took " + got + " moves, not " + want);
  const key = (k) => (screen.contains(document.activeElement) || document.activeElement.className === "vedi-keys" ? document.activeElement : screen)
    .dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));
  const mine = () => document.activeElement === screen || document.activeElement.className === "vedi-keys";

  // A finger's event, at the element the touch began on; true when vedi took it from the page.
  let target;
  const touch = (type, x, y) => {
    if (type === "touchstart") target = document.elementFromPoint(x, y);
    const at = new Touch({ identifier: 1, target, clientX: x, clientY: y });
    const e = new TouchEvent(type, { bubbles: true, cancelable: true, touches: type === "touchend" ? [] : [at], changedTouches: [at] });
    target.dispatchEvent(e);
    return e.defaultPrevented;
  };
  const STEPS = 8;
  // A swipe by cells, from the screen's middle; how many of its moves vedi took.
  // It rests before it lifts, to glide nowhere, unless it is a flick.
  async function swipe(cols, rows, { flick = false } = {}) {
    const box = screen.getBoundingClientRect();
    const [x, y] = [box.left + box.width / 2, box.top + box.height / 2];
    const [dx, dy] = [(cols * box.width) / COLS, (rows * box.height) / ROWS];
    touch("touchstart", x, y);
    let took = 0;
    for (let i = 1; i <= STEPS; i++) {
      await sleep(flick ? 8 : 20);
      took += touch("touchmove", x + (dx * i) / STEPS, y + (dy * i) / STEPS);
    }
    if (!flick) await sleep(120);
    touch("touchend", x + dx, y + dy);
    return took;
  }
  async function tap() {
    const box = screen.getBoundingClientRect();
    const [x, y] = [box.left + box.width / 2, box.top + box.height / 2];
    touch("touchstart", x, y);
    await sleep(30);
    touch("touchend", x, y);
  }
  const wheel = (deltaX, deltaY) => {
    const box = screen.getBoundingClientRect();
    const e = new WheelEvent("wheel", { deltaX, deltaY, bubbles: true, cancelable: true, clientX: box.left + 5, clientY: box.top + 5 });
    screen.dispatchEvent(e);
    return e.defaultPrevented;
  };
  const tall = Object.assign(document.createElement("div"), { style: "height: 3000px" });
  const elsewhere = document.createElement("button");
  document.body.prepend(elsewhere);

  // A row a line, and lines to scroll sideways.
  key("w");
  const page = document.scrollingElement;
  check("the page as it loads has nowhere to scroll", page.scrollHeight - page.clientHeight > 1 && "it is taller than the window", starts(line(0).slice(0, 7)));

  // Up the screen is down the text. vedi scrolls whole cells and keeps the
  // rest for the next swipe, so each distance ends well off a whole one.
  check("a swipe on a page with nowhere to scroll is vedi's, without the focus", taken(await swipe(0, -5.5), STEPS), starts("line 5 "), mine() && "vedi has the focus");
  check("and scrolls back", taken(await swipe(0, 5.75), STEPS), starts("line 0 "));

  document.body.append(tall);
  check("a swipe on a page that scrolls is the page's", taken(await swipe(0, -5.5), 0), starts("line 0 "));

  document.body.style.overflow = "hidden";
  check("a swipe on a taller page set not to scroll is vedi's", taken(await swipe(0, -5.5), STEPS), starts("line 5 "));
  document.body.style.overflow = "";

  tall.remove();
  const panel = Object.assign(document.createElement("div"), { style: "height: 400px; overflow-y: auto" });
  screen.before(panel);
  panel.append(screen, Object.assign(document.createElement("div"), { style: "height: 2000px" }));
  check("a swipe in a panel that scrolls, on a page that does not, is the panel's", taken(await swipe(0, -5.5), 0), starts("line 5 "));
  panel.replaceWith(screen);
  document.body.append(tall);

  await tap();
  check("a tap gives vedi the focus", !mine() && "the focus is elsewhere");
  check("with the focus a swipe is vedi's, on a page that scrolls", taken(await swipe(0, -3.5), STEPS), starts("line 8 "));

  for (let i = 0; i < 5 && !top().startsWith("line 0 "); i++) await swipe(0, 10.5);
  check("at the text's top a swipe stays vedi's while the page is at its own", starts("line 0 "), taken(await swipe(0, 5.5), STEPS));
  scrollTo(0, 40);
  check("at the text's top a swipe is the page's once the page can scroll that way", taken(await swipe(0, 5.5), 0));
  scrollTo(0, 0);

  check("a swipe across scrolls sideways by all it went", taken(await swipe(-5.5, 0), STEPS), starts(line(0).slice(5, 15)));
  const col = screen.getBoundingClientRect().width / COLS;
  check("the wheel turned sideways scrolls back", !wheel(-5.75 * col, 0) && "vedi left the wheel to the page", starts("line 0 "));

  elsewhere.focus();
  check("without the focus the wheel is the page's", wheel(0, 100) && "vedi took the wheel", starts("line 0 "));

  await tap();
  await swipe(0, -6, { flick: true });
  const lifted = screen.textContent;
  await sleep(150);
  const glided = screen.textContent !== lifted;
  key("Escape");
  const pressed = screen.textContent;
  await sleep(300);
  check("a flick glides on, and a key ends the glide", !glided && "nothing glided", screen.textContent !== pressed && "it scrolled on after the key");
  return cases;
}

const FILES = Object.fromEntries(["vedi.js", "pager.js", "vedi.css", "vedi_web.wasm"].map((f) => ["/" + f, join(built, f)]));
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".txt": "text/plain" };
let report;
const reported = new Promise((done) => (report = done));
const server = createServer(async (req, res) => {
  const path = new URL(req.url, "http://x").pathname;
  if (path === "/report") {
    let body = "";
    for await (const chunk of req) body += chunk;
    res.writeHead(204).end();
    return report(JSON.parse(body));
  }
  try {
    const run = `<script type="module">
      let said;
      try { said = { cases: await (${page})(${COLS}, ${ROWS}, ${JSON.stringify(String(line))}) }; } catch (e) { said = { threw: String(e.stack ?? e) }; }
      fetch("/report", { method: "POST", body: JSON.stringify(said) });
    </script>`;
    const body = path === "/touch.txt" ? TEXT : path === "/demo.html" ? (await readFile(join(here, "demo.html"), "utf8")) + run : await readFile(FILES[path]);
    res.writeHead(200, { "content-type": TYPES[extname(path)] }).end(body);
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));

const profile = await mkdtemp(join(tmpdir(), "vedi-touch-"));
// A desktop Firefox has no TouchEvent to make until told it has a touch
// screen. A flick glides whatever the desktop's own setting for motion.
await writeFile(join(profile, "user.js"), 'user_pref("dom.w3c_touch_events.enabled", 1);\nuser_pref("ui.prefersReducedMotion", 0);\n');
const url = "http://127.0.0.1:" + server.address().port + "/demo.html?text=touch.txt&cols=" + COLS + "&rows=" + ROWS;
const firefox = spawn("firefox", ["--headless", "--no-remote", "--profile", profile, "--window-size", "500,800", url], { stdio: "ignore" });
// Gone, or never begun: it may be so before the page says anything.
const gone = new Promise((done) => firefox.once("exit", done).once("error", done));
const said = await Promise.race([
  reported,
  gone.then(() => ({ threw: "firefox quit before the page said anything" })),
  new Promise((done) => setTimeout(() => done({ threw: "the page said nothing in 60 seconds" }), 60000)),
]);
// Firefox writes to its profile until it is gone.
firefox.kill();
await gone;
server.close();
server.closeAllConnections();
await rm(profile, { recursive: true, force: true });

if (said.threw) console.log("FAIL " + said.threw);
for (const [name, wrong] of said.cases ?? []) console.log((wrong ? "FAIL " : "ok   ") + name + (wrong ? ": " + wrong : ""));
process.exit(said.threw || said.cases.some(([, wrong]) => wrong) ? 1 : 0);
