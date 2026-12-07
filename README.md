# Fili Layout

Presentation for Markdown documents that stays out of the way: widths, margins, padding, colours (theme hues or exact),
floats, merged table cells, coloured text, named styles and page settings, written as HTML comments and front matter
keys that every other Markdown reader ignores. The text stays plain Markdown (CommonMark, GitHub tables, Obsidian
conventions); removing every annotation loses no content.

```markdown
<!-- fili: float=right width=35% radius=s -->
![[pear-tree.jpg]]

The pear tree was planted <!--fili: .late-->late<!--/fili-->, in March.
```

- [`SPEC.md`](SPEC.md): the format (draft, open for review).
- Library (to come): reading and writing in Rust, without any interface toolkit, byte for byte round trip of what did not
  change; a `fili-layout` command (`check`, `html`, `json`, `inline`) and a C interface for other languages.

Made for [Filigrane](https://github.com/filigrane-os) (Carnet, Facteur, a future layout application), usable by any
program that reads or writes Markdown.

## License

Dual-licensed under the [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) license, at your option.
