# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Static HTML, CSS and JS in `site/`. The home page is hand-designed; a small
script renders the docs pages from `docs/*.md`, which stay the only source.
Hosted on GitHub Pages by a workflow.

## Users

People who live in a terminal and page git, man and logs through `less` all
day without thinking about it. They arrive from GitHub, a package index or a
link, and want to know what vedi does that `less` does not, then install it.
Existing users come back to look up a key, a setting or a terminal's quirks.

## Product Purpose

vedi is a pager: it shows ANSI-colored text, and lets the reader select and copy
it with the keyboard or mouse. The site succeeds when a `less` user sees the
difference, installs vedi, sets it as `PAGER`, and can find any documented
behavior afterwards.

## Positioning

vedi has a cursor. Shift extends a selection from it, past the edge of the
screen, and copy sends the text's own lines, plain, to the local clipboard, over
SSH too. A wrapped line copies as one line.

vedi stops there: it draws the colors it is given and adds none.

## Operating Context

- Run as `vedi file`, `command | vedi` or through `PAGER="vedi -F"`.
- Works with git, man, bat, delta, tmux and kitty's scrollback.
- Configured in `~/.config/vedi/vedi.conf`, by flags, or by `VEDI`.

## Capabilities and Constraints

- Features and flags are those in `README.md` and `docs/`; the site claims
  nothing they do not.
- Runs on linux and macOS.
- Speed claims come from `docs/comparison.md` alone, with its conditions.
- Terms: pager, cursor, selection, filter, hint, mark, pinned line, view.

## Brand Commitments

- The name is `vedi`, lowercase.
- The line is "See it, select it, copy it."
- The voice is terse and plain, as a person would say it. Headings name their
  subject; the line above is the only slogan.
- The social card's purple and Dracula colors are not binding.

## Evidence on Hand

- The home page's live demos: copying, the filter, the menu, pinning, blocks and the index.
- `docs/media/themes/*.png`: a screenshot of each built-in theme.
- `docs/comparison.md`: comparisons and benchmarks.
- There are no testimonials, user counts or press. Do not invent any.

## Product Principles

- Show the pager working before describing it.
- Credit `less` and the other pagers with what they do well.
- One source for each fact: `docs/` for documentation.
- Everything on the site works from the keyboard.
