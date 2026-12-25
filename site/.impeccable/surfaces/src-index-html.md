---
version: 1
slug: "src-index-html"
primary_target: "src/index.html"
related_targets: ["src/docs.html"]
---

# Home page and docs

Scope: `site/`, the home page and the generated docs pages.
Mode: Persuade for the home page; Read for docs pages, in the same world.
Audience: people who page git, man and logs through `less` all day.
Job: see what a cursor and a real selection add, then install.
Proof: a live pager on the page, the recordings and screenshots in `docs/media`, the table in `docs/comparison.md`.
Constraints: docs pages are generated from `docs/*.md` and `README.md`; claims come from there alone; relative links, so it works under `/vedi/`.
User steer: "The example shown is quite busy". Plain text in the demo, one accent colour, few rows, room around everything.

## Direction contract

- **THESIS:** The text is one long strip, the screen is a window on it, and the selection is the marked route on it. Refuses the dark page with a framed terminal under a centred headline.
- **OWN-WORLD:** Road-atlas land green as the ground, one continuous white strip down the page, dark screens laid over it and wider than it, highlighter yellow for selection alone, route red for the action and the current stop. Overpass and Overpass Mono, drawn from highway lettering.
- **STORY:** A less user sees a commit selected and copied, tries it with real keys, sees that their less keys still work, sets vedi as PAGER, and finds the docs.
- **FIRST VIEWPORT:** The three phrases of the line are stops at the left, the last two joined by red leaders to a selected commit and to the status row that says it was copied. The strip runs the full height at centre right with the dark screen over it, and the command that opened it above. What vedi is and a red Install button sit above "See it,". Stops of the page run down the right edge.
- **CHANGED:** the user found the first opening odd, a selection that ran past the screen onto the strip. The screen now shows only what a terminal would.
- **FORM:** Strip map, candidate 5 of 7. seed:51411a91d0508aea
- **FINISH:** "unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance"
