// A small copy of vedi for the home page: enough keys to feel the cursor and
// the selection. The build renders its first frame, so the page needs no script
// to show it.

export const ROWS = 17;
const HALF = Math.floor(ROWS / 2);

const HELP = [
  "The keys in this copy. vedi has more.",
  "",
  "arrows, j, k     move the cursor",
  "⌥arrows          move by word, paragraph",
  "⇧ + move, J, K   extend the selection",
  "⌃A, ⌘A           select all",
  "Home, End, 0, $  start, end of the line",
  "PgDn, Space, f   down a page",
  "PgUp, b          up a page",
  "d, u             down, up half a page",
  "g, G             start, end of the text",
  "/                search as you type",
  "n, N             next, previous match",
  "&                only lines that match",
  "q                back to all the lines",
  "⌃C, ⌘C, y        copy the selection",
  "Esc              clear the selection",
];

const clamp = (n, lo, hi) => Math.max(lo, Math.min(hi, n));
const word = (c) => /[\p{L}\p{N}\p{M}_]/u.test(c ?? "");
const before = (a, b) => a.l < b.l || (a.l === b.l && a.c < b.c);
const escape = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;");

// The font lacks these, and another font's are not a cell wide.
const cells = (s) => s.replace(/[⌃⌥⇧⌘]/g, '<i class="cell-wide">$&</i>');

class View {
  constructor(lines, from) {
    this.lines = lines;
    // The line of the text each line here is.
    this.from = from ?? lines.map((_, i) => i);
    this.top = 0;
    this.cur = { l: 0, c: 0 };
    this.anchor = null;
  }

  move(to, extend) {
    if (extend) this.anchor ??= { ...this.cur };
    else this.anchor = null;
    const l = clamp(to.l, 0, Math.max(0, this.lines.length - 1));
    this.cur = { l, c: clamp(to.c, 0, (this.lines[l] ?? "").length) };
    if (l < this.top) this.top = l;
    if (l >= this.top + ROWS) this.top = l - ROWS + 1;
  }

  char(by) {
    const { l, c } = this.cur;
    if (by < 0) return c || !l ? { l, c: c - 1 } : { l: l - 1, c: Infinity };
    return c < (this.lines[l] ?? "").length || l === this.lines.length - 1 ? { l, c: c + 1 } : { l: l + 1, c: 0 };
  }

  // The start of this or the previous word, or the end of this or the next.
  word(by) {
    let { l, c } = this.cur;
    const line = this.lines[l] ?? "";
    if (by < 0 ? !c : c >= line.length) return this.char(by);
    const at = by < 0 ? () => line[c - 1] : () => line[c];
    while (at() !== undefined && !word(at())) c += by;
    while (at() !== undefined && word(at())) c += by;
    return { l, c };
  }

  // The blank line past the lines with text, or an end of the text.
  paragraph(by) {
    let { l } = this.cur;
    const at = () => this.lines[l]?.trim();
    while (at() === "") l += by;
    while (at()) l += by;
    if (l < 0) return { l: 0, c: 0 };
    return l < this.lines.length ? { l, c: 0 } : { l: l - 1, c: Infinity };
  }

  center() {
    const { l } = this.cur;
    if (l < this.top || l >= this.top + ROWS) this.scrollTo(l - HALF);
  }

  scrollTo(top) {
    this.top = clamp(top, 0, Math.max(0, this.lines.length - ROWS));
  }

  range() {
    if (!this.anchor) return null;
    const { anchor: a, cur: b } = this;
    if (a.l === b.l && a.c === b.c) return null;
    return before(a, b) ? [a, b] : [b, a];
  }

  text() {
    const r = this.range();
    if (!r) return "";
    const [a, b] = r;
    if (a.l === b.l) return this.lines[a.l].slice(a.c, b.c);
    return [
      this.lines[a.l].slice(a.c),
      ...this.lines.slice(a.l + 1, b.l),
      this.lines[b.l].slice(0, b.c),
    ].join("\n");
  }
}

export class Pager {
  constructor(source) {
    this.view = this.text = new View(source.replace(/\n+$/, "").split("\n"));
    this.prompt = null;
    this.query = "";
    this.lit = false;
    // The number of the match last gone to.
    this.nth = 0;
    // The list Enter left, which & brings back.
    this.parked = null;
    this.message = null;
    this.goal = null;
    this.copy = () => Promise.resolve();
  }

  // The frame the page opens on: one commit's subject selected, and copied.
  pose() {
    this.text.anchor = { l: 8, c: 4 };
    this.text.cur = { l: 8, c: this.text.lines[8].length };
    this.message = { text: `copied ${this.text.text().length} chars` };
  }

  spans(line, query = this.query) {
    if (!query) return [];
    const exact = /[A-Z]/.test(query);
    const hay = exact ? line : line.toLowerCase();
    const found = [];
    for (let i = hay.indexOf(query); i >= 0; i = hay.indexOf(query, i + query.length)) {
      found.push([i, i + query.length]);
    }
    return found;
  }

  matches() {
    return this.view.lines.flatMap((line, l) => this.spans(line).map(([c]) => ({ l, c })));
  }

  // The place in `matches` of the match the cursor is in, or -1.
  current(matches) {
    const { l, c } = this.view.cur;
    return matches.findIndex((m) => m.l === l && c >= m.c && c < m.c + this.query.length);
  }

  step(by, from = this.view.cur) {
    const all = this.matches();
    if (!all.length) return false;
    const next =
      by > 0
        ? (all.find((m) => before(from, m)) ?? all[0])
        : (all.findLast((m) => before(m, from)) ?? all.at(-1));
    this.nth = all.indexOf(next) + 1;
    this.view.move(next, false);
    this.view.center();
    return true;
  }

  // Lists the lines that match. The list has a query of its own, so a search in
  // it can have another; `under` is the search to go back to.
  list(under) {
    const { lines } = this.text;
    const from = lines.flatMap((line, i) =>
      !this.query || this.spans(line).length ? [i] : [],
    );
    const v = (this.view = new View(from.map((i) => lines[i]), from));
    v.filter = this.query;
    v.under = under;
    v.cur.c = this.spans(v.lines[0] ?? "")[0]?.[0] ?? 0;
  }

  // Takes a key by its DOM name; false when it is not one of the pager's.
  press(key, { shift = false, ctrl = false, alt = false, cmd = false } = {}) {
    if (this.prompt) return !alt && this.type(key, ctrl || cmd);
    this.message = null;
    const v = this.view;
    // Any key closes help: a browser or an extension may keep Esc for itself.
    // Tab, a modifier alone and the browser's shortcuts are not the pager's.
    if (v.help && !ctrl && !cmd) {
      const typed = key.length === 1 && !alt;
      if (!typed && !/^(Enter|Escape|Backspace|Arrow|Page|Home|End)/.test(key)) return false;
      this.view = v.help;
      return true;
    }
    const { l, c } = v.cur;
    // Without Shift, an arrow leaves from the selection's edge on its side.
    const edge = (by) => {
      const r = v.range();
      if (r) v.move(r[by < 0 ? 0 : 1], false);
      return Boolean(r);
    };
    const vertical = (by, extend) => {
      if (!extend && edge(by)) this.goal = null;
      const goal = (this.goal ??= v.cur.c);
      const to = v.cur.l + by;
      // Extending past the first or last line takes the rest of it.
      const c = !extend ? goal : to < 0 ? 0 : to >= v.lines.length ? Infinity : goal;
      v.move({ l: to, c }, extend);
    };
    const page = (by) => v.scrollTo(v.top + by);

    if (alt || ctrl || cmd) {
      const first = { l: 0, c: 0 };
      const last = { l: v.lines.length - 1, c: Infinity };
      const to = {
        ArrowLeft: () => (cmd ? { l, c: 0 } : v.word(-1)),
        ArrowRight: () => (cmd ? { l, c: Infinity } : v.word(1)),
        ArrowUp: () => (cmd ? first : alt && v.paragraph(-1)),
        ArrowDown: () => (cmd ? last : alt && v.paragraph(1)),
        Home: () => ctrl && first,
        End: () => ctrl && last,
      }[key]?.();
      if (to) {
        this.goal = null;
        v.move(to, shift);
      } else if (alt) return false;
      else if (key === "c") this.yank();
      else if (key === "a") {
        if (!v.lines.length) return true;
        v.anchor = { l: 0, c: 0 };
        v.cur = { l: v.lines.length - 1, c: v.lines.at(-1).length };
      } else return false;
      return true;
    }
    if (!/^(Arrow(Up|Down)|Page(Up|Down)|[jkJK])$/.test(key)) this.goal = null;

    switch (key) {
      case "ArrowUp": vertical(-1, shift); break;
      case "ArrowDown": vertical(1, shift); break;
      case "k": vertical(-1, false); break;
      case "j": vertical(1, false); break;
      case "K": vertical(-1, true); break;
      case "J": vertical(1, true); break;
      case "ArrowLeft":
        if (shift || !edge(-1)) v.move(v.char(-1), shift);
        break;
      case "ArrowRight":
        if (shift || !edge(1)) v.move(v.char(1), shift);
        break;
      case "0": case "Home": v.move({ l, c: 0 }, shift); break;
      case "$": case "End": v.move({ l, c: Infinity }, shift && key === "End"); break;
      case "PageDown": shift ? vertical(ROWS, true) : page(ROWS); break;
      case "PageUp": shift ? vertical(-ROWS, true) : page(-ROWS); break;
      case " ": page(shift ? -ROWS : ROWS); break;
      case "f": page(ROWS); break;
      case "b": page(-ROWS); break;
      case "d": page(HALF); break;
      case "u": page(-HALF); break;
      case "g": v.move({ l: 0, c: 0 }, false); break;
      case "G": v.move({ l: v.lines.length - 1, c: Infinity }, false); break;
      case "/":
        this.prompt = { kind: key, was: this.query, wasLit: this.lit, wasNth: this.nth, at: { ...v.cur }, top: v.top, anchor: v.anchor };
        this.query = "";
        this.lit = true;
        break;
      case "&": {
        this.prompt = { kind: key };
        const was = v === this.text ? this.parked : v;
        const under = v.under ?? { query: this.query, lit: this.lit, nth: this.nth };
        this.query = was?.filter ?? (this.lit ? this.query : "");
        this.lit = true;
        this.list(under);
        // Opened again, the list still points at its line.
        if (was) {
          this.view.move(was.cur, false);
          this.view.top = was.top;
        }
        break;
      }
      case "n": case "N":
        if (this.query) {
          this.lit = true;
          if (!this.step(key === "n" ? 1 : -1)) this.missed();
        }
        break;
      case "y": this.yank(); break;
      case "h":
        this.view = new View(HELP);
        this.view.help = v;
        break;
      case "Enter":
        if (v === this.text) vertical(1, false);
        else this.leave(true);
        break;
      case "Escape":
        if (v.range()) v.anchor = null;
        else if (v !== this.text) this.leave(false);
        else this.lit = false;
        break;
      case "q":
        if (v !== this.text) this.leave(false);
        break;
      default: return false;
    }
    return true;
  }

  type(key, ctrl) {
    const p = this.prompt;
    if (ctrl && key === "c") key = "Escape";
    else if (ctrl) return false;
    if (key === "Escape") {
      this.prompt = null;
      if (p.kind === "&") {
        this.leave(false);
        return true;
      }
      this.query = p.was;
      this.lit = p.wasLit;
      this.nth = p.wasNth;
      this.view.cur = p.at;
      this.view.top = p.top;
      this.view.anchor = p.anchor;
    } else if (key === "Enter") {
      this.prompt = null;
      if (p.kind === "/") {
        if (!this.query) {
          this.query = p.was;
          this.step(1);
        }
        if (this.query && !this.matches().length) this.missed();
      }
    } else if (key === "Backspace" || key.length === 1) {
      this.query = key === "Backspace" ? this.query.slice(0, -1) : this.query + key;
      if (p.kind === "&") this.list(this.view.under);
      else {
        this.view.cur = { ...p.at };
        this.view.top = p.top;
        this.view.anchor = null;
        if (this.query) this.step(1, { l: p.at.l, c: p.at.c - 1 });
      }
    } else return false;
    return true;
  }

  leave(jump) {
    const { from, cur, filter, under } = this.view;
    if (jump && !from.length) return;
    this.parked = jump ? this.view : null;
    this.view = this.text;
    if (jump) {
      this.query = filter;
      this.lit = true;
      this.view.move({ l: from[cur.l], c: cur.c }, false);
      this.view.center();
      this.nth = this.matches().filter((m) => !before(this.view.cur, m)).length || 1;
    } else {
      this.query = under.query;
      this.lit = under.lit;
      this.nth = under.nth;
    }
  }

  missed() {
    this.message = { error: true, text: `not found: ${this.query}` };
  }

  yank() {
    const text = this.view.text();
    if (!text) {
      this.message = { error: true, text: "nothing selected" };
      return;
    }
    const lines = text.replace(/\n$/, "").split("\n").length;
    const what = lines > 1 ? `${lines} lines` : `${text.length} char${text.length > 1 ? "s" : ""}`;
    this.message = { text: `copied ${what}` };
    this.copy(text).catch(() => {
      this.message = { error: true, text: "the browser refused the copy" };
      this.changed?.();
    });
  }

  row(k) {
    const v = this.view;
    const i = v.top + k;
    const line = v.lines[i];
    if (line === undefined) {
      return `<span class="r"><i class="tilde">~</i></span>`;
    }
    const range = v.range();
    const pointed = this.prompt?.kind === "&" && i === v.cur.l;
    const inside = (c) =>
      pointed || (range && !before({ l: i, c }, range[0]) && before({ l: i, c }, range[1]));
    const spans = this.lit ? this.spans(line) : [];

    const styles = [];
    for (let c = 0; c <= line.length; c++) {
      const hit = spans.find(([a, b]) => c >= a && c < b);
      const here = v.cur.l === i && v.cur.c >= (hit?.[0] ?? 0) && v.cur.c < (hit?.[1] ?? 0);
      const s = [];
      if (inside(c)) s.push("sel");
      if (hit) s.push(here ? "now" : "hit");
      if (!this.prompt && v.cur.l === i && v.cur.c === c) s.push("cur");
      styles.push(s.join(" "));
    }
    let html = "";
    for (let a = 0; a <= line.length; ) {
      let b = a + 1;
      while (b <= line.length && styles[b] === styles[a]) b++;
      const chars = cells(escape(line.slice(a, b))) + (b > line.length && styles[a] ? " " : "");
      html += styles[a] ? `<i class="${styles[a]}">${chars}</i>` : chars;
      a = b;
    }
    const kind = line.startsWith("commit ") ? " commit" : line.startsWith("Date:") ? " date" : "";
    return `<span class="r${kind}${pointed ? " whole" : ""}">${html}</span>`;
  }

  screen() {
    let html = "";
    for (let k = 0; k < ROWS; k++) html += this.row(k);
    return html;
  }

  scrollbar() {
    const v = this.view;
    const n = Math.max(v.lines.length, 1);
    if (n <= ROWS) return "";
    const at = (l) => Math.min(ROWS - 1, Math.floor((l * ROWS) / n));
    const hits = new Set(this.lit ? this.matches().map((m) => at(m.l)) : []);
    const range = v.range();
    let html = "";
    for (let k = 0; k < ROWS; k++) {
      const c = [];
      if (k >= at(v.top) && k <= at(v.top + ROWS - 1)) c.push("thumb");
      if (k === at(v.cur.l)) c.push("at");
      else if (range && k >= at(range[0].l) && k <= at(range[1].l)) c.push("sel");
      if (hits.has(k)) c.push("hit");
      html += `<i class="${c.join(" ")}"></i>`;
    }
    return html;
  }

  status() {
    const v = this.view;
    const all = this.lit && this.query ? this.matches() : [];
    if (this.prompt) {
      const { kind } = this.prompt;
      const right =
        kind === "&"
          ? `${v.lines.length}/${this.text.lines.length}`
          : this.query ? `${this.current(all) + 1}/${all.length}` : "";
      return `<b>${kind}${escape(this.query)}<i class="cur"> </i></b><em>${right}</em>`;
    }
    const parts = [];
    if (v.help) parts.push("help");
    else {
      if (v !== this.text) parts.push(`&amp;${escape(v.filter)}  ${v.lines.length ? v.cur.l + 1 : 0}/${v.lines.length}`);
      else parts.push("&lt;stdin&gt;");
      if (v.lines.length) parts.push(`line ${(v.from[v.cur.l] ?? 0) + 1}/${this.text.lines.length}`);
      if (all.length && this.query !== v.filter) parts.push(`/${escape(this.query)}  ${this.nth}/${all.length}`);
      parts.push("wrap");
    }
    const m = this.message;
    const note = m ? `<mark class="${m.error ? "bad" : ""}">${escape(m.text)}</mark>` : "";
    return `<b>${parts.join("  ")}</b>${note}<em>${v.help ? "any key closes" : "h help"}</em>`;
  }
}
