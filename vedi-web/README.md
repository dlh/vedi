# vedi-web

vedi for a web page: the same program, compiled to WebAssembly, with its
screen drawn as HTML.

## Build

    make web          write the module to target/vedi-web
    make web-test     run it without a page (needs node)
    make web-check    compare the page's pixels with vedi's cells (needs node and firefox)
    make web-touch    send the page touches and check whose each swipe is (needs node and firefox)

## On a page

Serve `target/vedi-web` as a directory, here `vedi/`, and import it:

```html
<pre id="screen" style="font: 16px monospace"></pre>
<script type="module">
  import { mount } from "./vedi/pager.js";

  const text = await fetch("log.txt").then((r) => r.text());
  await mount(document.getElementById("screen"), { text });
</script>
```

The module loads its stylesheet and `vedi_web.wasm` from beside itself.

`web/demo.html` is a fuller page: the site's fonts, buttons for a phone, and
the query parameters `make web-check` drives it with.

### `mount(screen, options)`

`screen` is a `<pre>`. `mount` resolves once the first screen is drawn. If the
module's files do not load, it rejects, and the `<pre>` says why.

| Option | What it is |
|---|---|
| `text` | The text to page, or a list of `{ name, text }` to page one after another, as files are. It may hold SGR colors and OSC 8 links. |
| `tutorial` | `true`, with no `text`, to practice on sample text as in `vedi --tutorial`. Default: `false`. |
| `docs` | `true`, with no `text`, to open vedi's own docs as `vedi --docs` does. Default: `false`. |
| `name` | What the status line calls the text. Default: none, as for text piped in. |
| `config` | A [config file](../docs/configuration.md)'s text, such as `"theme vedi\n"`. Default: none. |
| `cols`, `rows` | A screen of that size. Default: as many cells as fit the element holding the `<pre>` and the window, and again when either resizes. |
| `maxCols`, `maxRows` | The most cells a fitted screen has. Default: 100 and 30. |
| `below` | Pixels to keep free under a fitted screen, or a function for them. Default: 0. |
| `quit` | Called when vedi quits. Default: the text opens afresh. |
| `copy` | Writes the text it is given to the clipboard, and resolves once it has. Default: the browser's clipboard. |
| `link` | Opens the link it is given, when `o` is pressed on one. Default: a new tab. |
| `wasm` | Where `vedi_web.wasm` is, its bytes, or a `WebAssembly.Module` of it. Default: beside `pager.js`. |

It resolves to:

| Property | What it does |
|---|---|
| `key(name)` | Presses a key by its [name](../docs/configuration.md), such as `"Shift+Down"`, as a button on the page would. |
| `keyboard()` | Gives vedi the keys, and brings a phone's keyboard up. Call it from a tap. |
| `open(text, name)` | Opens another text, or list of them, in the same screen. |
| `resize(cols, rows)` | A screen of that size, which then no longer fits itself. |
| `destroy()` | Takes vedi off the page: its listeners, its timers and its text field. |
| `vedi` | The calls under `mount`, from `vedi.js`. |

### What the page sets

The module's `vedi.css` lays the cells out. The page sets, on the `<pre>`:

- A monospace font and its size. Every cell is as wide as the font's `0`.
- `--bg`, `--fg` and `--p0` to `--p15`, the terminal's own colors, to change
  them from the `vedi` theme's.
- `--row`, a row's height. Default: `1.35em`.

### What differs from a terminal

- A link opens with `Ctrl` or `Cmd` held: a plain click is vedi's. `o` opens
  the one under the cursor, by the page's `link`.
- `:docs` and `:tutorial` open over the text. Press `q` in the docs or on the
  lesson list to return to the same place.
- In the tutorial, `o` previews the address without calling `link`.
- The right button opens vedi's menu.
- The wheel scrolls the page until vedi has the keys, and again where the text
  ends. Turned sideways, or with `Shift`, it scrolls unwrapped text sideways.
- A finger's swipe scrolls as the wheel does, sideways too, and scrolls vedi
  where the page has nowhere to scroll. A tap is a click. A finger held still
  presses, and selects as it then moves.
- Copying goes to the page's clipboard, which a browser allows on https and
  on localhost alone. Elsewhere vedi says `copy failed: the browser refused`.
- `Tab` is vedi's. `Esc`, then `Tab` or `Shift+Tab`, moves the focus on.
- An extension that takes `Esc` in a text field, as Vimium does, drops the
  focus; vedi takes that for `Esc` and takes the focus back.
- The browser keeps its zoom keys and its paste: `Cmd+v`, or `Ctrl+Shift+v`.
  `Ctrl+v` is vedi's.
- There are no files: `:write`, `v`, `R`, `O` and `Ctrl+z` each say why not.
- A search runs between the keys, not beside them: there are no threads.

## Without `pager.js`

`load(wasm)` in `vedi.js` is vedi with no page: it takes events and gives
back the screen. `web/test.mjs` uses it from node.

| Call | What it does |
|---|---|
| `open(text, config, cols, rows, name)` | Opens the text. Again, to start over. |
| `key(name, typed)` | A key by name. `typed` is the text it typed if a modifier was held: `"Alt+r"` and `"®"`. True when vedi quits. |
| `paste(text)` | Pasted text. True when vedi quits. |
| `mouse(kind, col, row, { dy, dx, shift, alt })` | `kind`: 0 press, 1 release, 2 drag, 3 the wheel by `dy` ticks, 4 the right button's press, 5 a scroll by `dy` rows, or with none by `dx` columns. True when vedi quits. |
| `resize(cols, rows)` | A new screen size. |
| `pump()` | Goes on with a search or a count. Returns 0 to call again at once, the milliseconds until `tick()` is due, or a negative number for never. |
| `tick()` | A deadline `pump()` named has passed. |
| `html()` | The screen: a row a line, cells of one style in a `<span>`. |
| `rows()` | The screen's text, a row an item. |
| `cells()` | Each row's cells as `[text, width, foreground, background, lined]`. |
| `copied()` | A copy made since the last call, or `null`: its `text`, and `done(ok)` to say whether the page wrote it to the clipboard. vedi then says so. `done` is true when vedi quits. |

After any event, draw `html()`, write what `copied()` gives and answer with
its `done()`, then call `pump()` and follow what it returns; `mount` in
`pager.js` shows how.
