// vedi on a page: draws its screen in an element, and gives it the keys,
// the mouse and the clipboard. It loads vedi.css and vedi_web.wasm from
// beside this file.

import { load } from "./vedi.js";

const NAMES = { ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right", PageUp: "PgUp", PageDown: "PgDn",
  Escape: "Esc", " ": "Space", Enter: "Enter", Tab: "Tab", Backspace: "Backspace", Delete: "Delete", Home: "Home", End: "End" };

// A key's name, and the text it typed when a modifier made that another
// character: Option+r on a Mac types ®, and is Alt+r by where the key is.
export function keyName(e) {
  const named = NAMES[e.key] ?? (/^F\d+$/.test(e.key) ? e.key : null);
  if (!named && [...e.key].length !== 1) return null;
  let mods = (e.ctrlKey ? "Ctrl+" : "") + (e.altKey ? "Alt+" : "") + (e.metaKey ? "Cmd+" : "");
  // A character already says its Shift.
  if (e.shiftKey && (named || mods)) mods += "Shift+";
  if (named || !mods) return [mods + (named ?? e.key), ""];
  const placed = /^Key[A-Z]$/.test(e.code) ? e.code[3] : /^Digit\d$/.test(e.code) ? e.code[5] : e.key;
  const key = (/^[ -~]$/.test(e.key) ? e.key : placed).toLowerCase();
  return [mods + key, e.key.toLowerCase() === key ? "" : e.key];
}

// A key the browser keeps: its zoom, and its paste, which comes back as a
// paste event. Ctrl+v alone is vedi's.
export function kept(e) {
  if (!e.ctrlKey && !e.metaKey) return false;
  return /^[-+=0]$/.test(e.key) || (e.key.toLowerCase() === "v" && Boolean(e.metaKey || e.shiftKey));
}

// The stylesheet, once for the page: the cells are measured as it lays them.
let styled;
const style = () => (styled ??= new Promise((done, fail) => {
  const link = Object.assign(document.createElement("link"), { rel: "stylesheet", href: new URL("./vedi.css", import.meta.url) });
  link.addEventListener("load", done);
  link.addEventListener("error", () => {
    link.remove();
    styled = undefined;
    fail(new Error("vedi: no stylesheet at " + link.href));
  });
  document.head.append(link);
}));

async function fetched(url) {
  const r = await fetch(url);
  if (!r.ok) throw new Error("vedi: " + r.status + " for " + r.url);
  return r.arrayBuffer();
}

// Opens text in screen, a <pre>; the status line calls it name, or with
// none takes it for stdin. text may be a list of { name, text }, opened one
// after another as files are. config is a vedi.conf's text; wasm, where
// vedi_web.wasm is if not beside this file, or its bytes. With no cols, the
// screen is as many cells as fit the element holding it and the window,
// less `below` pixels under it, a number or a function for one. copy
// writes the clipboard. quit is called when vedi quits; without one, the
// text opens afresh.
export async function mount(screen, { text, name = "", config = "", cols, rows = 24, maxCols = 100, maxRows = 30, below = 0, quit,
  copy = (s) => navigator.clipboard.writeText(s),
  wasm = new URL("./vedi_web.wasm", import.meta.url) }) {
  let v;
  try {
    const bytes = typeof wasm === "string" || wasm instanceof URL ? await fetched(wasm) : wasm;
    // The cells are measured in the page's font.
    [v] = await Promise.all([load(bytes), style(), document.fonts.ready]);
  } catch (e) {
    screen.textContent = String(e.message ?? e);
    throw e;
  }
  const off = new AbortController();
  const on = (target, type, f, opts) => target.addEventListener(type, f, { ...opts, signal: off.signal });
  screen.classList.add("vedi");
  // Takes a phone's keyboard: only a text field brings it up.
  const keys = Object.assign(document.createElement("textarea"), { className: "vedi-keys", autocomplete: "off", spellcheck: false });
  for (const [k, value] of [["autocapitalize", "off"], ["autocorrect", "off"], ["aria-label", "Keys for vedi. Esc, then Tab, leaves."]]) keys.setAttribute(k, value);
  screen.after(keys);
  // With a mouse the keys go to the text field: an extension that takes keys
  // for its own shortcuts, as Vimium takes digits, leaves a field's alone.
  // A touch on the screen must not bring a phone's keyboard up.
  const fine = matchMedia("(pointer: fine)").matches;
  // One of the two is in the page's Tab order, or Shift+Tab would land on the other.
  screen.tabIndex = fine ? -1 : 0;
  keys.tabIndex = fine ? 0 : -1;
  if (fine) on(screen, "focus", () => keys.focus({ preventScroll: true }));

  const holder = screen.parentElement;
  // As many cells as fit the holder and the window, and what a phone's keyboard leaves of it.
  function fit() {
    if (cols) return [cols, rows];
    const probe = Object.assign(document.createElement("span"), { textContent: "0".repeat(100) });
    screen.append(probe);
    const { width, height } = probe.getBoundingClientRect();
    probe.remove();
    const pad = getComputedStyle(holder);
    const wide = holder.clientWidth - parseFloat(pad.paddingLeft) - parseFloat(pad.paddingRight);
    const under = typeof below === "function" ? below() : below;
    const tall = (window.visualViewport?.height ?? innerHeight) - Math.max(0, screen.getBoundingClientRect().top) - under;
    const within = (n, lo, hi) => Math.max(lo, Math.min(hi, Math.floor(n)));
    return [within(wide / (width / 100), 20, maxCols), within(tall / height, 6, maxRows)];
  }
  let [COLS, ROWS] = fit();
  v.open(text, config, COLS, ROWS, name);

  let timer;
  // The part of a row the wheel has turned, and the way the text has no more to scroll.
  let rolled = 0;
  let ended = 0;
  let wheeling = false;
  function after() {
    // A quit handler may have taken vedi off the page.
    if (off.signal.aborted) return;
    screen.innerHTML = v.html();
    const copied = v.copied();
    // vedi says the copy went once the browser has taken it: a page not on
    // https, or one without the focus, is refused.
    if (copied != null) {
      const wrote = (ok) => { if (!off.signal.aborted) done(copied.done(ok)); };
      Promise.resolve().then(() => copy(copied.text)).then(() => wrote(true), () => wrote(false));
    }
    clearTimeout(timer);
    const wait = v.pump();
    // 0: a search or a count is under way; it goes on between the keys.
    if (wait === 0) timer = setTimeout(after);
    else if (wait > 0) timer = setTimeout(() => { v.tick(); after(); }, wait);
  }
  const reopen = () => v.open(text, config, COLS, ROWS, name);
  // Draws what an event left, after telling the page if it was vedi's last.
  function done(quitting) {
    if (quitting) (quit ?? reopen)();
    ended = 0;
    if (!wheeling) rolled = 0;
    after();
  }
  const press = (k, typed = "") => done(v.key(k, typed));

  // Tab is vedi's, so Esc then Tab is the way out by keyboard.
  let leaving = false;
  function down(e) {
    // Shift, on the way to Shift+Tab, is not a key between the two.
    if (["Shift", "Control", "Alt", "Meta"].includes(e.key)) return;
    const out = leaving && e.key === "Tab";
    leaving = e.key === "Escape";
    if (out || kept(e)) return;
    const k = keyName(e);
    // A phone's keyboard may not name its key here: beforeinput has what it typed.
    if (!k) return;
    e.preventDefault();
    press(...k);
  }
  on(screen, "keydown", down);
  on(keys, "keydown", down);
  // An extension with keys of its own, as Vimium, takes Esc in a text field
  // and drops the field's focus: no keydown comes. A field that lost the
  // focus to nothing, with no press of the pointer, lost it to that.
  let pressed = 0;
  on(document, "pointerdown", () => { pressed = performance.now(); }, { capture: true });
  on(keys, "blur", (e) => {
    if (e.relatedTarget || !document.hasFocus() || performance.now() - pressed < 300) return;
    keys.focus({ preventScroll: true });
    leaving = true;
    press("Esc");
  });
  on(keys, "beforeinput", (e) => {
    e.preventDefault();
    if (e.inputType === "insertText") for (const c of e.data ?? "") press(c === " " ? "Space" : c);
    else if (e.inputType === "insertLineBreak" || e.inputType === "insertParagraph") press("Enter");
    else if (e.inputType === "deleteContentBackward") press("Backspace");
  });
  const paste = (e) => { e.preventDefault(); done(v.paste(e.clipboardData.getData("text"))); };
  on(screen, "paste", paste);
  on(keys, "paste", paste);

  function refit() {
    const [c, r] = fit();
    if (c === COLS && r === ROWS) return;
    [COLS, ROWS] = [c, r];
    v.resize(c, r);
    done(false);
  }
  const watch = new ResizeObserver(refit);
  watch.observe(holder);
  on(window, "resize", refit);
  if (window.visualViewport) on(window.visualViewport, "resize", refit);

  // A drag past the screen's edge is at the edge.
  const cell = (e) => {
    const box = screen.getBoundingClientRect();
    const at = (px, size, n) => Math.max(0, Math.min(n - 1, Math.floor((px * n) / size)));
    return [at(e.clientX - box.left, box.width, COLS), at(e.clientY - box.top, box.height, ROWS)];
  };
  const mods = (e) => ({ shift: e.shiftKey, alt: e.altKey });
  let held = false;
  // The right button opens vedi's menu, not the browser's.
  on(screen, "contextmenu", (e) => e.preventDefault());
  // A link opens with Ctrl or Cmd held, as in a terminal: a plain click is vedi's.
  const opens = (e) => (e.ctrlKey || e.metaKey) && e.target.closest?.("a");
  on(screen, "click", (e) => { if (!opens(e)) e.preventDefault(); });
  on(screen, "pointerdown", (e) => {
    if (opens(e)) return;
    if (e.button === 2) {
      done(v.mouse(4, ...cell(e)));
      return;
    }
    if (e.button) return;
    held = true;
    screen.setPointerCapture(e.pointerId);
    done(v.mouse(0, ...cell(e), mods(e)));
  });
  // Alt held as the pointer moves makes the selection a block.
  on(screen, "pointermove", (e) => { if (held) done(v.mouse(2, ...cell(e), mods(e))); });
  const up = (e) => { if (held) { held = false; done(v.mouse(1, ...cell(e), mods(e))); } };
  on(screen, "pointerup", up);
  // A touch that became the page's scroll.
  on(screen, "pointercancel", up);
  // The wheel is the page's until vedi has the keys, and again where the
  // text has no more to scroll: a pager on a page must not hold the page.
  on(screen, "wheel", (e) => {
    const way = Math.sign(e.deltaY);
    // With Ctrl or Cmd, and from a pinch, it is the browser's zoom.
    if (e.ctrlKey || e.metaKey || ![screen, keys].includes(document.activeElement) || !way || ended === way) return;
    e.preventDefault();
    // As far as the wheel turned: a trackpad sends many small turns, a
    // mouse's wheel a few large ones.
    const row = screen.getBoundingClientRect().height / ROWS;
    rolled += e.deltaY / [row, 1, 1 / ROWS][e.deltaMode];
    const by = Math.trunc(rolled);
    if (!by) return;
    rolled -= by;
    const was = v.html();
    const quitting = v.mouse(3, ...cell(e), { dy: by });
    wheeling = true;
    done(quitting);
    wheeling = false;
    if (!quitting && v.html() === was) ended = way;
  }, { passive: false });

  after();
  return {
    // A key by name, as a button on the page would press it.
    key: press,
    // Gives vedi the keys, and brings a phone's keyboard up.
    keyboard: () => keys.focus(),
    // A screen of this size, which then no longer fits itself.
    resize(c, r) {
      [cols, rows] = [c, r];
      refit();
    },
    // Another text in the same screen.
    open(next, called = name) {
      [text, name] = [next, called];
      reopen();
      done(false);
    },
    // Takes vedi off the page: its listeners, its timers and its text field.
    destroy() {
      off.abort();
      watch.disconnect();
      clearTimeout(timer);
      keys.remove();
      screen.textContent = "";
    },
    // The calls under this, from vedi.js.
    vedi: v,
  };
}
