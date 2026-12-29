---
name: vedi
description: A strip map of one long text, with the pager's screen laid over it.
colors:
  land: "#bfdcb6"
  land-deep: "#a9cd9f"
  strip: "#ffffff"
  ink: "#10261e"
  ink-soft: "#3c574a"
  rule: "#cfdccb"
  wash: "#eef5eb"
  screen: "#10261e"
  screen-ink: "#eaf4e6"
  screen-soft: "#9dbdac"
  route: "#d3263a"
  route-deep: "#a5162a"
  route-ink: "#a5162a"
  mark: "#ffb81c"
  mark-ink: "#10261e"
  find: "#7fd3ee"
  better: "#2b8547"
  key: "#10261e"
  track: "#cfdccb"
typography:
  display:
    fontFamily: "Overpass, Helvetica Neue, Arial, sans-serif"
    fontSize: "clamp(2.8rem, 4.6vw, 4.2rem)"
    fontWeight: 900
    lineHeight: 1
    letterSpacing: "-0.035em"
  headline:
    fontFamily: "Overpass, Helvetica Neue, Arial, sans-serif"
    fontSize: "clamp(2.1rem, 3.1vw, 2.9rem)"
    fontWeight: 900
    lineHeight: 1.06
    letterSpacing: "-0.025em"
  doc-title:
    fontFamily: "Overpass, Helvetica Neue, Arial, sans-serif"
    fontSize: "3rem"
    fontWeight: 900
    lineHeight: 1.05
    letterSpacing: "-0.03em"
  doc-section:
    fontFamily: "Overpass, Helvetica Neue, Arial, sans-serif"
    fontSize: "1.85rem"
    fontWeight: 900
    lineHeight: 1.15
    letterSpacing: "-0.02em"
  title:
    fontFamily: "Overpass, Helvetica Neue, Arial, sans-serif"
    fontSize: "1.35rem"
    fontWeight: 700
    lineHeight: 1.25
  lead:
    fontFamily: "Overpass, Helvetica Neue, Arial, sans-serif"
    fontSize: "1.35rem"
    fontWeight: 400
    lineHeight: 1.45
  body:
    fontFamily: "Overpass, Helvetica Neue, Arial, sans-serif"
    fontSize: "1.125rem"
    fontWeight: 400
    lineHeight: 1.6
  code:
    fontFamily: "Overpass Mono, ui-monospace, Menlo, Consolas, monospace"
    fontSize: "1rem"
    fontWeight: 400
    lineHeight: 1.55
rounded:
  key: "4px"
spacing:
  edge: "3px"
  over: "28px"
  in: "44px"
  pad: "56px"
  rail: "198px"
components:
  action:
    backgroundColor: "{colors.route}"
    textColor: "{colors.strip}"
  action-hover:
    backgroundColor: "{colors.route-deep}"
  key-action:
    backgroundColor: "{colors.key}"
    textColor: "{colors.strip}"
    rounded: "{rounded.key}"
    padding: "0.25em 0.6em 0.15em"
  key-action-hover:
    backgroundColor: "{colors.route}"
  codeblock:
    backgroundColor: "{colors.wash}"
    textColor: "{colors.ink}"
    typography: "{typography.code}"
    padding: "0.95rem 1.1rem 0.85rem"
  theme-choice:
    textColor: "{colors.ink}"
    padding: "0.35rem 0.8rem 0.25rem"
  theme-choice-checked:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.strip}"
  docs-search:
    backgroundColor: "{colors.strip}"
    textColor: "{colors.ink}"
    height: "46px"
    padding: "0.2rem 3rem 0 1rem"
  docs-results:
    backgroundColor: "{colors.screen}"
    textColor: "{colors.screen-ink}"
  play:
    backgroundColor: "{colors.route}"
    textColor: "{colors.strip}"
    size: "72px"
  play-hover:
    backgroundColor: "{colors.route-deep}"
  screen:
    backgroundColor: "{colors.screen}"
    textColor: "{colors.screen-ink}"
  selection:
    backgroundColor: "{colors.mark}"
    textColor: "{colors.ink}"
---

# Design System: vedi

The tokens come from `site/src/site.css`, where each color has the same name as
a custom property: `land` is `--land`.

## Overview

**Creative North Star: "The Strip Map"**

The text is one long white strip across green land, as a road atlas draws a
route. The screen is a dark window laid over it, and the selection is a stretch
marked in highlighter.

The page works like a map. Headings stand on the land, what they describe sits
on the strip, and red shows the way. Docs pages keep the same land, strip and
ink edges, and turn the strip into a reading column.

The world refuses the dark page with a framed terminal under a centered
headline.

**Key Characteristics:**

- Flat color, square corners and ink edges make the map.
- Each bright color has a job: yellow, red and blue are never decoration.
- Type is heavy and tight in headings, and plain and roomy in text.
- The pager shown on the home page works, and answers vedi's own keys.

## Colors

The palette is a printed map: pale land, white paper, dark green ink and three
signal colors.

### Primary

- **Route Red** (`route`): the primary action, leaders, the current stop, link
  underlines, play buttons, focus outlines, the current search match, and an
  error in the status row.
- **Deep Route Red** (`route-deep`): hover on a red button.
- **Route Ink** (`route-ink`): hover on a fold's chevron, and red text on the
  strip or the land, such as the current heading in a docs page's contents or
  a failure in a benchmark table.

### Secondary

- **Highlighter Yellow** (`mark`): the selection, in the demo, on its scrollbar,
  in the browser's own text selection, and in the block that ends the strip.
  Text on it is `mark-ink`, the day's ink.

### Tertiary

- **Match Blue** (`find`): search matches on a dark surface, as an underline, a
  scrollbar dot or a word in the docs results.
- **Better Green** (`better`): the lower bar in a benchmark, and the lowest
  results in a benchmark table's column with their bars. Results under 10 ms or
  10 MB apart are even: both bars are ink, and in a table each is green.

### Neutral

- **Land Green** (`land`): the ground of every page.
- **Deep Land Green** (`land-deep`): the page scrollbar's track.
- **Strip White** (`strip`): the strip, and text on ink.
- **Ink** (`ink`): text, edges, and the fill of chosen options.
- **Key** (`key`): the fill of a key action's key.
- **Soft Ink** (`ink-soft`): captions, descriptions, placeholders and dates.
- **Rule Green** (`rule`): row lines in tables, and the edge of an unchosen
  option.
- **Track** (`track`): the track of a benchmark table's bar.
- **Wash Green** (`wash`): the ground of a code block on the strip.
- **Screen** (`screen`), **Screen Ink** (`screen-ink`) and **Soft Screen Ink**
  (`screen-soft`): the dark ground, its text and its quieter text. The status
  row swaps the first two.

### Night

A reader whose system asks for a dark color scheme, or who presses the scheme
button, gets the map at night. The frontmatter holds the day values;
`site.css` gives each color both, as `light-dark(day, night)`.

| Color | Night | |
|---|---|---|
| `land` | #1c3a2d | Green fields, lighter than the strip. |
| `land-deep` | #152c22 | |
| `strip` | #0d1813 | The darkest ground, so text on it reads best. |
| `ink` | #edf5e9 | Text and edges are pale. |
| `ink-soft` | #b4cbbe | |
| `rule` | #2a4336 | |
| `wash` | #17281f | A code block is a shade lighter than the strip. |
| `route-ink` | #ff8a95 | Red text is lighter; red fills and lines keep the day's red. |
| `better` | #7fc98f | |
| `key` | #2f5243 | A key action's key is a raised green with ink text and an ink outline: an ink key would glare. |
| `track` | #3a5c4e | A benchmark bar's track is lighter than a row's rule, so an empty one still shows. |

Yellow, blue and the screen's colors are the same by day and night. The yellow
block that ends the strip keeps its day colors, with `color-scheme: light`.

A screen is nearly as dark as the night strip. So at night each screen,
recording, screenshot and the docs results has an ink edge (`edge`, in
`night-edge`), as the strip has. The live screen's status row is `key` with pale text at night: its
day colors, reversed, would glare. A note in it, such as "copied 4 chars", is
dark on pale at night, so it stands out from the row as it does by day.

A stop's ring and the rail's line are 2px at night (`line`), and a route's
ring 3px (`ring`): a heavy pale line glares.

The current stop or page is 700 at night (`now`): 900 blooms in pale text on a
dark ground.

### Named Rules

**The Highlighter Rule.** Yellow marks selection alone. A search match, a
warning or a button is never yellow.

**The Route Rule.** Red shows where to act or where you are. A page has one red
action. Play buttons are red too, and every other button is ink or plain.

**The Match Rule.** Blue marks search matches alone. The current match is white
on red.

## Typography

**Display Font:** Overpass, with Helvetica Neue and Arial behind it
**Body Font:** Overpass
**Label/Mono Font:** Overpass Mono, with the system's monospace behind it

Overpass is drawn from highway lettering, so signs, text and code share one
hand. Both fonts are served from the site.

### Hierarchy

- **Display** (900, 2.8rem to 4.2rem, 1): the three phrases of the opening. It
  also shrinks with the window's height. The closing heading is a little
  smaller, at 2.4rem to 3.8rem.
- **Headline** (900, 2.1rem to 2.9rem, 1.06): a section's heading on the land.
- **Doc title** (900, 3rem, 1.05) and **doc section** (900, 1.85rem, 1.15): the
  first two heading levels of a docs page.
- **Title** (700, 1.35rem, 1.25): a heading on the strip, and the third level of
  a docs page.
- **Lead** (400, 1.35rem, 1.45): the sentence that opens or closes a section.
- **Body** (400, 1.125rem, 1.6): text, at most 36rem wide on the strip and 42rem
  in docs. Captions and side navigation go down to 1rem.
- **Code** (400, 1rem, 1.55): code blocks. Inline code and keys are 0.92em of
  the text around them, and ligatures are off.

### Named Rules

**The Two Weights Rule.** Section headings and the top two docs levels are 900.
Titles and labels are 700.

## Layout

The home page has two columns, 41 parts of land to 50 of strip, and a rail of
stops fixed at the right (`rail`). Text starts `pad` from the left of the page
and `in` from the strip's edge. A section's heading sticks while its strip
scrolls.

Space is generous: a section's strip opens with 7.2rem and closes with 4.5rem.
Blocks on it are 1.5rem apart, and a new title takes 3.6rem above and 0.9rem
below.

The opening is set in rows of the pager, 21px to 28px high by the window's
height, so that headings, leaders and selection line up.

Docs pages put the strip, at most 54rem wide, between a list of pages and the
page's contents, each at least 13rem wide, under a 72px bar that stays at the
top. The bar's name and the list start `pad` from the left, as the home page's
text does.

- At 1320px, `pad` becomes 40px, `in` 36px and `rail` 194px.
- At 1240px, the home page's rail and a docs page's contents fold into a bar at
  the bottom. The home page's leaders go, and the strip takes the section
  headings and leaves 30px of land on each side. Screens span the window.
- At 820px, docs become one column. The strip fills the width, and the list of
  pages folds.
- At 560px, the land beside the strip is 9px, `in` is 14px, and paired columns
  stack.

### Named Rules

**The Unbroken Strip Rule.** The strip is continuous at every width. Sections
meet with no gap, card or change of ground between them.

**The Overlay Rule.** Dark screens, recordings and screenshots are laid over the
strip and are wider than it, by `over` on each side.

## Elevation & Depth

There are no shadows. Depth comes from overlap: a screen covers the strip's
edges, and docs results cover the page. The one `box-shadow` is an inset
underline, 4px, below a search match.

## Shapes

Blocks, buttons, inputs and screens have square corners. Only keys are rounded
(`key`). Stops, leader ends and match dots are full circles.

Lines have fixed weights. The strip, the docs bar, table heads and the docs
search have an ink edge (`edge`). Table rows have a 1px rule. Leaders are 5px
and the rail is 4px (`line`), as a stop's ring is; a route's ring is 5px
(`ring`).

Icons are drawn as SVG in the text's color: copy, the scheme button and its menu have
a 2px stroke, and play, pause and the bomb are solid.

## Components

### Buttons

Buttons are flat signs that change color, never size or position.

- **Action:** "Install" in 700 white on red, a link to the install section.
  Hover deepens the red. Its focus outline is ink, since red would not show.
- **Key action:** a white key on ink (`key`), with a 700 label beside it. Hover
  turns the key red. The keys in a row are one width, that of the widest, and
  stand 1.6rem apart where the row has room, down to 0.4rem where it has not.
- **Play:** a red square that hangs from the bottom right of a recording, 72px,
  or 56px on a phone. It becomes a pause sign while the recording plays, and
  a paused recording keeps its frame.

Focus elsewhere is a 3px red outline, 3px away.

### Keys

A key is mono in a 1.5px outline of the text's color. In the docs' key table the
outline is 1px in soft ink.

### Links

Links keep the text's color under a 2px red line, which grows to 4px on hover.
On yellow the line is ink. Navigation shows its line on hover alone, and so
does a note's mark.

### Code Blocks

A code block is a wash panel, or a white one on yellow, with a copy button at
its top right. Hover turns the button ink. Blocks wrap on the home page and
scroll in docs.

### Inputs

- **Docs search:** a white field with an ink edge, and a `/` key that hides on
  focus. Its focus outline touches the edge.
- **Docs results:** a dark panel under the field. Matches are blue, and the
  chosen result has a lighter green ground.
- **Theme choice:** a radio in a 2px rule outline. Hover makes the outline ink,
  and the chosen one is filled with ink.

### Navigation

- **Name:** "vedi" is at the top left of every page, `pad` from the edge, and
  2rem or 1.2rem from it once the page is one column. A docs page's list starts
  under it.
- **Top links:** Docs, GitHub and the scheme button are at the top right of
  every page, in the same place and spacing. On the home page they stand on
  the land above the rail.
- **Scheme button:** a stop, half filled, after the links of the top
  navigation. Night turns it over, and hover makes it red. It opens a menu of
  Day, Night and System under it: a strip panel with an ink edge, each choice
  beside its icon, and the current one filled with ink. Day and Night are
  kept; System follows the system again.
- **Rail:** the home page's stops, as ringed circles on an ink line. The current
  stop is filled red, grows by 1.4, and its name is 900.
- **Folded rail:** a land bar with an ink edge, 51px high, fixed to the bottom of
  the window. It names the current stop, and "Sections" opens the stops above it.
  Docs pages with a contents list have it too, with subheadings indented.
- **Docs lists:** the current page is 900. The current heading is 700 in
  route ink.

### Tables

A table has an ink line under its head and a rule under each row, with no
stripes, no side borders and numbers aligned right. A head that wraps rests on
the ink line, and a last column of numbers ends at the table's edge. Tables in a
row stand 2rem apart.

In a benchmark table, each result has its bar under it, drawn to scale on a
track 250 ms or 250 MB long that ends under the number. The track shows, in
`track`, so a short bar at its start reads as its own column's; a cell with no
result has no track. A bar longer than the track ends in an arrow. A column's
lowest results are bold and green, a failure is red beside its icon, and the
dash for a feature a pager lacks is soft ink. A line above the first table
shows the track and says what the colors mean. A note's mark after a result is
raised and hangs past it, so the column's numbers stay aligned.

### Folds

A fold shows a section's first sentence beside a red chevron. Opened, the
chevron points down and the rest follows, indented to the sentence. Hover
deepens the red. A link to the section's heading opens its fold. Prose in a fold
keeps the measure, and a table in one runs as wide as a table outside.

### The Screen

The screen is vedi itself, compiled to WebAssembly, in a 2px line a shade lighter
than the screen (`bezel`, #29493c), with no title bar. It has 24 rows in the
height of 18 of the page's, so that vedi's help and about pages fit. vedi
draws all of it as cells: the rows, a scrollbar one cell wide that maps the
text, and a status row in reversed colors. The cells fill the screen from edge to
edge, with no padding around them: the text is sized so they fit its width. The command that opened it is on the strip above. The page opens with one commit's
subject selected and the copy reported in the status row. Its focus outline is
5px red.

### Leaders

A leader is a red line with a dot at its end, from a phrase to the point it
describes. Each draws in over 0.6s as its step of the opening is done, and both
fade when the visitor takes the keys.

### Route

A route is a list of steps as ringed stops on a red line, for things that happen
in order. The last stop is filled red.

## Do's and Don'ts

### Do:

- **Do** show a screen as a terminal would, with nothing of its text outside it.
- **Do** end the home page's strip in a yellow block, as a selection to pick up.
- **Do** put a heading on the land and what it describes on the strip, where
  there is room for both.
- **Do** keep the colors of recordings and theme screenshots as vedi drew them;
  the color rules are for the page.
- **Do** play a recording only when asked, and drop transitions and the opening
  selection for reduced motion.

### Don't:

- **Don't** use yellow for anything but selection, or blue for anything but
  search matches.
- **Don't** put a title bar or shadow around a screen. The live screen alone
  has a line around it by day, which sets vedi's cells apart from the page; a
  recording and a screenshot have none. At night each has an ink edge.
- **Don't** fit a screen inside the strip.
- **Don't** split the strip into cards.
- **Don't** round a button, input, code block or screen.
