//! The problems of meaning in a document: unknown keys and values, keys out of place, missing styles, table references
//! outside the table. Reading problems (malformed annotations) are already in `Document::diagnostics`.

use crate::annotation::Item;
use crate::document::{BlockKind, Diagnostic, Document, Severity};
use crate::style::{self, Pairs};
use crate::vocab::{self, Cell, Context};

/// Every problem of the document, reading problems included, in the order of the source.
pub fn check(doc: &Document) -> Vec<Diagnostic> {
    let mut out = doc.diagnostics.clone();
    let mut add = |line: usize, column: usize, severity: Severity, message: String| {
        out.push(Diagnostic {
            line,
            column,
            severity,
            message,
        });
    };

    for a in &doc.annotations {
        let Some(ann) = &a.annotation else { continue };
        let ctx = match (a.block, a.region) {
            (_, Some(_)) => Context::Region,
            (Some(b), _) if doc.blocks[b].kind == BlockKind::Table => Context::Table,
            (Some(_), _) => Context::Block,
            _ => continue,
        };
        let line = &doc.source[a.prefix.end..doc.lines[a.line].end];
        let column = |needle: &str| {
            let at = line.find(needle).unwrap_or(0);
            doc.source[doc.lines[a.line].start..a.prefix.end + at]
                .chars()
                .count()
                + 1
        };
        for (severity, message, needle) in check_items(doc, ctx, &ann.items) {
            add(a.line + 1, column(&needle), severity, message);
        }
        if let (Context::Table, Some(b)) = (ctx, a.block) {
            for (message, needle) in check_table(doc, b, &ann.items) {
                add(a.line + 1, column(&needle), Severity::Warning, message);
            }
        }
    }

    for block in &doc.blocks {
        for span in &block.spans {
            let (line, col) = doc.position(span.open.start);
            for (severity, message, _) in check_items(doc, Context::Span, &span.items) {
                add(line, col, severity, message);
            }
            if span.close.is_none() {
                add(
                    line,
                    col,
                    Severity::Note,
                    "span not closed: it ends with its block".into(),
                );
            }
        }
    }

    if let Some(fm) = &doc.front_matter {
        let yaml = &doc.source[fm.yaml.clone()];
        let first = doc.line_of(fm.yaml.start) + 1;
        let line_of = |name: &str| {
            first
                + yaml
                    .lines()
                    .position(|l| l.trim_start().starts_with(&format!("{name}:")))
                    .unwrap_or(0)
        };
        for (key, values) in &doc.page.pairs {
            if !vocab::key_allowed(Context::Page, key) {
                add(
                    line_of(key),
                    1,
                    Severity::Warning,
                    format!("unknown page key `{key}`"),
                );
            } else if let Err(e) = vocab::check_values(Context::Page, key, values) {
                add(line_of(key), 1, Severity::Warning, e);
            }
        }
        for (name, def) in &doc.page.define {
            let line = line_of(name);
            for (message, severity) in check_style(doc, name, &def.pairs, def.base.as_deref()) {
                add(line, 1, severity, message);
            }
        }
    }

    out.sort_by_key(|d| (d.line, d.column));
    out
}

/// The problems of a list of items in `ctx`: with each, the text to point at.
fn check_items(doc: &Document, ctx: Context, items: &[Item]) -> Vec<(Severity, String, String)> {
    let mut out = Vec::new();
    for item in items {
        match item {
            Item::Style { name } => {
                if doc.styles.lookup(name).is_none() {
                    out.push((
                        Severity::Warning,
                        format!("style `.{name}` is not defined, ignored"),
                        format!(".{name}"),
                    ));
                }
            }
            Item::Pair { key, values } => {
                let needle = format!("{key}=");
                if !vocab::key_known(key) {
                    out.push((
                        Severity::Warning,
                        format!("unknown key `{key}`, ignored"),
                        needle,
                    ));
                } else if !vocab::key_allowed(ctx, key) {
                    out.push((
                        Severity::Warning,
                        format!("`{key}` does not apply to {}, ignored", place(ctx)),
                        needle,
                    ));
                } else if let Err(e) = vocab::check_values(ctx, key, values) {
                    out.push((Severity::Warning, format!("{e}, ignored"), needle));
                }
            }
        }
    }
    out
}

fn place(ctx: Context) -> &'static str {
    match ctx {
        Context::Block => "a block",
        Context::Table => "a table",
        Context::Region => "a region",
        Context::Span => "a span",
        Context::Page => "the page",
    }
}

/// References of `merge` and `fill.<colour>` that fall outside the table, and merges that overlap.
fn check_table(doc: &Document, b: usize, items: &[Item]) -> Vec<(String, String)> {
    let Some(shape) = doc.blocks[b].table else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let inside = |c: Cell| c.col < shape.cols && c.row <= shape.rows;
    let mut merges: Vec<(Cell, Cell)> = Vec::new();
    for item in items {
        let Item::Pair { key, values } = item else {
            continue;
        };
        if key != "merge" && !key.starts_with("fill.") {
            continue;
        }
        for v in values {
            let Some((a, z)) = vocab::parse_range(v) else {
                continue;
            };
            if !inside(a) || !inside(z) {
                out.push((
                    format!(
                        "`{v}` is outside the table ({} rows, {} columns), ignored",
                        shape.rows, shape.cols
                    ),
                    v.clone(),
                ));
                continue;
            }
            if key == "merge" {
                let overlaps = merges.iter().any(|(ma, mz)| {
                    a.col <= mz.col && ma.col <= z.col && a.row <= mz.row && ma.row <= z.row
                });
                if a.row == 1 && z.row > 1 {
                    out.push((
                        format!("merge `{v}` joins the header and the body, ignored"),
                        v.clone(),
                    ));
                } else if overlaps {
                    out.push((
                        format!("merge `{v}` overlaps another merge, ignored"),
                        v.clone(),
                    ));
                } else {
                    merges.push((a, z));
                }
            }
        }
    }
    out
}

fn check_style(
    doc: &Document,
    name: &str,
    pairs: &Pairs,
    base: Option<&str>,
) -> Vec<(String, Severity)> {
    let mut out = Vec::new();
    if !style::valid_style_name(name) {
        out.push((
            format!("style name `{name}` is not valid"),
            Severity::Warning,
        ));
    }
    for (key, values) in pairs {
        if !vocab::key_known(key)
            || vocab::key_allowed(Context::Page, key) && !vocab::key_allowed(Context::Block, key)
        {
            out.push((
                format!("style `{name}`: unknown key `{key}`"),
                Severity::Warning,
            ));
            continue;
        }
        let ctx = [
            Context::Span,
            Context::Block,
            Context::Table,
            Context::Region,
        ]
        .into_iter()
        .find(|c| vocab::key_allowed(*c, key) && vocab::check_values(*c, key, values).is_ok());
        if ctx.is_none() {
            let any = [
                Context::Span,
                Context::Block,
                Context::Table,
                Context::Region,
            ]
            .into_iter()
            .find(|c| vocab::key_allowed(*c, key))
            .unwrap();
            if let Err(e) = vocab::check_values(any, key, values) {
                out.push((format!("style `{name}`: {e}"), Severity::Warning));
            }
        }
    }
    if let Some(base) = base {
        match doc.styles.lookup(base) {
            None => out.push((format!("style `{name}`: base `{base}` is not defined"), Severity::Warning)),
            Some((def, _)) if def.base.is_some() => out.push((
                format!("style `{name}`: base `{base}` has a base of its own, which is not used (one level)"),
                Severity::Note,
            )),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn messages(src: &str) -> Vec<String> {
        check(&Document::parse(src))
            .into_iter()
            .map(|d| format!("{}:{} {}", d.line, d.column, d.message))
            .collect()
    }

    #[test]
    fn a_clean_document_has_no_problems() {
        assert!(messages("<!-- fili: .boxed width=40% float=right -->\n![[a.png]]\n\nText <!--fili: color=#ff0000-->red<!--/fili-->\n").is_empty());
    }

    #[test]
    fn keys_values_and_styles() {
        let m = messages(
            "<!-- fili: colour=red width=wide cols=50% .nope float=up -->\nText <!--fili: margin=m-->x<!--/fili-->\n",
        );
        assert_eq!(
            m,
            vec![
                "1:12 unknown key `colour`, ignored",
                "1:34 `cols` does not apply to a block, ignored",
                "1:43 style `.nope` is not defined, ignored",
                "1:49 `float` takes `left`, `right` or `none`, ignored",
                "2:6 `margin` does not apply to a span, ignored",
            ]
        );
    }

    #[test]
    fn table_references() {
        let m = messages(
            "<!-- fili: merge=A2:B2,B2:B3,A1:A2 fill.red=C9 -->\n| a | b |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |\n",
        );
        assert_eq!(m.len(), 3, "{m:?}");
        assert!(m[0].contains("`B2:B3` overlaps"));
        assert!(m[1].contains("`A1:A2` joins the header"));
        assert!(m[2].contains("`C9` is outside the table (3 rows, 2 columns)"));
    }

    #[test]
    fn styles_of_the_front_matter() {
        let m = messages(
            "---\nfili:\n  widht: wide\n  define:\n    a: { color: teal }\n    b: { base: c }\n    d: { base: e }\n    e: { base: boxed, padding: m }\n---\nText\n",
        );
        assert_eq!(
            m,
            vec![
                "3:1 unknown page key `widht`",
                "5:1 style `a`: `color` takes a colour (a hue, #rrggbb or `none`)",
                "6:1 style `b`: base `c` is not defined",
                "7:1 style `d`: base `e` has a base of its own, which is not used (one level)",
            ]
        );
    }
}
