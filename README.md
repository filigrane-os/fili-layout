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
- Library (`fili-layout` crate, Rust, no interface toolkit): reads a document with its page settings, blocks, regions,
  spans and styles, each pointing at its bytes; rewrites one annotation and leaves every other byte alone; checks; exports
  HTML. It also edits page settings, styles and spans, and refuses an edit that would break the Markdown or the YAML.
  A C interface comes later.
- Command:

  ```sh
  fili-layout check NOTE.md…     # malformed annotations, unknown keys, missing styles, cells outside a table
  fili-layout json NOTE.md       # the parsed document
  fili-layout html NOTE.md -o NOTE.html
  fili-layout inline NOTE.md -o COPY.md   # self-contained copy: styles of its style sheets become its own
  ```

  Build with `make` (`make test` for the tests, `make install PREFIX=~/.local` to install).

In Rust:

```rust
let doc = fili_layout::Document::parse(&source);
for block in &doc.blocks {
    println!("{:?} {:?}", block.kind, block.keys); // keys with styles resolved
}
let source = doc.with_block_items(0, &[fili_layout::Item::pair("width", &["wide"])]);
```

Made for [Filigrane](https://github.com/filigrane-os) (Carnet, Facteur, a future layout application), usable by any
program that reads or writes Markdown.

## License

Dual-licensed under the [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) license, at your option.
