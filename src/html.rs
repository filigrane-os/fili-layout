//! HTML export: the document rendered by comrak, blocks and regions wrapped in elements carrying their keys, spans turned
//! into `<span>`, tables with merges and fills built by hand, styles as CSS classes (`fili-late`).

use std::fmt::Write as _;
use std::ops::Range;

use comrak::{Options, markdown_to_html};

use crate::annotation::{Item, Kind};
use crate::document::{BlockKind, Document, split_row};
use crate::style::Pairs;
use crate::vocab::{self, Cell, Context, HUES};

fn options() -> Options<'static> {
    let mut o = Options::default();
    o.extension.table = true;
    o.extension.strikethrough = true;
    o.extension.tasklist = true;
    o.extension.autolink = true;
    o.extension.footnotes = true;
    o.extension.highlight = true;
    o.extension.alerts = true;
    o.extension.wikilinks_title_after_pipe = true;
    o.extension.front_matter_delimiter = Some("---".into());
    o.render.r#unsafe = true;
    o
}

fn size(v: &str) -> &'static str {
    match v {
        "xs" => "0.25em",
        "s" => "0.5em",
        "m" => "1em",
        "l" => "1.5em",
        "xl" => "2.5em",
        _ => "0",
    }
}

fn colour(v: &str, fill: bool) -> String {
    if v == "none" {
        "transparent".into()
    } else if HUES.contains(&v) {
        format!("var(--fili-{v}{})", if fill { "-fill" } else { "" })
    } else {
        v.to_string()
    }
}

fn sizes(values: &[String]) -> String {
    values.iter().map(|v| size(v)).collect::<Vec<_>>().join(" ")
}

/// CSS declarations and extra classes for the keys of a block, a table or a region.
fn block_css(keys: &Pairs, out: &mut String, classes: &mut Vec<String>) {
    for (k, v) in keys {
        let one = v[0].as_str();
        match k.as_str() {
            "width" => match one {
                "wide" => classes.push("fili-wide".into()),
                "full" => classes.push("fili-full".into()),
                "text" => {}
                p => _ = write!(out, "width:{p};"),
            },
            "align" => out.push_str(match one {
                "center" => "margin-left:auto;margin-right:auto;",
                "right" => "margin-left:auto;margin-right:0;",
                _ => "margin-left:0;margin-right:auto;",
            }),
            "text" => _ = write!(out, "text-align:{one};"),
            "float" if one == "none" => out.push_str("float:none;clear:both;"),
            "float" => _ = write!(out, "float:{one};"),
            "margin" | "padding" => _ = write!(out, "{k}:{};", sizes(v)),
            k if k.starts_with("margin.") || k.starts_with("padding.") => {
                _ = write!(out, "{}:{};", k.replace('.', "-"), size(one));
            }
            "fill" => _ = write!(out, "background:{};", colour(one, true)),
            "border" => match one {
                "none" => out.push_str("border:none;"),
                w => {
                    let c = v
                        .get(1)
                        .map_or("var(--fili-border)".to_string(), |c| colour(c, false));
                    _ = write!(
                        out,
                        "border:{} solid {c};",
                        if w == "thick" { "2px" } else { "1px" }
                    );
                }
            },
            "radius" => {
                _ = write!(
                    out,
                    "border-radius:{};",
                    match one {
                        "s" => "4px",
                        "m" => "8px",
                        _ => "0",
                    }
                )
            }
            "pin" => {
                _ = write!(
                    out,
                    "position:sticky;{one}:0;z-index:1;background:var(--fili-bg);"
                )
            }
            "show" if one != "all" => classes.push(format!("fili-{one}")),
            "break" => {
                _ = write!(out, "break-before:{one};");
                classes.push(format!("fili-break-{one}"));
            }
            "keep" if one == "next" => out.push_str("break-after:avoid;"),
            "keep" => out.push_str("break-inside:avoid;"),
            "clear" => _ = write!(out, "clear:{one};"),
            "columns" => _ = write!(out, "column-count:{one};"),
            "gap" => _ = write!(out, "column-gap:{};", size(one)),
            _ => {}
        }
    }
}

fn span_css(keys: &Pairs, out: &mut String) {
    for (k, v) in keys {
        let one = v[0].as_str();
        match k.as_str() {
            "color" => _ = write!(out, "color:{};", colour(one, false)),
            "fill" => _ = write!(out, "background:{};", colour(one, true)),
            "font" => _ = write!(out, "font-family:var(--fili-{one});"),
            "size" => {
                _ = write!(
                    out,
                    "font-size:{};",
                    match one {
                        "xs" => "0.75em",
                        "s" => "0.875em",
                        "l" => "1.25em",
                        "xl" => "1.5em",
                        _ => "1em",
                    }
                )
            }
            "weight" => {
                _ = write!(
                    out,
                    "font-weight:{};",
                    match one {
                        "light" => 300,
                        "medium" => 500,
                        "bold" => 700,
                        _ => 400,
                    }
                )
            }
            _ => {}
        }
    }
}

fn styles_of(items: &[Item]) -> Vec<&str> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Style { name } => Some(name.as_str()),
            _ => None,
        })
        .collect()
}

/// The keys an element sets itself, as inline CSS: its own keys, or every resolved key when several styles meet (so
/// that the later style wins whatever the order of the classes in the style sheet).
fn own_keys(doc: &Document, ctx: Context, items: &[Item], resolved: &Pairs) -> Pairs {
    if styles_of(items).len() > 1 {
        return resolved.clone();
    }
    let own: Vec<Item> = items
        .iter()
        .filter(|i| matches!(i, Item::Pair { .. }))
        .cloned()
        .collect();
    doc.styles.resolve(ctx, &own)
}

fn attributes(base: &str, styles: &[&str], extra: Vec<String>, css: &str) -> String {
    let mut classes = vec![base.to_string()];
    classes.extend(styles.iter().map(|s| format!("fili-{s}")));
    classes.extend(extra);
    let mut out = format!(" class=\"{}\"", classes.join(" "));
    if !css.is_empty() {
        _ = write!(out, " style=\"{css}\"");
    }
    out
}

fn block_attributes(doc: &Document, ctx: Context, items: &[Item], resolved: &Pairs) -> String {
    let mut css = String::new();
    let mut extra = Vec::new();
    let mut keys = own_keys(doc, ctx, items, resolved);
    keys.retain(|(k, _)| k != "cols" && k != "merge" && !k.starts_with("fill."));
    block_css(&keys, &mut css, &mut extra);
    // Classes that come from a style's keys (wide, print…) are needed whatever the inline CSS says.
    block_css(resolved, &mut String::new(), &mut extra);
    extra.dedup();
    let base = if ctx == Context::Region {
        "fili-b fili-region"
    } else {
        "fili-b"
    };
    attributes(base, &styles_of(items), extra, &css)
}

fn span_open(doc: &Document, items: &[Item], resolved: &Pairs) -> String {
    let mut css = String::new();
    span_css(&own_keys(doc, Context::Span, items, resolved), &mut css);
    format!(
        "<span{}>",
        attributes("fili-s", &styles_of(items), Vec::new(), &css)
    )
}

/// Applies `(range, text)` edits to `src`; edits are sorted by start, keeping their order at the same start.
fn apply(src: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    edits.sort_by_key(|(r, _)| r.start);
    let mut out = String::with_capacity(src.len() + edits.len() * 32);
    let mut at = 0;
    for (r, text) in edits {
        if r.start < at {
            continue;
        }
        out.push_str(&src[at..r.start]);
        out.push_str(&text);
        at = r.end;
    }
    out.push_str(&src[at..]);
    out
}

/// The span edits of block `b`, offsets made relative to `base`.
fn span_edits(doc: &Document, b: usize, base: usize) -> Vec<(Range<usize>, String)> {
    let block = &doc.blocks[b];
    let mut edits = Vec::new();
    for s in &block.spans {
        edits.push((
            s.open.start - base..s.open.end - base,
            span_open(doc, &s.items, &s.keys),
        ));
        if let Some(c) = &s.close {
            edits.push((c.start - base..c.end - base, "</span>".into()));
        }
    }
    let unclosed = block.spans.iter().filter(|s| s.close.is_none()).count();
    if unclosed > 0 {
        let end = block.range.end - base;
        edits.push((end..end, "</span>".repeat(unclosed)));
    }
    edits
}

fn inline(md: &str, o: &Options) -> String {
    let html = markdown_to_html(md, o);
    let html = html.trim();
    let html = html
        .strip_prefix("<p>")
        .and_then(|h| h.strip_suffix("</p>"))
        .unwrap_or(html);
    html.replace('\n', " ")
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A table with its merges, fills and column widths, as one HTML block with no blank line.
fn table(doc: &Document, b: usize, o: &Options) -> String {
    let block = &doc.blocks[b];
    let shape = block.table.unwrap();
    let text = apply(
        &doc.source[block.range.clone()],
        span_edits(doc, b, block.range.start),
    );
    let lines: Vec<&str> = text.lines().collect();
    let aligns: Vec<&str> = split_row(lines.get(1).copied().unwrap_or(""))
        .iter()
        .map(|c| match (c.starts_with(':'), c.ends_with(':')) {
            (true, true) => "center",
            (false, true) => "right",
            (true, false) => "left",
            _ => "",
        })
        .collect();
    let inside = |c: Cell| c.col < shape.cols && c.row <= shape.rows;
    // Spans: (first cell) -> (cols, rows); covered cells are skipped.
    let mut merges: Vec<(Cell, Cell)> = Vec::new();
    let mut fills: Vec<(Cell, Cell, String)> = Vec::new();
    let mut cols: Vec<String> = Vec::new();
    for (k, v) in &block.keys {
        if k == "merge" {
            for r in v.iter().filter_map(|r| vocab::parse_range(r)) {
                let overlaps = merges.iter().any(|(a, z)| {
                    r.0.col <= z.col && a.col <= r.1.col && r.0.row <= z.row && a.row <= r.1.row
                });
                if inside(r.0) && inside(r.1) && !(r.0.row == 1 && r.1.row > 1) && !overlaps {
                    merges.push(r);
                }
            }
        } else if let Some(c) = k.strip_prefix("fill.") {
            for r in v.iter().filter_map(|r| vocab::parse_range(r)) {
                fills.push((r.0, r.1, colour(c, true)));
            }
        } else if k == "cols" {
            cols = v.clone();
        }
    }
    let mut out = format!(
        "<div{}>\n<table>\n",
        block_attributes(doc, Context::Table, &block.items, &block.keys)
    );
    if !cols.is_empty() {
        out.push_str("<colgroup>");
        for c in &cols {
            if c == "auto" {
                out.push_str("<col>");
            } else {
                _ = write!(out, "<col style=\"width:{c}\">");
            }
        }
        out.push_str("</colgroup>\n");
    }
    for row in 1..=shape.rows {
        let line = if row == 1 {
            lines.first()
        } else {
            lines.get(row)
        };
        let cells = split_row(line.copied().unwrap_or(""));
        let tag = if row == 1 { "th" } else { "td" };
        if row == 2 {
            out.push_str("<tbody>\n");
        }
        out.push_str(if row == 1 { "<thead>\n<tr>" } else { "<tr>" });
        for col in 0..shape.cols {
            let cell = Cell { col, row };
            if merges.iter().any(|(a, z)| {
                *a != cell && a.col <= col && col <= z.col && a.row <= row && row <= z.row
            }) {
                continue;
            }
            _ = write!(out, "<{tag}");
            if let Some((a, z)) = merges.iter().find(|(a, _)| *a == cell) {
                if z.col > a.col {
                    _ = write!(out, " colspan=\"{}\"", z.col - a.col + 1);
                }
                if z.row > a.row {
                    _ = write!(out, " rowspan=\"{}\"", z.row - a.row + 1);
                }
            }
            let mut css = String::new();
            if let Some(a) = aligns.get(col).filter(|a| !a.is_empty()) {
                _ = write!(css, "text-align:{a};");
            }
            if let Some((_, _, c)) = fills
                .iter()
                .rev()
                .find(|(a, z, _)| a.col <= col && col <= z.col && a.row <= row && row <= z.row)
            {
                _ = write!(css, "background:{c};");
            }
            if !css.is_empty() {
                _ = write!(out, " style=\"{css}\"");
            }
            _ = write!(
                out,
                ">{}</{tag}>",
                inline(cells.get(col).map_or("", |c| c.as_str()), o)
            );
        }
        out.push_str(if row == 1 {
            "</tr>\n</thead>\n"
        } else {
            "</tr>\n"
        });
    }
    if shape.rows > 1 {
        out.push_str("</tbody>\n");
    }
    out.push_str("</table>\n</div>");
    out
}

const IMAGES: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "svg", "avif", "bmp"];

/// An Obsidian image embed alone on its line (`![[photo.jpg|300]]`) as an `<img>`.
fn embed(text: &str) -> Option<String> {
    let inner = text.trim().strip_prefix("![[")?.strip_suffix("]]")?;
    let (target, size) = match inner.split_once('|') {
        Some((t, s)) => (t.trim(), Some(s.trim())),
        None => (inner.trim(), None),
    };
    let ext = target.rsplit('.').next()?.to_ascii_lowercase();
    if !IMAGES.contains(&ext.as_str()) {
        return None;
    }
    let src = target.replace(' ', "%20");
    let mut out = format!("<img src=\"{}\" alt=\"\"", escape(&src));
    if let Some((w, h)) = size
        .and_then(|s| s.split_once('x'))
        .or(size.map(|s| (s, "")))
    {
        if w.bytes().all(|b| b.is_ascii_digit()) && !w.is_empty() {
            _ = write!(out, " width=\"{w}\"");
        }
        if h.bytes().all(|b| b.is_ascii_digit()) && !h.is_empty() {
            _ = write!(out, " height=\"{h}\"");
        }
    }
    out.push('>');
    Some(out)
}

/// The rendered body of the document (without `<html>` and the style sheet).
pub fn body(doc: &Document) -> String {
    let o = options();
    let src = &doc.source;
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for a in &doc.annotations {
        let Some(ann) = &a.annotation else { continue };
        let line = &doc.lines[a.line];
        let top = a.block.is_none_or(|b| doc.blocks[b].depth == 0)
            && !src[a.prefix.clone()].contains('>');
        if !top {
            continue;
        }
        let text = match (ann.kind, a.region) {
            (Kind::Begin, Some(r)) => {
                let region = &doc.regions[r];
                format!(
                    "\n<div{}>\n\n",
                    block_attributes(doc, Context::Region, &region.items, &region.keys)
                )
            }
            (Kind::End, Some(_)) => "\n</div>\n\n".into(),
            _ => "\n".into(),
        };
        edits.push((line.start..line.next, text));
    }
    for (b, block) in doc.blocks.iter().enumerate() {
        let r = block.range.clone();
        let annotated = !block.items.is_empty();
        if block.kind == BlockKind::Table && block.depth == 0 && annotated {
            edits.push((r, table(doc, b, &o)));
            continue;
        }
        let wrap = annotated && block.depth == 0;
        if wrap {
            let attrs = block_attributes(doc, Context::Block, &block.items, &block.keys);
            edits.push((r.start..r.start, format!("<div{attrs}>\n\n")));
        }
        match (block.kind, embed(&src[r.clone()])) {
            (BlockKind::Embed, Some(img)) if block.depth == 0 => edits.push((r.clone(), img)),
            _ => edits.extend(span_edits(doc, b, 0)),
        }
        if wrap {
            edits.push((r.end..r.end, "\n\n</div>\n".into()));
        }
    }
    let md = apply(src, edits);
    markdown_to_html(&md, &o)
}

/// The CSS of the styles a document knows: `.fili-b.fili-<name>` for blocks, `.fili-s.fili-<name>` for spans.
fn style_rules(doc: &Document) -> String {
    let mut out = String::new();
    for name in doc.styles.names() {
        let item = [Item::Style { name: name.clone() }];
        let mut css = String::new();
        let mut extra = Vec::new();
        block_css(
            &doc.styles.resolve(Context::Region, &item),
            &mut css,
            &mut extra,
        );
        if !css.is_empty() {
            _ = writeln!(out, ".fili-b.fili-{name} {{ {css} }}");
        }
        let mut css = String::new();
        span_css(&doc.styles.resolve(Context::Span, &item), &mut css);
        if !css.is_empty() {
            _ = writeln!(out, ".fili-s.fili-{name} {{ {css} }}");
        }
    }
    out
}

const BASE_CSS: &str = include_str!("fili.css");

/// A whole HTML page: the base style sheet, the document's styles, its page settings, then the body.
pub fn page(doc: &Document, title: &str) -> String {
    let mut page_class = vec!["fili-page".to_string()];
    let mut page_css = String::new();
    let mut at_page = String::new();
    for (k, v) in &doc.page_keys {
        let one = v[0].as_str();
        match k.as_str() {
            "width" if one != "text" => page_class.push(format!("fili-page-{one}")),
            "columns" => _ = write!(page_css, "column-count:{one};"),
            "gap" => _ = write!(page_css, "column-gap:{};", size(one)),
            "page" => {
                let orientation = doc
                    .page_keys
                    .iter()
                    .find(|(k, _)| k == "orientation")
                    .map_or("portrait", |(_, v)| v[0].as_str());
                _ = write!(at_page, "size:{} {orientation};", one.to_uppercase());
            }
            "margin" => {
                let m: Vec<&str> = v
                    .iter()
                    .map(|s| match s.as_str() {
                        "s" => "1cm",
                        "l" => "2.5cm",
                        "xl" => "3.5cm",
                        _ => "1.8cm",
                    })
                    .collect();
                _ = write!(at_page, "margin:{};", m.join(" "));
            }
            _ => {}
        }
    }
    let mut out = String::new();
    _ = write!(
        out,
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{}</title>\n<style>\n{BASE_CSS}",
        escape(title)
    );
    if !at_page.is_empty() {
        _ = writeln!(out, "@page {{ {at_page} }}");
    }
    out.push_str(&style_rules(doc));
    _ = write!(
        out,
        "</style>\n</head>\n<body>\n<main class=\"{}\"",
        page_class.join(" ")
    );
    if !page_css.is_empty() {
        _ = write!(out, " style=\"{page_css}\"");
    }
    out.push_str(">\n");
    out.push_str(&body(doc));
    out.push_str("</main>\n</body>\n</html>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_are_wrapped_with_their_keys() {
        let doc = Document::parse(
            "# T\n<!-- fili: float=right width=40% margin=0,0,m,m -->\n![[a b.png|300]]\n\nText\n\n<!-- fili: width=wide -->\n![[c.png]]\nwith text\n",
        );
        let html = body(&doc);
        assert!(html.contains(
            "<div class=\"fili-b\" style=\"width:40%;float:right;margin:0 0 1em 1em;\">\n<img src=\"a%20b.png\" alt=\"\" width=\"300\">"
        ), "{html}");
        assert!(html.contains("<p>Text</p>"));
        assert!(
            html.contains("<div class=\"fili-b fili-wide\">\n<p><a href=\"c.png\""),
            "{html}"
        );
        assert!(!html.contains("fili:"));
    }

    #[test]
    fn spans_become_span_elements() {
        let doc = Document::parse(
            "---\nfili:\n  define:\n    late: { color: red, weight: bold }\n---\nThe **harvest** is <!--fili: .late-->late<!--/fili--> and <!--fili: fill=#ffcc00-->ripe\n",
        );
        let html = body(&doc);
        assert!(
            html.contains("<span class=\"fili-s fili-late\">late</span>"),
            "{html}"
        );
        assert!(
            html.contains("<span class=\"fili-s\" style=\"background:#ffcc00;\">ripe</span>"),
            "{html}"
        );
        let page = page(&doc, "T");
        assert!(
            page.contains(".fili-s.fili-late { color:var(--fili-red);font-weight:700; }"),
            "{page}"
        );
    }

    #[test]
    fn tables_carry_merges_and_fills() {
        let doc = Document::parse(
            "<!-- fili: cols=50%,auto merge=A3:B3 fill.green=A2:B2 -->\n| Plant | Water |\n| :--- | ---: |\n| Pear | 2 days |\n| Rest in *winter* | |\n",
        );
        let html = body(&doc);
        assert!(
            html.contains("<colgroup><col style=\"width:50%\"><col></colgroup>"),
            "{html}"
        );
        assert!(
            html.contains(
                "<td style=\"text-align:left;background:var(--fili-green-fill);\">Pear</td>"
            ),
            "{html}"
        );
        assert!(
            html.contains(
                "<td colspan=\"2\" style=\"text-align:left;\">Rest in <em>winter</em></td></tr>"
            ),
            "{html}"
        );
    }

    #[test]
    fn regions_and_quotes() {
        let doc = Document::parse(
            "<!-- fili: begin columns=2 -->\nA\n\n<!-- fili: break=column -->\nB\n<!-- fili: end -->\n\n> <!-- fili: fill=red -->\n> quoted\n",
        );
        let html = body(&doc);
        assert!(
            html.contains("<div class=\"fili-b fili-region\" style=\"column-count:2;\">"),
            "{html}"
        );
        assert!(
            html.contains(
                "<div class=\"fili-b fili-break-column\" style=\"break-before:column;\">"
            ),
            "{html}"
        );
        assert!(html.contains("<blockquote>"));
        assert!(html.contains("quoted"));
    }

    #[test]
    fn several_styles_inline_the_resolved_keys() {
        let doc = Document::parse("<!-- fili: .boxed .quiet -->\nText\n");
        let html = body(&doc);
        assert!(html.contains("class=\"fili-b fili-boxed fili-quiet\" style=\"margin:0;padding:1em;background:var(--fili-gray-fill);border-radius:4px;\""), "{html}");
    }
}
