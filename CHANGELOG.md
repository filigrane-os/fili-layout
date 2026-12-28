# Changelog

## 0.2.0

Writing beyond block annotations.

- `with_page_key`, `with_style_sheets` and `with_style` change one entry of `fili:` in the front matter, creating or
  removing the front matter as needed. The other keys and the comments keep their bytes; an edit that could not be
  written safely is refused.
- `with_span` puts text in a coloured (or styled) span, and refuses to cut a Markdown mark, a link, code, a table cell
  or another span in two; `with_span_items` changes or removes a span.
- `fili-layout inline FILE [-o OUT]` (`Document::inlined`): a self-contained copy, where the styles used from the style
  sheets become the document's own.
- Fixed: a paragraph starting with a span was read as an HTML block.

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
