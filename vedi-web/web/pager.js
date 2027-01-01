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
// text opens afresh. With no text, tutorial takes precedence over docs.
// Practice links stay in vedi. For other URLs, o calls link.
export async function mount(screen, { text, docs = false, tutorial = false, name = "", config = "", cols, rows = 24, maxCols = 100, maxRows = 30, below = 0, quit,
  copy = (s) => navigator.clipboard.writeText(s),
  link = (url) => window.open(url, "_blank", "noopener,noreferrer"),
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
  const reopen = () => {
    if (text == null && tutorial) v.tutorial(config, COLS, ROWS);
    else if (text == null && docs) v.docs(config, COLS, ROWS);
    else v.open(text, config, COLS, ROWS, name);
  };
  reopen();

  let timer;
  // The part of a column and of a row that has turned, and the way the text
  // has no more to scroll, across and down: wrapped, it has nothing to the side.
  let turned = [0, 0];
  let ended = [0, 0];
  let scrolling = false;
  let touch;
  function after() {
    // A quit handler may have taken vedi off the page.
    if (off.signal.aborted) return;
    screen.innerHTML = v.html();
    // In the turn of the key that asked, so a browser takes it for the
    // reader's own and opens it.
    const url = v.link();
    if (url != null) link(url);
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
  // Draws what an event left, after telling the page if it was vedi's last.
  function done(quitting) {
    if (quitting) (quit ?? reopen)();
    // A key or a press ends a flick's glide, which would scroll on from where it went.
    if (!scrolling) {
      turned = [0, 0];
      ended = [0, 0];
      touch?.settle();
    }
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
    // A touch is read below: its swipe scrolls.
    if (e.button || e.pointerType === "touch") return;
    held = true;
    screen.setPointerCapture(e.pointerId);
    done(v.mouse(0, ...cell(e), mods(e)));
  });
  // Alt held as the pointer moves makes the selection a block.
  on(screen, "pointermove", (e) => { if (held) done(v.mouse(2, ...cell(e), mods(e))); });
  const up = (e) => { if (held) { held = false; done(v.mouse(1, ...cell(e), mods(e))); } };
  on(screen, "pointerup", up);
  on(screen, "pointercancel", up);
  const focused = () => [screen, keys].includes(document.activeElement);
  const cellPx = () => {
    const box = screen.getBoundingClientRect();
    return [box.width / COLS, box.height / ROWS];
  };
  // Scrolls at a cell by the whole of what has turned across, axis 0, or
  // down, 1: a finger's cells, or the wheel's ticks.
  function scroll(at, axis, by, kind = 5) {
    turned[axis] += by;
    const whole = Math.trunc(turned[axis]);
    if (!whole) return;
    turned[axis] -= whole;
    const was = v.html();
    const quitting = v.mouse(kind, ...at, axis ? { dy: whole } : { dx: whole });
    scrolling = true;
    done(quitting);
    scrolling = false;
    ended[axis] = !quitting && v.html() === was ? Math.sign(whole) : 0;
  }
  // The wheel is the page's until vedi has the keys, and again where the
  // text has no more to scroll: a pager on a page must not hold the page.
  on(screen, "wheel", (e) => {
    // With Ctrl or Cmd, and from a pinch, it is the browser's zoom.
    if (e.ctrlKey || e.metaKey || !focused()) return;
    // Sideways from a trackpad or a tilted wheel, or with Shift where the browser has not turned it itself.
    const across = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.shiftKey ? e.deltaY : 0;
    const way = Math.sign(across || e.deltaY);
    if (!way || ended[across ? 0 : 1] === way) return;
    e.preventDefault();
    // As far as the wheel turned: a trackpad sends many small turns, a
    // mouse's wheel a few large ones. A line is two columns across.
    const [col, row] = cellPx();
    if (across) scroll(cell(e), 0, across / [col, 1 / 2, 1 / COLS][e.deltaMode]);
    else scroll(cell(e), 1, e.deltaY / [row, 1, 1 / ROWS][e.deltaMode], 3);
  }, { passive: false });

  // A page with nowhere to scroll that way has no use for a swipe: the page
  // is the document, or a panel that scrolls and holds the screen.
  function pageScrolls(way) {
    const room = (el) => (way > 0 ? el.scrollTop + el.clientHeight < el.scrollHeight - 1 : el.scrollTop > 0);
    for (let el = screen.parentElement; el && el !== document.scrollingElement; el = el.parentElement) {
      if (/auto|scroll/.test(getComputedStyle(el).overflowY) && room(el)) return true;
    }
    // A page set not to scroll may still be taller than the window, by a phone's toolbar.
    const set = (el) => getComputedStyle(el).overflowY;
    const held = /hidden|clip/;
    if (held.test(set(document.documentElement)) || (set(document.documentElement) === "visible" && held.test(set(document.body)))) return false;
    return room(document.scrollingElement);
  }
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  touch = fingers(screen, on, {
    cell,
    cellPx,
    scroll,
    mouse: (kind, at) => done(v.mouse(kind, ...at)),
    tap: (at) => done(v.mouse(0, ...at) || v.mouse(1, ...at)),
    ended: () => ended,
    glides: () => !still.matches,
    // Whether a swipe that sets off by dx and dy is vedi's: it is the page's
    // as the wheel is, and vedi's where the page cannot scroll.
    takes(dx, dy) {
      // The text follows the finger: up the screen is down the text.
      const way = -Math.sign(dy);
      if (!focused() && (way ? pageScrolls(way) : pageScrolls(1) || pageScrolls(-1))) return false;
      return !(way && ended[1] === way && Math.abs(dy) >= Math.abs(dx) && pageScrolls(way));
    },
  });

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
      touch.forget();
      keys.remove();
      screen.textContent = "";
    },
    // The calls under this, from vedi.js.
    vedi: v,
  };
}

// A finger on the screen: its swipe scrolls and a flick glides on, its tap
// is a click, and held still it presses, to select as it then moves. `on`
// listens; `to` is what vedi and the page do: cell(touch) and cellPx(),
// takes(dx, dy) for whether a swipe is vedi's, scroll(at, axis, cells),
// mouse(kind, at), tap(at), ended() and glides(). Returns settle(), which
// ends a glide, and forget(), which also drops a finger still down.
export function fingers(screen, on, to) {
  // A finger that has gone this many pixels is no tap and no hold.
  const SLOP = 6;
  const HOLD = 450;
  // A swipe down the screen wanders this far to the side before it scrolls there.
  const STRAY = 24;
  // The most a glide starts at, in pixels a millisecond.
  const FAST = 5;
  let finger = null;
  // The glide, and its pixels a millisecond, for the flick that comes during it to add to.
  let glide;
  let going = [0, 0];
  const mine = (e) => finger && [...e.changedTouches].find((t) => t.identifier === finger.id);
  const settle = () => {
    cancelAnimationFrame(glide);
    going = [0, 0];
  };

  function moved(e) {
    const t = mine(e);
    if (!t) return;
    const [farX, farY] = [t.clientX - finger.clientX, t.clientY - finger.clientY];
    // The page's swipe too, or its lift would be a tap.
    if (!finger.far && Math.hypot(farX, farY) >= SLOP) {
      finger.far = true;
      clearTimeout(finger.hold);
    }
    if (finger.mode === "page") return;
    if (finger.mode === "select") {
      e.preventDefault();
      to.mouse(2, to.cell(t));
      return;
    }
    const [dx, dy] = [t.clientX - finger.x, t.clientY - finger.y];
    // Safari gives the swipe to the page unless its first move is taken, however short.
    if (!finger.mode) {
      finger.mode = e.cancelable && to.takes(dx, dy) ? "scroll" : "page";
      if (finger.mode === "page") return;
    }
    e.preventDefault();
    const now = performance.now();
    finger.trail.push([now, t.clientX, t.clientY]);
    while (now - finger.trail[0][0] > 100) finger.trail.shift();
    [finger.x, finger.y] = [t.clientX, t.clientY];
    const at = to.cell(t);
    const [col, row] = to.cellPx();
    to.scroll(at, 1, -dy / row);
    // Across only once the finger has left the line it began on, and then by all it has gone.
    if (finger.cols) to.scroll(at, 0, -dx / col);
    else if (Math.abs(farX) > Math.max(STRAY, Math.abs(farY))) {
      finger.cols = true;
      to.scroll(at, 0, -farX / col);
    }
  }
  // Slows as a phone's own scroll does.
  function coast(at, speed) {
    let last = performance.now();
    going = speed;
    const step = (now) => {
      const dt = now - last;
      last = now;
      const ended = to.ended();
      going = going.map((s, axis) => (ended[axis] ? 0 : s * Math.exp(-dt / 500)));
      if (Math.hypot(...going) < 0.02) return settle();
      const px = to.cellPx();
      glide = requestAnimationFrame(step);
      for (const axis of [0, 1]) to.scroll(at, axis, (going[axis] * dt) / px[axis]);
    };
    if (Math.hypot(...speed) > 0.15 && to.glides()) glide = requestAnimationFrame(step);
    else settle();
  }
  function lifted(e) {
    const t = mine(e);
    if (!t) return;
    const { mode, trail, hold, carried, far, cols } = finger;
    clearTimeout(hold);
    finger = null;
    const here = to.cell(t);
    if (mode === "select") to.mouse(1, here);
    if (e.type !== "touchend") return;
    if (mode === "scroll" && far) {
      const [from, last] = [trail[0], trail.at(-1)];
      // A finger that stopped before it lifted threw nothing.
      if (trail.length < 2 || performance.now() - last[0] > 80) return;
      const per = (i, moves) => (moves ? -(last[i] - from[i]) / Math.max(1, last[0] - from[0]) : 0);
      // A flick during a glide the same way adds to it, to no more than FAST.
      coast(here, [per(1, cols), per(2, true)].map((s, i) => Math.max(-FAST, Math.min(FAST, s * carried[i] > 0 ? s + carried[i] : s))));
    }
    // A tap, though the finger shook.
    if (far || mode === "select") return;
    screen.focus({ preventScroll: true });
    to.tap(here);
  }
  // A cell still on the page passes its touch up to the screen.
  const movedOff = (e) => { if (!screen.contains(e.target)) moved(e); };
  const liftedOff = (e) => { if (!screen.contains(e.target)) lifted(e); };
  on(screen, "touchstart", (e) => {
    const carried = going;
    settle();
    if (finger) {
      clearTimeout(finger.hold);
      if (finger.mode === "select") to.mouse(1, to.cell(finger));
      // A second finger makes it the browser's pinch, and its lift no tap.
      if (e.touches.length > 1) {
        finger.mode = "page";
        finger.far = true;
        return;
      }
      // The one before lifted unseen.
    }
    const { identifier: id, clientX, clientY } = e.changedTouches[0];
    finger = { id, x: clientX, y: clientY, clientX, clientY, trail: [[performance.now(), clientX, clientY]], carried, mode: "", far: false };
    finger.hold = setTimeout(() => {
      if (finger.mode === "page") return;
      finger.mode = "select";
      screen.focus({ preventScroll: true });
      to.mouse(0, to.cell(finger));
    }, HOLD);
    // A touch goes on at the element it began on. Under a finger that is the
    // screen, by vedi.css; a cell, the next draw takes off the page.
    if (e.target === screen) return;
    on(e.target, "touchmove", movedOff, { passive: false });
    on(e.target, "touchend", liftedOff);
    on(e.target, "touchcancel", liftedOff);
  }, { passive: true });
  // There from the first: Safari gives the page a swipe whose listener came with its touch.
  on(screen, "touchmove", moved, { passive: false });
  on(screen, "touchend", lifted);
  on(screen, "touchcancel", lifted);
  return {
    settle,
    forget() {
      settle();
      clearTimeout(finger?.hold);
      finger = null;
    },
  };
}
