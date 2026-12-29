// What the home page's screen opens on, for the build to draw and the page
// to play: git's log, a commit's subject selected, and copied.

// As git colors its log, in the two colors the screen has for it.
export const colored = (log) => log.replace(/^commit .*/gm, "\x1b[35m$&\x1b[m").replace(/^Date:.*/gm, "\x1b[36m$&\x1b[m");

export const ROWS = 24;
// The fewest cells across: TO counts rows, and no line it passes wraps in these.
export const COLS = 40;
export const CONFIG = "theme vedi\n";
// To the subject of the third commit on the screen.
export const TO = [..."jjjjjjjjjjjjj", "Right", "Right", "Right", "Right"];
export const SELECT = "Shift+End";
export const YANK = "y";
