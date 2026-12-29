# Fili Layout: presentation annotations for Markdown

Status: draft 4 (2026-12-28). The library reads and writes all of it; the kit `fili-ui` shows the tables and the floating
images so far.

A Markdown document of Filigrane (a note of Carnet, a mail composed in Facteur, later a page of a layout application)
carries its **content** in plain Markdown and its **presentation** in annotations that every other Markdown reader
ignores. Removing every annotation loses no text: the document is only plainer.

This file is the contract between the applications: what may be written, how a reader attaches it, what a reader that
does not understand something must do. One reference implementation (Rust, no interface) reads it; one rendering in the
kit `fili-ui` shows it; every application uses those two rather than its own reading.

## Principles

1. **Markdown first.** CommonMark, GitHub tables and Obsidian's conventions (`[[links]]`, `![[embeds]]`, callouts,
   `==highlight==`, block ids `^id`, front matter). When Markdown or Obsidian has a native form for something, it is used and no
   annotation is written: an image width is `![[photo.jpg|300]]`, not `width=300`.
2. **Invisible elsewhere.** An annotation is an HTML comment or a front matter key: GitHub, Obsidian, Pandoc and any
   CommonMark reader show the document without it.
3. **Next to what it dresses.** A block's annotation sits on the line above it, so it moves with the block when the block
   is cut and pasted in another editor. Nothing addresses a block from a distance ("the third paragraph").
4. **A closed vocabulary, not CSS.** Few keys, named values (sizes, theme hues or exact colours), no pixels, no selectors.
   A key is added only when the screen and the paper can both honour it.
5. **Kept when not understood.** An application that edits a document keeps every annotation it does not know, byte for
   byte, attached to the same block. An unknown key or value is ignored for display, never dropped on save.
6. **Additive.** A later version only adds keys and values. A change that would break readers takes another prefix
   (`fili2:`), never a new meaning for an old key.

## Where annotations go

### Page: the front matter

Settings of the whole document go under one key, `fili`, of the YAML front matter:

```markdown
---
title: Quarterly report
fili:
  width: wide
  page: a4
  margin: l
---
```

Obsidian shows `fili` as one property; other keys of the front matter are not Fili's and keep their meaning.

### Block: a comment on the line above

```markdown
<!-- fili: float=right width=40% margin=0,0,m,m -->
![[photo.jpg]]
```

- The comment starts with `<!-- fili:` and ends with `-->` on the same line.
- It applies to the **next block** of the document: the next line that is not blank and not another annotation. Blank
  lines between the comment and its block are allowed (another editor may add them); a writer puts none.
- Several annotations in a row merge, left to right, the later key winning.
- An annotation with no block after it (end of the document, end of a region) is kept and does nothing.
- An annotation inside a list item or a quote applies to the block it precedes inside that container; it is indented or
  prefixed (`> `) like that block.

A block is what a CommonMark reader calls one: a paragraph, a heading, a list (an annotation above the first item
applies to the whole list; above a later item, to that item), a quote or callout, a code block, a table, a divider, an
image or embed alone on its line.

### Region: several blocks together

```markdown
<!-- fili: begin columns=2 gap=l -->
First column text.

<!-- fili: break=column -->
Second column text.
<!-- fili: end -->
```

`begin` opens a region with the keys that follow it, `end` closes the innermost one. Regions nest. A reader that meets an
`end` with no `begin` ignores it; a `begin` with no `end` runs to the end of the document. Outside Fili, the blocks of a
region are just shown one after another. A region has as many columns as `columns` says (1 to 4); two `break=column` in a
row leave the column between them empty, and columns without any `break` before the end are empty too.

### Inline

Bold, italic, strike, code, highlight and links stay Markdown (`**`, `_`, `~~`, `` ` ``, `==`, `[]()`). Colour, and
anything Markdown cannot say, wraps the text between two inline comments:

```markdown
The harvest is <!--fili: color=red-->late this year<!--/fili--> and the figs are <!--fili: fill=yellow-->ready<!--/fili-->.
```

- `<!--fili: …-->` opens a span, `<!--/fili-->` closes the innermost one; spans nest, and stay inside one block (an
  unclosed span ends with its block).
- Keys of a span: `color` (text), `fill` (background), `font` (`serif`, `sans`, `mono`), `size` (of the letters,
  against the text around: `xs` 0.75, `s` 0.875, `m` 1, `l` 1.25, `xl` 1.5), `weight` (`light`, `normal`, `medium`, `bold`), `x-<program>.…`.
- Other readers hide the comments and show the text as it is. A writer never cuts a Markdown mark in two with a span
  (`**a <!--fili: color=red-->b**<!--/fili-->` is not written: the span closes before `**`).
- CommonMark takes a line **starting** with a comment for raw HTML: when a span is the first thing of a paragraph's line,
  GitHub and other strict readers show that line's text with its Markdown marks as typed (`**a**`). The text is never
  lost. For a whole paragraph, a block annotation is better where a key exists for it.

## Syntax

```
annotation = "<!--" ws "fili:" ws [ "begin" ws | "end" ] { ( style | pair ) ws } "-->"
span-open  = "<!--fili:" ws { ( style | pair ) ws } "-->"
span-close = "<!--/fili-->"
style      = "." name                              a named style: .late, .boxed
pair       = key "=" value
key        = name { "." name }                     e.g. margin, margin.top, fill.yellow, fill.#ffcc00, x-fili-mail.quote
name       = ( letter | "#" ) { letter | digit | "-" }
value      = item { "," item }
item       = token | '"' { char except '"' | '\"' } '"'
token      = 1*( char except space, ",", '"', "=", and "-->" )
```

Keys are lowercase. Keys of a single application are prefixed `x-<program>.` (`x-fili-notes.collapsed=true`) and read
only by it. A writer writes keys in the order of the vocabulary below, one space apart, then the extension keys.

## Styles

A style is a name for a set of keys, so that the source says `.late` instead of repeating `color=red weight=bold` at
every place, and changing the style once changes every place (the styles of a word processor):

```markdown
The apple tree is <!--fili: .late-->behind<!--/fili--> this year.

<!-- fili: .boxed -->
> [!note] Remember
```

- **Use**: `.name` among the keys of an annotation or a span; several styles apply left to right
  (`.boxed .wide`), and keys written beside them win (`.late size=l`).
- **Definition**: under `fili.define` in a front matter, a style being a map of keys of the vocabulary; `base` names one
  other style it starts from (one level: a base has no base of its own).

  ```yaml
  fili:
    styles: "[[Styles]]"
    define:
      late: { color: red, weight: bold }
      boxed: { fill: yellow, padding: m, radius: s }
      warning: { base: boxed, fill: "#ffd6cc" }
  ```

- **Shared style sheet**: `fili.styles` links one or more notes (an Obsidian link, so it follows the vault when it moves)
  whose own `fili.define` is read. A style sheet is an ordinary note: its body may show and explain the styles.
- **Order**, the first one that defines a key winning: the keys written on the element, its styles (the document's
  `fili.define`, then the style sheets in their order, then the built-in styles), the defaults.
- **Built-in styles**, always known, defined by the renderer for the theme: `important`, `muted`, `boxed`, `quiet`
  (no margins), `caption`. A document or a style sheet may redefine them.
- **Missing style**: ignored; the text shows as if the style were not there. Content never depends on a style.
- **Names**: lowercase letters, digits and `-`, starting with a letter; `x-<program>-…` for styles an application keeps
  for itself.
- **Not CSS**: no selectors, no cascade between elements, no style applying by itself to every heading or table. A style
  only acts where `.name` is written (block, region, table, span), with the keys allowed there.
- **Self-contained copy**: a document that uses a shared style sheet loses those looks when copied alone elsewhere (its
  text is untouched). `fili-layout inline FILE` copies the styles it uses into its own `fili.define`
  and removes the links to the style sheets it found.
- **Interfaces** offer the styles first (a "Style" menu listing the styles known to the document, and "New Style from
  Selection"); direct keys stay possible for a one-off.
- **HTML export**: a style becomes a CSS class (`fili-late`), its keys the rules of that class.

## Vocabulary

### Sizes

Spacing is named, relative to the body text size, so it means the same on a screen, on paper and at any zoom:

| Name | `none` | `xs` | `s` | `m` | `l` | `xl` |
|---|---|---|---|---|---|---|
| Size | 0 | 0.25 em | 0.5 em | 1 em | 1.5 em | 2.5 em |

### Colours

A colour is either:

- a **hue** of the theme by name: `gray`, `red`, `orange`, `yellow`, `green`, `cyan`, `blue`, `magenta`; the renderer
  picks the shade for the theme (dark, light, print), as `FiliChip` does, so it stays readable everywhere;
- an **exact colour** `#rrggbb` (or `#rrggbbaa`), shown as written in every theme;
- `none`.

Interfaces offer the hues first and an exact colour after them. A renderer may raise the contrast of an exact text colour
that would be unreadable on the background (it never changes what is written).

### Keys of a block or a region

| Key | Values | Screen | Paper |
|---|---|---|---|
| `width` | `text` (default), `wide`, `full`, or `N%` of the text column | yes | yes |
| `align` | `left`, `center`, `right`: where a narrower block sits | yes | yes |
| `text` | `left`, `center`, `right`, `justify`: its lines | yes | yes |
| `float` | `left`, `right`, `none`: the blocks after it run beside it | beside, see below | true wrap |
| `margin` | 1, 2 or 4 sizes (all; vertical,horizontal; top,right,bottom,left) | yes | yes |
| `margin.top` … `.left` | one size | yes | yes |
| `padding` | as `margin`, inside the fill and border | yes | yes |
| `fill` | a colour | yes | yes |
| `border` | `none`, `thin`, `thick`, optionally `,`colour | yes | yes |
| `radius` | `none`, `s`, `m` | yes | yes |
| `pin` | `top`, `bottom`: stays visible while the document scrolls | yes | ignored |
| `show` | `all` (default), `screen`, `print` | yes | yes |
| `break` | `page`, `column`: starts on a new page or column | a rule | yes |
| `keep` | `next` (same page as the next block), `whole` (not split) | ignored | yes |
| `clear` | `left`, `right`, `both`: starts below the floats of that side | yes | yes |

`float` works as on the web, on a screen as on paper: the floating block sits on its side, the lines of the blocks
after it run beside it and, once past its bottom, go back to the full width, in the middle of a paragraph if need be.
`float=none` on a block (or `clear` on a later one: `clear=left|right|both`) makes it start below the floats.

### Keys of a region only

| Key | Values |
|---|---|
| `columns` | 1 to 4 (screens narrower than the columns stack them) |
| `gap` | a size between columns |

### Keys of a table

Cells are named like a spreadsheet's: column letter, row number, the header being row 1 (`A1` is the first header cell,
`B3` the second cell of the second body row). A range is `A2:C2`.

| Key | Values |
|---|---|
| `cols` | widths of the columns, `N%` or `auto` each: `cols=40%,auto,auto` |
| `merge` | ranges merged into one cell: `merge=A2:C2,D3:D5`. The text lives in the first cell; the others are empty in the Markdown |
| `fill.<colour>` | cells or ranges with that background: `fill.yellow=A2:B2,C4`, `fill.#ffcc00=D2` |

A reference outside the table (the table lost rows in another editor) is ignored and dropped at the next save of the
table by a Fili application. Rows and columns moved inside Fili carry their merges and fills with them.

### Keys of the page (front matter `fili`)

| Key | Values |
|---|---|
| `width` | `text` (default), `wide`, `full` |
| `page` | `a4`, `a5`, `letter`, `legal` (paper only) |
| `orientation` | `portrait`, `landscape` |
| `margin` | 1, 2 or 4 of `s`, `m`, `l`, `xl` (paper margins) |
| `header`, `footer` | a short text; `{page}`, `{pages}`, `{title}`, `{date}` are replaced |
| `columns`, `gap` | as for a region, for the whole document |
| `styles` | links to style sheets (see Styles) |
| `define` | the styles of this document (see Styles) |

## Readers and writers

Three levels; an application says which one it reaches in its documentation.

1. **Keep**: edits Markdown without losing annotations (every Fili application that writes Markdown).
2. **Screen**: shows the keys marked "screen" (Carnet, Facteur's composer).
3. **Paper**: shows the keys marked "paper" (printing and PDF export, later the layout application).

A writer:

- writes an annotation only when something differs from the default, and removes it when it becomes empty;
- never writes HTML in the content to obtain a presentation;
- leaves the text of the blocks alone when only the presentation changes.

A reader:

- ignores keys and values it does not know, and a malformed annotation (it stays in the document as a comment);
- clamps what it cannot honour (a `columns=4` on a narrow screen, a `float` in a table cell) without failing.

## Example

```markdown
---
title: Garden
fili:
  width: wide
  define:
    late: { color: red, weight: bold }
---

# Garden

<!-- fili: float=right width=35% margin=0,0,m,l radius=s -->
![[pear-tree.jpg]]

The pear tree was planted <!--fili: .late-->late<!--/fili-->, in March. It needs water every second day until June.

<!-- fili: .boxed -->
> [!note] Remember
> Prune after the harvest.

<!-- fili: cols=50%,auto merge=A4:B4 fill.green=A2:B2 -->
| Plant          | Water  |
| -------------- | ------ |
| Pear           | 2 days |
| Fig            | 4 days |
| Rest in winter |        |
```

GitHub or Obsidian show the same note with the image above the paragraph, a plain word, a plain callout and a plain table.

## Implementation

- Reading and writing: a library of its own, `fili-layout` (Rust, no interface, no Qt), usable by any program: blocks with
  their annotations and spans, page settings, round trip byte for byte for an unchanged document. It comes with a command
  (`fili-layout check FILE` for malformed annotations and references outside a table, `fili-layout html FILE` for an
  HTML page with its CSS, `fili-layout json FILE` for the parsed document, `fili-layout inline FILE` for a self-contained copy;
  a C interface for programs not in Rust comes later).
  This specification lives in its repository (`SPEC.md`).
- Screen: the kit `fili-ui` uses the library and its editor (`FiliBlockEditor`, `FiliBlockRow`) honours the screen keys;
  tables first (merges, fills, widths), then float, spans, regions with columns, then width, margin, padding, fill, border,
  then `pin` and nested regions.
- Paper: later, with the printing plan; a composition engine (Typst is the candidate, to be weighed) rather than the
  editor's column of blocks.
- Carnet's tables, not yet published, move from their trailing `<!-- fili-table … -->` comment to this format before
  their first release.
