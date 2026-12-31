// Builds the site into site/dist: the home page from src/index.html, and a docs
// page from each user-facing file in docs/, two README sections and the changelog.
// Fails on a link to a page or heading that does not exist.

import { cp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { Marked } from "marked";
import { colored, CONFIG, ROWS, SELECT, TO, YANK } from "./src/pose.js";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..");
const dist = join(here, "dist");
const read = (path) => readFile(join(root, path), "utf8");
// vedi for a page, which `make web` wrote.
const WEB = process.env.VEDI_WEB ?? join(root, "target/vedi-web");

const REPO = "https://github.com/dlh/vedi";
const SITE = process.env.SITE_URL ?? "https://vedi.dlh.dev/";

const readme = await read("README.md");
const section = (name) => {
  const from = readme.indexOf(`\n## ${name}\n`);
  if (from < 0) throw new Error(`README.md has no "${name}" section`);
  const to = readme.indexOf("\n## ", from + 4);
  return readme.slice(from + 1, to).replace(/^## /, "# ").replace(/^###/gm, "##");
};

// The order is the order of the sidebar.
const PAGES = [
  { slug: "install", title: "Install", source: "README.md", text: section("Install"), covers: "Homebrew, the AUR, packages, a binary or cargo" },
  { slug: "flags", title: "Flags", source: "README.md", text: section("Usage").replace("# Usage", "# Flags"), covers: "Every command-line flag, and its default" },
  ...["usage", "search", "keys", "commands", "configuration", "themes", "pager", "less", "terminals", "comparison", "decisions"].map((slug) => ({ slug, source: `docs/${slug}.md` })),
  // Its Features and Fixes repeat under each version, and its length would
  // crowd the docs out of the search.
  { slug: "changelog", source: "CHANGELOG.md", releases: true },
];

const escape = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const plain = (html) =>
  html.replace(/<[^>]+>/g, "").replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, "&");

for (const page of PAGES) {
  page.text ??= await read(page.source);
  if (page.title) continue;
  // The README's table names each doc and says what it covers.
  const row = readme.match(new RegExp(`^\\| \\[([^\\]]+)\\]\\(/${page.source.replace(/\./g, "\\.")}\\) \\| (.+) \\|$`, "m"));
  if (!row) throw new Error(`README.md's table lacks ${page.source}`);
  page.title = row[1];
  page.covers = plain(row[2].replace(/\[([^\]]+)\]\([^)]+\)/g, "$1").replace(/`/g, ""));
}

// GitHub's heading anchors, which the docs link to.
const slugger = () => {
  const seen = new Map();
  return (text) => {
    const base = text.toLowerCase().replace(/[^\p{L}\p{N}\s_-]/gu, "").trim().replace(/\s/g, "-");
    const n = seen.get(base) ?? 0;
    seen.set(base, n + 1);
    return n ? `${base}-${n}` : base;
  };
};

const icon = (paths, name) =>
  `<svg class="${name}" viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">${paths}</svg>`;
const COPY = icon('<path d="M7 7h10v10H7z"/><path d="M13 7V3H3v10h4"/>', "icon");
const PLAY = '<span class="play" aria-hidden="true"><svg viewBox="0 0 20 20" width="28" height="28"><path class="go" d="M5 3l12 7-12 7z" fill="currentColor"/><path class="pause" d="M4 3h4.5v14H4zM11.5 3H16v14h-4.5z" fill="currentColor"/></svg></span>';
const code = (text) =>
  `<div class="codeblock"><pre tabindex="0"><code>${escape(text)}</code></pre><button type="button" data-copy="${escape(text)}" aria-label="Copy this">${COPY}<span class="said" aria-live="polite"></span></button></div>`;

const anchors = new Map();
const wanted = [];

function link(href, page) {
  if (/^[a-z]+:/.test(href)) return href;
  const [path, hash] = href.split("#");
  const file = !path
    ? page.source
    : path.startsWith("/") ? path.slice(1) : join(dirname(page.source), path);
  const to = path ? PAGES.find((p) => p.source === file && file !== "README.md") : page;
  if (!to) return `${REPO}/blob/main/${file}${hash ? `#${hash}` : ""}`;
  wanted.push({ from: page.source, slug: to.slug, hash });
  return `${to === page ? "" : `${to.slug}.html`}${hash ? `#${hash}` : ""}`;
}

// Nobody sees a few milliseconds or megabytes: results closer than this are even.
const EVEN = 10;

// A bomb, drawn beside the word where a benchmark has no result because the pager failed.
const FAILED = {
  fails: icon('<circle cx="8" cy="12.5" r="6.5" fill="currentColor" stroke="none"/><path d="M11.7 8.1l2.2-2.2" stroke-width="4.4"/><path d="M14.6 5.2q.7-3.4 4.4-2.6" stroke-width="1.8"/><path d="M4.6 11.6a3.8 3.8 0 0 1 2.7-2.7" stroke-width="1.5" style="stroke:var(--strip)"/>', "icon"),
};

// A bar's track is this long: a quarter of a second, or 250 MB. Most results
// are under it, so their bars differ by a length the eye can see.
const TRACK = 250;

// A result's bar, drawn to scale on its track. One longer than the track ends
// in an arrow. A cell with no result has no track: an empty one would say zero.
const bar = (part) =>
  part === undefined
    ? '<i class="dist blank" aria-hidden="true"></i>'
    : `<i class="dist${part > 1 ? " over" : ""}" style="--part:${Math.min(part, 1).toFixed(4)}" aria-hidden="true"></i>`;

// A note's mark after a result.
const MARK = /<sup>.*<\/sup>$/;

// A benchmark's first heading ends in its unit, and less is better. Each cell
// gets its kind: the lowest result in its column and any time even with it, a
// failure, or a feature the pager lacks. A result also gets its part of the track.
function benchmark(header, rows, source) {
  const unit = header[0].text.match(/, (ms|MB)$/)?.[1];
  if (!unit) return null;
  const number = (c) => {
    const text = c.text.replace(MARK, "");
    return /^[\d.]+$/.test(text) ? Number(text) : null;
  };
  return rows.map((row) =>
    row.map((c, i) => {
      if (!i) return null;
      const n = number(c);
      if (n === null) {
        if (c.text === "–") return { kind: "none" };
        if (c.text in FAILED) return { kind: "failed" };
        throw new Error(`${source}: "${c.text}" under "${header[i].text}" is no result`);
      }
      const best = Math.min(...rows.map((r) => number(r[i]) ?? Infinity));
      return { kind: n - best < EVEN ? "better" : "", part: n / TRACK };
    }),
  );
}

function render(page) {
  const id = slugger();
  const heads = [];
  let release;
  const sections = [{ title: page.title, url: `${page.slug}.html`, lines: [] }];
  let keyed = false;
  const note = (html) => {
    const text = plain(html).replace(/\s+/g, " ").trim();
    if (text) sections.at(-1).lines.push(text);
  };
  const marked = new Marked({
    renderer: {
      heading({ tokens, depth }) {
        const html = this.parser.parseInline(tokens);
        const text = plain(html);
        if (depth === 2) release = text.split(" ")[0].replace(/\./g, "-");
        // Numbered, a repeated heading's anchor would move with each release.
        const anchor = page.releases && depth > 2 ? id(`${release} ${text}`) : id(text);
        if (depth === 1) return `<h1 id="${anchor}">${escape(page.title)}</h1>\n`;
        heads.push({ anchor, html, depth });
        sections.push({ title: text, url: `${page.slug}.html#${anchor}`, lines: [] });
        return `<h${depth} id="${anchor}">${html}<a class="anchor" href="#${anchor}" aria-label="Link to this section">#</a></h${depth}>\n`;
      },
      paragraph({ tokens }) {
        const html = this.parser.parseInline(tokens);
        note(html);
        return `<p>${html}</p>\n`;
      },
      // A folded section's first sentence is its summary, which the search reads too.
      html({ text }) {
        note(text.match(/<summary>([^]*?)<\/summary>/)?.[1] ?? "");
        return text;
      },
      listitem(item) {
        const html = this.parser.parse(item.tokens);
        note(html.split(/<(?:ul|ol|div)/)[0]);
        return `<li>${html}</li>\n`;
      },
      code({ text }) {
        for (const line of text.split("\n")) note(escape(line));
        return code(text);
      },
      table({ header, rows }) {
        const cell = (c) => this.parser.parseInline(c.tokens);
        // A key's cell in docs/keys.md is a bare list, "Up, Down".
        const keys = page.slug === "keys" && header[0].text === "Key";
        const key = (c) => c.text.split(", ").map((k) => `<kbd>${escape(k)}</kbd>`).join(" ");
        const marks = benchmark(header, rows, page.source);
        const body = rows.map((row, r) => {
          note(row.map(cell).join("  "));
          const mark = (i) => marks?.[r][i];
          const of = (c, i) => [c.align, mark(i)?.kind].filter(Boolean).join(" ");
          // A cell with no result keeps the bar's room, so the rows stay one height.
          const result = (c, i) => (FAILED[c.text] ?? "") + cell(c) + bar(mark(i).part);
          return `<tr>${row.map((c, i) => `<td${of(c, i) ? ` class="${of(c, i)}"` : ""}>${keys && !i ? key(c) : mark(i) ? result(c, i) : cell(c)}</td>`).join("")}</tr>`;
        });
        // The bars and colors are the website's alone, so the page they are on says what they mean.
        const says = marks && !keyed ? `<p class="key">${bar(1)}A bar this long is ${TRACK} ms, or ${TRACK} MB. A bar with an arrow is cut short: the result is more than that. <b class="better">Green</b> is the lowest result in its column, and any less than ${EVEN} ms or ${EVEN} MB above it. <b class="failed">Red</b> is where a pager failed.</p>\n` : "";
        keyed ||= !!marks;
        const top = header.every((c) => !c.text) ? "" : `<thead><tr>${header.map((c) => `<th scope="col"${c.align ? ` class="${c.align}"` : ""}>${cell(c)}</th>`).join("")}</tr></thead>`;
        return `${says}<div class="table${keys ? " keytable" : header[4]?.text === "Flag" ? " settings" : ""}" tabindex="0" role="region" aria-label="Table"><table>${top}<tbody>${body.join("")}</tbody></table></div>\n`;
      },
      link({ href, tokens }) {
        return `<a href="${escape(link(href, page))}">${this.parser.parseInline(tokens)}</a>`;
      },
      image({ href, text }) {
        const file = href.startsWith("/") ? href.slice(1) : join(dirname(page.source), href);
        if (!file.startsWith("docs/media/")) throw new Error(`${page.source}: image ${href}`);
        return `<img src="../${file.slice(5)}" alt="${escape(text)}" width="860" height="340" loading="lazy">`;
      },
    },
  });
  // The page has its contents beside it, so a list of its own is dropped.
  const text = page.text.replace(/^(# .+\n(?:\n[^\n#-][^\n]*(?:\n[^\n]+)*\n)?)\n(?: *- \[[^\]]+\]\(#[^)]+\)\n)+/, "$1");
  const html = marked.parse(text);
  anchors.set(page.slug, new Set(html.match(/ id="[^"]+"/g).map((s) => s.slice(5, -1))));
  return { html, heads, sections: sections.filter((s) => s.lines.length).map((s) => ({ ...s, page: page.title })) };
}

const head = ({ title, about, up, path }) => `<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escape(title)}</title>
<meta name="description" content="${escape(about)}">
<meta name="theme-color" content="#bfdcb6" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#1c3a2d" media="(prefers-color-scheme: dark)">
<link rel="canonical" href="${SITE}${path}">
<meta property="og:title" content="${escape(title)}">
<meta property="og:description" content="${escape(about)}">
<meta property="og:url" content="${SITE}${path}">
<meta property="og:image" content="${SITE}media/preview.png">
<meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="${up}img/icon.svg" type="image/svg+xml">
<link rel="preload" href="${up}fonts/overpass-latin.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="${up}site.css">
<script>try { const s = localStorage.getItem("scheme"); if (s) document.documentElement.dataset.scheme = s; } catch {}</script>`;

const fill = (template, values) =>
  template
    .replace(/\{\{code:(.+?)\}\}/g, (_, text) => code(text).replace(/<code>.*?<\/code>/, whole))
    .replace(/\{\{(\w+)\}\}/g, (_, name) => {
      if (!(name in values)) throw new Error(`no value for {{${name}}}`);
      return values[name];
    });

async function docs() {
  const template = await read("site/src/docs.html");
  const rendered = PAGES.map(render);
  const broken = wanted.filter(({ slug, hash }) => hash && !anchors.get(slug).has(hash));
  if (broken.length) {
    throw new Error(`links to headings that do not exist:\n${[...new Set(broken.map((b) => `  ${b.from}: ${b.slug}#${b.hash}`))].join("\n")}`);
  }
  const nav = (current) =>
    PAGES.map((p) => `<li><a href="${p.slug}.html"${p === current ? ' aria-current="page"' : ""}>${escape(p.title)}</a></li>`).join("\n    ");
  await mkdir(join(dist, "docs"), { recursive: true });

  for (const [i, page] of PAGES.entries()) {
    const { html, heads } = rendered[i];
    const [prev, next] = [PAGES[i - 1], PAGES[i + 1]];
    // A version's date would wrap in the contents.
    const contents = heads
      .filter((h) => h.depth <= (page.releases ? 2 : 3))
      .map((h) => ({ ...h, html: h.html.replace(/ - \d{4}-\d\d-\d\d$/, "") }));
    await writeFile(
      join(dist, "docs", `${page.slug}.html`),
      fill(template, {
        head: head({ title: `${page.title} · vedi`, about: page.covers, up: "../", path: `docs/${page.slug}.html` }),
        repo: REPO,
        pagesopen: "",
        pages: nav(page),
        content: html,
        around: `<nav class="around" aria-label="Next and previous">${prev ? `<a rel="prev" href="${prev.slug}.html"><span>Previous</span> ${escape(prev.title)}</a>` : ""}${next ? `<a rel="next" href="${next.slug}.html"><span>Next</span> ${escape(next.title)}</a>` : ""}</nav>`,
        source: `<p><a href="${REPO}/blob/main/${page.source}">${page.source} on GitHub</a></p>`,
        toc: contents.length > 1
          ? `<nav class="toc fold" aria-label="On this page"><h2>On this page</h2><button type="button" aria-expanded="false" aria-controls="stops" hidden><span class="at">${escape(page.title)}</span><span class="all">Sections <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 15.5l7-7 7 7"/></svg></span></button><ul id="stops"><li class="top"><a href="#top">${escape(page.title)}</a></li>${contents.map((h) => `<li class="d${h.depth}"><a href="#${h.anchor}">${h.html}</a></li>`).join("")}</ul></nav>`
          : "",
      }),
    );
  }

  await writeFile(
    join(dist, "docs", "index.html"),
    fill(template, {
      head: head({ title: "Documentation · vedi", about: "How to use, configure and set up vedi.", up: "../", path: "docs/" }),
      repo: REPO,
      pagesopen: "",
      pages: nav(),
      content: `<h1>Documentation</h1><p>Press <kbd>/</kbd> to search the docs. The same text is in vedi's repository, and <code>man vedi</code> works offline.</p><ul class="index">${index("")}</ul>`,
      around: "",
      source: "",
      toc: "",
    }),
  );
  await writeFile(join(dist, "docs", "search.json"), JSON.stringify(rendered.flatMap((r, i) => (PAGES[i].releases ? [] : r.sections))));
}

const index = (up) =>
  PAGES.map((p) => `<li><a href="${up}${p.slug}.html">${escape(p.title)}</a><span>${escape(p.covers)}</span></li>`).join("\n      ");

// Cells of the tables in docs/comparison.md, drawn to scale. The figures are
// read from it, so they cannot fall behind.
async function speed() {
  const lines = (await read("docs/comparison.md")).split("\n");
  const cells = (line) => line.split("|").slice(1, -1).map((c) => c.trim());
  const wanted = [
    ["Stdin, ms", "first screen", "First screen"],
    ["Stdin, ms", "then to the last line", "Then to the last line"],
    ["Search, ms", "stdin, no match", "A search that finds nothing"],
    ["Peak memory, MB", "stdin", "Peak memory"],
  ];
  const found = wanted.map(([table, column, says]) => {
    // A table's first heading names it and its unit, and each row is a pager.
    const head = lines.findIndex((l) => l.startsWith(`| ${table} |`));
    const at = head < 0 ? -1 : cells(lines[head]).indexOf(column);
    if (at < 0) throw new Error(`docs/comparison.md has no column "${column}" in a table "${table}"`);
    const of = (pager) => {
      for (let i = head + 2; lines[i]?.startsWith("|"); i++) {
        if (cells(lines[i])[0] === pager) return Number(cells(lines[i])[at].replace(MARK, ""));
      }
    };
    const unit = table.split(", ")[1];
    const [vedi, less] = [of("vedi"), of("less")];
    if (!(vedi > 0 && less > 0)) throw new Error(`docs/comparison.md: "${column}" in "${table}"`);
    return { says, unit, vedi, less };
  });
  // The times share a scale, so a bar's length means the same in each row.
  const longest = (unit) => Math.max(...found.filter((r) => r.unit === unit).flatMap((r) => [r.vedi, r.less]));
  const items = found.map(({ says, unit, vedi, less }) => {
    const max = longest(unit);
    const even = Math.abs(vedi - less) < EVEN;
    const bar = (who, n) =>
      `<div${!even && n === Math.min(vedi, less) ? ' class="better"' : ""}><dt>${who}</dt><dd><i style="width:${((100 * n) / max).toFixed(2)}%"></i><span>${n.toFixed(1)} ${unit}</span></dd></div>`;
    return `<li${even ? ' class="even"' : ""}><h3>${says}</h3><dl>${bar("vedi", vedi)}${bar("less", less)}</dl></li>`;
  });
  return `<ul class="distances">${items.join("\n    ")}</ul>`;
}

// A wrapped command breaks between words, never inside a flag or a pattern.
const whole = (html) => html.replace(/(?<= )[-*][^ <]+/g, "<span>$&</span>");

const THEMES = [
  ["default-dark", "Default, dark"], ["default-light", "Default, light"],
  ["catppuccin-latte", "Catppuccin Latte"], ["catppuccin-mocha", "Catppuccin Mocha"],
  ["dracula", "Dracula"], ["gruvbox-dark", "Gruvbox dark"], ["mono", "Mono"], ["nord", "Nord"],
  ["solarized-dark", "Solarized dark"], ["solarized-light", "Solarized light"],
  ["vedi", "vedi"],
];

// The screen the page opens on, drawn by vedi itself. It is wider than any
// window, and the page shows what fits: the page's own vedi then draws it
// to size.
async function posed(log) {
  const { load } = await import(pathToFileURL(join(WEB, "vedi.js")));
  const v = await load(await readFile(join(WEB, "vedi_web.wasm")));
  v.open(colored(log), CONFIG, 160, ROWS);
  for (const k of [...TO, SELECT, YANK]) v.key(k);
  v.copied().done(true);
  return v.html();
}

const DOCS = ["README.md", ...PAGES.filter((p) => p.source.startsWith("docs/")).map((p) => p.source)];

async function home() {
  const log = await read("site/src/log.txt");
  await writeFile(
    join(dist, "index.html"),
    fill(await read("site/src/index.html"), {
      head: head({
        title: "vedi: see it, select it, copy it",
        about: "A fast pager for reading, selecting and copying text, with the keyboard or mouse.",
        up: "",
        path: "",
      }),
      repo: REPO,
      log: escape(log),
      copyicon: COPY,
      playicon: PLAY,
      screen: await posed(log),
      speed: await speed(),
      docs: index("docs/"),
      reads: await reads(),
      themes: THEMES.map(([value, name], i) => `<label><input type="radio" name="theme" value="${value}" data-name="${name}"${i ? "" : " checked"}><span>${name}</span></label>`).join("\n      "),
    }),
  );
}

// The terminal page's files: a greeting, then the docs as written. A heading
// is colored as a highlighter would color it, and a section's sets a window
// title, which the index lists under its file.

let files;
async function docsFiles() {
  if (files) return files;
  const marked = (text) => {
    let fenced = false;
    return text
      .split("\n")
      .map((line) => {
        if (line.startsWith("```")) fenced = !fenced;
        const [, level, title] = (!fenced && /^(#{1,4}) (.*)/.exec(line)) || [];
        if (!level) return line;
        return `${level.length === 2 ? `\x1b]2;${title.replace(/`/g, "")}\x07` : ""}\x1b[1;35m${line}\x1b[m`;
      })
      .join("\n");
  };
  files = [];
  for (const [name, path] of [["Hello.md", "site/src/Hello.md"], ...DOCS.map((d) => [d, d])]) files.push({ name, text: marked(await read(path)) });
  return files;
}

// The home page's way in: the index of those files, drawn by vedi itself.
const READS = 72;
async function reads() {
  const { load } = await import(pathToFileURL(join(WEB, "vedi.js")));
  const v = await load(await readFile(join(WEB, "vedi_web.wasm")));
  v.open(await docsFiles(), CONFIG, READS, 9);
  v.key("i");
  while (v.pump() === 0);
  return v.html();
}

async function terminal() {
  await writeFile(join(dist, "docs.json"), JSON.stringify(await docsFiles()));
  await writeFile(
    join(dist, "terminal.html"),
    fill(await read("site/src/terminal.html"), {
      head: head({ title: "vedi's docs, in vedi", about: "vedi in a browser, reading its own docs.", up: "", path: "terminal.html" }),
    }),
  );
}

await rm(dist, { recursive: true, force: true });
await mkdir(dist, { recursive: true });
for (const f of ["site.css", "pose.js", "home.js", "docs.js", "copy.js", "fold.js", "scheme.js", "run.js", "terminal.js", "fonts", "img", "404.html"]) {
  await cp(join(here, "src", f), join(dist, f), { recursive: true });
}
for (const f of ["pager.js", "vedi.js", "vedi.css", "vedi_web.wasm"]) {
  await cp(join(WEB, f), join(dist, "vedi", f));
}
await mkdir(join(dist, "media"));
await cp(join(root, "docs/media/themes"), join(dist, "media/themes"), { recursive: true, filter: (f) => !f.endsWith(".tape") });
for (const video of ["demo.mp4", "filter.mp4", "menu.mp4", "pin.mp4"]) {
  await cp(join(root, "docs/media", video), join(dist, "media", video));
}
await cp(join(root, "docs/media/social/preview.png"), join(dist, "media/preview.png"));
await docs();
await home();
await terminal();
console.log(`site/dist: the home page and ${PAGES.length + 1} docs pages`);
