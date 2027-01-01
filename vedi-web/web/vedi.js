// Loads vedi's WebAssembly and gives it the few system calls it makes.

const enc = new TextEncoder();
const dec = new TextDecoder();

export async function load(source) {
  let mem;
  const view = () => new DataView(mem.buffer);
  const ERRNO_BADF = 8, ERRNO_NOSYS = 52;
  const wasi = {
    // Only a panic writes: its message, to the console.
    fd_write(fd, iovs, n, written) {
      const v = view();
      let total = 0, text = "";
      for (let i = 0; i < n; i++) {
        const ptr = v.getUint32(iovs + 8 * i, true), len = v.getUint32(iovs + 8 * i + 4, true);
        text += dec.decode(new Uint8Array(mem.buffer, ptr, len));
        total += len;
      }
      if (text.trim()) console.error(text.trimEnd());
      v.setUint32(written, total, true);
      return 0;
    },
    clock_time_get(id, precision, out) {
      view().setBigUint64(out, BigInt(Math.round(performance.now() * 1e6)), true);
      return 0;
    },
    random_get(ptr, len) {
      crypto.getRandomValues(new Uint8Array(mem.buffer, ptr, len));
      return 0;
    },
    environ_sizes_get(count, size) {
      view().setUint32(count, 0, true);
      view().setUint32(size, 0, true);
      return 0;
    },
    environ_get: () => 0,
    fd_prestat_get: () => ERRNO_BADF,
    proc_exit(code) { throw new Error("vedi exited: " + code); },
  };
  const imports = { wasi_snapshot_preview1: new Proxy(wasi, { get: (t, k) => t[k] ?? (() => ERRNO_NOSYS) }) };
  const module = source instanceof WebAssembly.Module ? source : await WebAssembly.compile(source);
  const { exports: x } = await WebAssembly.instantiate(module, imports);
  mem = x.memory;
  x._initialize?.();

  const put = (s) => {
    const b = typeof s === "string" ? enc.encode(s) : s;
    const ptr = x.vedi_alloc(b.length);
    new Uint8Array(mem.buffer, ptr, b.length).set(b);
    return [ptr, b.length];
  };
  // Calls f with each string as a pointer and a length, then frees them:
  // vedi copies what it keeps.
  const send = (f, strings, ...rest) => {
    const held = strings.map(put);
    try {
      return f(...held.flat(), ...rest);
    } finally {
      for (const [ptr, len] of held) x.vedi_free(ptr, len);
    }
  };
  const text = (ptr) => (ptr ? dec.decode(new Uint8Array(mem.buffer, ptr, x.vedi_len())) : null);

  return {
    // input is a text called name, or a list of { name, text } to open one after another.
    open(input, conf, cols, rows, name = "") {
      for (const f of Array.isArray(input) ? input : [{ name, text: input }]) send(x.vedi_input, [f.text, f.name ?? ""]);
      send(x.vedi_open, [conf], cols, rows);
    },
    // Both built-in pages supply their own text.
    tutorial: (conf, cols, rows) => send(x.vedi_open_tutorial, [conf], cols, rows),
    docs: (conf, cols, rows) => send(x.vedi_open_docs, [conf], cols, rows),
    key: (name, text = "") => send(x.vedi_key, [name, text]) === 1,
    paste: (s) => send(x.vedi_paste, [s]) === 1,
    mouse: (kind, col, row, { dy = 0, dx = 0, shift = false, alt = false } = {}) => x.vedi_mouse(kind, Math.max(0, col), Math.max(0, row), dy, dx, shift, alt) === 1,
    resize: (cols, rows) => x.vedi_resize(cols, rows),
    tick: () => x.vedi_tick(),
    pump: () => x.vedi_pump(),
    html: () => text(x.vedi_frame(1)),
    rows: () => text(x.vedi_frame(0)).split("\n").slice(0, -1),
    cells: () => JSON.parse(text(x.vedi_frame(2))),
    // The link o asked the page to open, once.
    link: () => text(x.vedi_link()),
    // The text to copy and, for the page to call once it has tried, done.
    copied() {
      const copy = text(x.vedi_copied());
      if (copy == null) return null;
      const id = x.vedi_copy_id();
      return { text: copy, done: (ok) => x.vedi_copy_done(id, ok ? 1 : 0) === 1 };
    },
  };
}
