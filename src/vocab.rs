//! The vocabulary of SPEC.md: which keys exist where, and which values they take.

use serde::Serialize;

/// Where a set of keys applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Context {
    Block,
    Table,
    Region,
    Span,
    Page,
}

/// Keys in the order a writer puts them. A `*` stands for any colour (`fill.*`).
const ORDER: &[&str] = &[
    "width",
    "align",
    "text",
    "float",
    "margin",
    "margin.top",
    "margin.right",
    "margin.bottom",
    "margin.left",
    "padding",
    "padding.top",
    "padding.right",
    "padding.bottom",
    "padding.left",
    "fill",
    "border",
    "radius",
    "pin",
    "show",
    "break",
    "keep",
    "clear",
    "columns",
    "gap",
    "cols",
    "merge",
    "fill.*",
    "color",
    "font",
    "size",
    "weight",
];

const BLOCK: &[&str] = &[
    "width",
    "align",
    "text",
    "float",
    "margin",
    "margin.top",
    "margin.right",
    "margin.bottom",
    "margin.left",
    "padding",
    "padding.top",
    "padding.right",
    "padding.bottom",
    "padding.left",
    "fill",
    "border",
    "radius",
    "pin",
    "show",
    "break",
    "keep",
    "clear",
];
const REGION: &[&str] = &["columns", "gap"];
const TABLE: &[&str] = &["cols", "merge"];
const SPAN: &[&str] = &["color", "fill", "font", "size", "weight"];
const PAGE: &[&str] = &[
    "width",
    "page",
    "orientation",
    "margin",
    "header",
    "footer",
    "columns",
    "gap",
    "styles",
    "define",
];

pub const HUES: &[&str] = &[
    "gray", "red", "orange", "yellow", "green", "cyan", "blue", "magenta",
];
pub const SIZES: &[&str] = &["none", "xs", "s", "m", "l", "xl"];

/// The styles every renderer knows.
pub const BUILT_IN_STYLES: &[(&str, &[(&str, &str)])] = &[
    ("important", &[("color", "red"), ("weight", "bold")]),
    ("muted", &[("color", "gray")]),
    (
        "boxed",
        &[("fill", "gray"), ("padding", "m"), ("radius", "s")],
    ),
    ("quiet", &[("margin", "none")]),
    (
        "caption",
        &[("text", "center"), ("color", "gray"), ("size", "s")],
    ),
];

pub fn key_rank(key: &str) -> usize {
    if key.starts_with("x-") {
        return ORDER.len() + 1;
    }
    let pattern = if key.starts_with("fill.") {
        "fill.*"
    } else {
        key
    };
    ORDER
        .iter()
        .position(|k| *k == pattern)
        .unwrap_or(ORDER.len())
}

/// Whether `key` belongs to the vocabulary of `ctx` (extension keys always do).
pub fn key_allowed(ctx: Context, key: &str) -> bool {
    if key.starts_with("x-") {
        return true;
    }
    match ctx {
        Context::Block => BLOCK.contains(&key),
        Context::Region => BLOCK.contains(&key) || REGION.contains(&key),
        Context::Table => BLOCK.contains(&key) || TABLE.contains(&key) || is_fill_colour_key(key),
        Context::Span => SPAN.contains(&key),
        Context::Page => PAGE.contains(&key),
    }
}

/// Whether `key` is known in any context.
pub fn key_known(key: &str) -> bool {
    [
        Context::Block,
        Context::Region,
        Context::Table,
        Context::Span,
        Context::Page,
    ]
    .iter()
    .any(|c| key_allowed(*c, key))
}

fn is_fill_colour_key(key: &str) -> bool {
    key.strip_prefix("fill.").is_some_and(is_colour)
}

pub fn is_size(v: &str) -> bool {
    v == "0" || SIZES.contains(&v)
}

pub fn is_colour(v: &str) -> bool {
    v == "none" || HUES.contains(&v) || is_hex(v)
}

fn is_hex(v: &str) -> bool {
    v.strip_prefix('#')
        .is_some_and(|h| (h.len() == 6 || h.len() == 8) && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

pub fn percent(v: &str) -> Option<u32> {
    v.strip_suffix('%')?
        .parse()
        .ok()
        .filter(|n| (1..=100).contains(n))
}

/// A cell of a table: column from 0, row from 1 (row 1 is the header).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Cell {
    pub col: usize,
    pub row: usize,
}

pub fn parse_cell(v: &str) -> Option<Cell> {
    let letters = v.bytes().take_while(|b| b.is_ascii_uppercase()).count();
    if letters == 0 || letters > 3 {
        return None;
    }
    let row: usize = v[letters..].parse().ok().filter(|r| *r >= 1)?;
    if !v[letters..].bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let col = v[..letters]
        .bytes()
        .fold(0usize, |acc, b| acc * 26 + (b - b'A' + 1) as usize)
        - 1;
    Some(Cell { col, row })
}

pub fn cell_name(cell: Cell) -> String {
    let mut n = cell.col + 1;
    let mut letters = Vec::new();
    while n > 0 {
        let r = (n - 1) % 26;
        letters.push(b'A' + r as u8);
        n = (n - 1) / 26;
    }
    letters.reverse();
    format!("{}{}", String::from_utf8(letters).unwrap(), cell.row)
}

/// A cell or a range `A2:C2`, as the first and last cell (sorted).
pub fn parse_range(v: &str) -> Option<(Cell, Cell)> {
    let (a, b) = match v.split_once(':') {
        Some((a, b)) => (parse_cell(a)?, parse_cell(b)?),
        None => {
            let c = parse_cell(v)?;
            (c, c)
        }
    };
    Some((
        Cell {
            col: a.col.min(b.col),
            row: a.row.min(b.row),
        },
        Cell {
            col: a.col.max(b.col),
            row: a.row.max(b.row),
        },
    ))
}

/// Checks the values of a key allowed in `ctx`; `Err` says what is expected.
pub fn check_values(ctx: Context, key: &str, values: &[String]) -> Result<(), String> {
    let one = |ok: &dyn Fn(&str) -> bool, what: &str| -> Result<(), String> {
        if values.len() == 1 && ok(&values[0]) {
            Ok(())
        } else {
            Err(format!("`{key}` takes {what}"))
        }
    };
    let each = |ok: &dyn Fn(&str) -> bool, what: &str| -> Result<(), String> {
        if !values.is_empty() && values.iter().all(|v| ok(v)) {
            Ok(())
        } else {
            Err(format!("`{key}` takes {what}"))
        }
    };
    let of = |set: &'static [&'static str]| move |v: &str| set.contains(&v);
    if key.starts_with("x-") {
        return Ok(());
    }
    match (ctx, key) {
        (Context::Page, "width") => one(&of(&["text", "wide", "full"]), "`text`, `wide` or `full`"),
        (_, "width") => one(
            &|v| ["text", "wide", "full"].contains(&v) || percent(v).is_some(),
            "`text`, `wide`, `full` or N%",
        ),
        (_, "align") => one(
            &of(&["left", "center", "right"]),
            "`left`, `center` or `right`",
        ),
        (_, "text") => one(
            &of(&["left", "center", "right", "justify"]),
            "`left`, `center`, `right` or `justify`",
        ),
        (_, "float") => one(&of(&["left", "right", "none"]), "`left`, `right` or `none`"),
        (Context::Page, "margin") => {
            if matches!(values.len(), 1 | 2 | 4)
                && values
                    .iter()
                    .all(|v| ["s", "m", "l", "xl"].contains(&v.as_str()))
            {
                Ok(())
            } else {
                Err("`margin` of a page takes 1, 2 or 4 of `s`, `m`, `l`, `xl`".into())
            }
        }
        (_, "margin" | "padding") => {
            if matches!(values.len(), 1 | 2 | 4) && values.iter().all(|v| is_size(v)) {
                Ok(())
            } else {
                Err(format!(
                    "`{key}` takes 1, 2 or 4 sizes (`none`, `xs`, `s`, `m`, `l`, `xl`)"
                ))
            }
        }
        (_, k) if k.starts_with("margin.") || k.starts_with("padding.") => one(&is_size, "a size"),
        (Context::Span, "fill") | (_, "color") => {
            one(&is_colour, "a colour (a hue, #rrggbb or `none`)")
        }
        (_, "fill") => one(&is_colour, "a colour (a hue, #rrggbb or `none`)"),
        (_, "border") => {
            let style_ok = values
                .first()
                .is_some_and(|v| ["none", "thin", "thick"].contains(&v.as_str()));
            let colour_ok = values.get(1).is_none_or(|v| is_colour(v));
            if style_ok && colour_ok && values.len() <= 2 {
                Ok(())
            } else {
                Err("`border` takes `none`, `thin` or `thick`, then optionally a colour".into())
            }
        }
        (_, "radius") => one(&of(&["none", "s", "m"]), "`none`, `s` or `m`"),
        (_, "pin") => one(&of(&["top", "bottom"]), "`top` or `bottom`"),
        (_, "show") => one(
            &of(&["all", "screen", "print"]),
            "`all`, `screen` or `print`",
        ),
        (_, "break") => one(&of(&["page", "column"]), "`page` or `column`"),
        (_, "keep") => one(&of(&["next", "whole"]), "`next` or `whole`"),
        (_, "clear") => one(&of(&["left", "right", "both"]), "`left`, `right` or `both`"),
        (_, "columns") => one(&of(&["1", "2", "3", "4"]), "1 to 4"),
        (_, "gap") => one(&is_size, "a size"),
        (_, "cols") => each(
            &|v| v == "auto" || percent(v).is_some(),
            "N% or `auto` for each column",
        ),
        (_, "merge") => each(
            &|v| v.contains(':') && parse_range(v).is_some(),
            "ranges such as A2:C2",
        ),
        (_, k) if k.starts_with("fill.") => each(
            &|v| parse_range(v).is_some(),
            "cells or ranges such as A2:B2,C4",
        ),
        (_, "font") => one(&of(&["serif", "sans", "mono"]), "`serif`, `sans` or `mono`"),
        (_, "size") => one(
            &of(&["xs", "s", "m", "l", "xl"]),
            "`xs`, `s`, `m`, `l` or `xl`",
        ),
        (_, "weight") => one(
            &of(&["light", "normal", "medium", "bold"]),
            "`light`, `normal`, `medium` or `bold`",
        ),
        (_, "page") => one(
            &of(&["a4", "a5", "letter", "legal"]),
            "`a4`, `a5`, `letter` or `legal`",
        ),
        (_, "orientation") => one(&of(&["portrait", "landscape"]), "`portrait` or `landscape`"),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_and_ranges() {
        assert_eq!(parse_cell("A1"), Some(Cell { col: 0, row: 1 }));
        assert_eq!(parse_cell("AB12"), Some(Cell { col: 27, row: 12 }));
        assert_eq!(parse_cell("a1"), None);
        assert_eq!(parse_cell("A0"), None);
        assert_eq!(cell_name(Cell { col: 27, row: 12 }), "AB12");
        assert_eq!(
            parse_range("C4:A2"),
            Some((Cell { col: 0, row: 2 }, Cell { col: 2, row: 4 }))
        );
    }

    #[test]
    fn contexts() {
        assert!(key_allowed(Context::Table, "fill.#ffcc00"));
        assert!(!key_allowed(Context::Block, "fill.yellow"));
        assert!(key_allowed(Context::Region, "columns"));
        assert!(!key_allowed(Context::Block, "columns"));
        assert!(key_allowed(Context::Span, "x-app.thing"));
        assert!(!key_allowed(Context::Span, "margin"));
    }

    #[test]
    fn values() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(check_values(Context::Block, "margin", &v(&["0", "0", "m", "m"])).is_ok());
        assert!(check_values(Context::Block, "margin", &v(&["0", "m", "m"])).is_err());
        assert!(check_values(Context::Block, "width", &v(&["40%"])).is_ok());
        assert!(check_values(Context::Block, "width", &v(&["140%"])).is_err());
        assert!(check_values(Context::Block, "border", &v(&["thin", "#ff000080"])).is_ok());
        assert!(check_values(Context::Span, "color", &v(&["teal"])).is_err());
        assert!(check_values(Context::Table, "merge", &v(&["A2:C2", "D3:D5"])).is_ok());
        assert!(check_values(Context::Table, "merge", &v(&["A2"])).is_err());
    }
}
