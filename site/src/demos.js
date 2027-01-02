// The demos the home page's screen plays: what each opens, the keys it
// presses, and where they must leave vedi, which the build checks.

import { YANK } from "./pose.js";

// A key pressed n times, ms apart, then a pause.
const each = (key, n, ms, then = ms) => Array.from({ length: n }, (_, i) => [key, i < n - 1 ? ms : then]);
const status = (rows) => rows.at(-1);

// opens names a text: the log, the table, or the docs as several files. set
// is pressed before the first frame, keys after it with their pauses. ends
// is given the screen's rows and what was copied.
export const DEMOS = {
  // Its keys are the opening's, in pose.js.
  log: { ran: "git log", says: "Select a commit's subject and copy it.", opens: "log" },
  filter: {
    ran: "git log",
    says: "List only the commits that add a feature.",
    opens: "log",
    keys: [["&", 500], ["f", 200], ["e", 200], ["a", 200], ["t", 1400], ["Enter", 900], ["Down", 900], ["Enter", 0]],
    ends: (rows) => /\/feat +2\/\d+/.test(status(rows)),
  },
  menu: {
    ran: "git log",
    says: "Find a setting in the menu and turn it on.",
    opens: "log",
    keys: [["Tab", 1600], ["Enter", 1500], ["l", 200], ["i", 200], ["n", 200], ["e", 1300], ["Enter", 1600], ["Esc", 500], ["Esc", 0]],
    ends: (rows) => /^ +1 commit /.test(rows[0]) && !rows.some((r) => r.includes("menu")),
  },
  pin: {
    ran: "vedi --no-wrap sample-table.txt",
    says: "Keep the header and names in view.",
    opens: "table",
    set: ["w"],
    keys: [
      ["P", 1500], ...each("Down", 30, 50, 1200),
      ...each("Right", 27, 40, 500), ...each("Shift+Right", 11, 60, 800), ["P", 1500],
      // To the end of the row: one more would go on to the next.
      ...each("Right", 121, 25, 1200), ...each("Down", 9, 120, 0),
    ],
    ends: (rows) => rows[0].startsWith("NAME       ┃") && rows.at(-2).startsWith("worker-c-12┃") && / line 40\//.test(status(rows)),
  },
  block: {
    ran: "vedi --no-wrap sample-table.txt",
    says: "Copy one column of a table.",
    opens: "table",
    set: ["w"],
    keys: [...each("Down", 4, 120, 300), ...each("Right", 27, 40, 500), ["c", 700], ...each("Right", 11, 60, 600), ...each("Down", 11, 120, 900), [YANK, 0]],
    ends: (rows, copied) => /^worker-a-01(\n\S+){11}\n?$/.test(copied ?? ""),
  },
  index: {
    ran: "vedi README.md docs/*.md",
    says: "Search several files and go to a match.",
    opens: "docs",
    keys: [
      ["/", 500], ...[..."clipboard"].map((c) => [c, 120]), ["Enter", 1200], ["i", 1800], ["r", 1500],
      ...each("Down", 6, 200, 900), ["Enter", 900], ["n", 0],
    ],
    // A narrow status line names the file without its directory.
    ends: (rows) => /^(docs\/)?terminals\.md /.test(status(rows)) && rows.slice(0, -1).some((r) => /clipboard/i.test(r)),
  },
};
