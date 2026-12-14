# Changelog

## 0.1.0

First version of the library and the command, following `SPEC.md` (draft 3).

- Reads a Markdown document with its Fili Layout annotations: page settings (`fili:` in the front matter), block
  annotations (blank lines allowed, several merged), regions (`begin`/`end`, nested), inline spans (nested, skipped in
  code), blocks inside quotes; code blocks hide everything.
- Styles: `fili.define`, `base` (one level), shared style sheets (`fili.styles`), built-in styles, several styles left to
  right with the element's own keys last.
- Writing: `with_block_items` and `with_region_items` rewrite one annotation in canonical order and leave every other
  byte alone.
- `fili-layout check`: malformed annotations, unknown keys and values, keys out of place, missing styles, table cells
  outside the table, overlapping merges, problems of the front matter.
- `fili-layout json`: the parsed document.
- `fili-layout html`: an HTML page; styles become CSS classes, tables carry their merges, fills and widths, Obsidian
  image embeds become images.
