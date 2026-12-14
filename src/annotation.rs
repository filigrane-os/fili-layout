//! The annotation grammar of SPEC.md ("Syntax"): block annotations, region bounds and inline spans.

use serde::Serialize;

use crate::vocab;

/// One entry of an annotation: a named style (`.late`) or a key with its values (`margin=0,m`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Item {
    Style { name: String },
    Pair { key: String, values: Vec<String> },
}

impl Item {
    pub fn style(name: &str) -> Item {
        Item::Style {
            name: name.to_string(),
        }
    }

    pub fn pair(key: &str, values: &[&str]) -> Item {
        Item::Pair {
            key: key.to_string(),
            values: values.iter().map(|v| v.to_string()).collect(),
        }
    }
}

/// What a whole-line annotation does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Applies to the next block.
    Block,
    /// Opens a region.
    Begin,
    /// Closes the innermost region.
    End,
}

/// A whole-line annotation: `<!-- fili: [begin|end] items -->`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Annotation {
    pub kind: Kind,
    pub items: Vec<Item>,
}

/// Why an annotation could not be read; `offset` is a byte offset in the text given to the parser.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SyntaxError {
    pub offset: usize,
    pub message: String,
}

pub const SPAN_OPEN: &str = "<!--fili:";
pub const SPAN_CLOSE: &str = "<!--/fili-->";

/// Reads a line (without its container prefix nor its line ending) as a whole-line annotation.
/// `None`: the line is not one (not a Fili comment, or text follows the comment).
/// `Some(Err)`: a Fili comment that does not follow the grammar; readers ignore it.
pub fn parse_line(line: &str) -> Option<Result<Annotation, SyntaxError>> {
    let lead = line.len() - line.trim_start().len();
    let text = line.trim();
    let after_open = text.strip_prefix("<!--")?;
    let ws = after_open.len() - after_open.trim_start().len();
    let after_tag = after_open.trim_start().strip_prefix("fili:")?;
    let close = after_tag.find("-->")?;
    if close + 3 != after_tag.len() {
        return None;
    }
    let body = &after_tag[..close];
    let base = lead + 4 + ws + 5;
    let (kind, rest, skip) = match first_word(body) {
        ("begin", rest, skip) => (Kind::Begin, rest, skip),
        ("end", rest, skip) => (Kind::End, rest, skip),
        _ => (Kind::Block, body, 0),
    };
    Some(
        parse_items(rest, base + skip)
            .map(|items| Annotation { kind, items })
            .and_then(|a| {
                if a.kind == Kind::End && !a.items.is_empty() {
                    Err(SyntaxError {
                        offset: base,
                        message: "`end` takes no keys".into(),
                    })
                } else {
                    Ok(a)
                }
            }),
    )
}

fn first_word(body: &str) -> (&str, &str, usize) {
    let trimmed = body.trim_start();
    let lead = body.len() - trimmed.len();
    let end = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
    (&trimmed[..end], &trimmed[end..], lead + end)
}

/// Reads the items of an annotation or span body. `base` is added to error offsets.
pub fn parse_items(body: &str, base: usize) -> Result<Vec<Item>, SyntaxError> {
    let bytes = body.as_bytes();
    let mut items = Vec::new();
    let mut i = 0;
    let err = |at: usize, message: &str| SyntaxError {
        offset: base + at,
        message: message.to_string(),
    };
    loop {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        if bytes[i] == b'.' {
            let start = i + 1;
            let end = name_end(bytes, start);
            if end == start || !bytes[start].is_ascii_lowercase() {
                return Err(err(i, "a style is `.` and a name starting with a letter"));
            }
            items.push(Item::Style {
                name: body[start..end].to_string(),
            });
            i = end;
        } else {
            let start = i;
            loop {
                let end = name_end(bytes, i);
                if end == i {
                    return Err(err(i, "expected a key"));
                }
                if !(bytes[i].is_ascii_lowercase() || bytes[i] == b'#') {
                    return Err(err(i, "a key name starts with a lowercase letter or `#`"));
                }
                i = end;
                if i < bytes.len() && bytes[i] == b'.' {
                    i += 1;
                } else {
                    break;
                }
            }
            let key = &body[start..i];
            if key.bytes().any(|b| b.is_ascii_uppercase()) {
                return Err(err(start, "keys are lowercase"));
            }
            if i >= bytes.len() || bytes[i] != b'=' {
                return Err(err(i, &format!("expected `=` after `{key}`")));
            }
            i += 1;
            let mut values = Vec::new();
            loop {
                if i < bytes.len() && bytes[i] == b'"' {
                    let mut value = String::new();
                    i += 1;
                    loop {
                        if i >= bytes.len() {
                            return Err(err(i, "unclosed quote"));
                        }
                        match bytes[i] {
                            b'"' => {
                                i += 1;
                                break;
                            }
                            b'\\' if i + 1 < bytes.len() && bytes[i + 1] == b'"' => {
                                value.push('"');
                                i += 2;
                            }
                            _ => {
                                let c = body[i..].chars().next().unwrap();
                                value.push(c);
                                i += c.len_utf8();
                            }
                        }
                    }
                    values.push(value);
                } else {
                    let vstart = i;
                    while i < bytes.len()
                        && !matches!(bytes[i], b',' | b'"' | b'=')
                        && !bytes[i].is_ascii_whitespace()
                    {
                        i += 1;
                    }
                    if i == vstart {
                        return Err(err(i, &format!("expected a value for `{key}`")));
                    }
                    values.push(body[vstart..i].to_string());
                }
                if i < bytes.len() && bytes[i] == b',' {
                    i += 1;
                } else {
                    break;
                }
            }
            if i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                return Err(err(i, "expected a space between two keys"));
            }
            items.push(Item::Pair {
                key: key.to_string(),
                values,
            });
        }
    }
    Ok(items)
}

fn name_end(bytes: &[u8], start: usize) -> usize {
    let mut i = start;
    if i < bytes.len() && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'#') {
        i += 1;
        while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-') {
            i += 1;
        }
    }
    i
}

fn write_value(out: &mut String, value: &str) {
    let plain = !value.is_empty()
        && !value.contains("-->")
        && !value
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, ',' | '"' | '='));
    if plain {
        out.push_str(value);
    } else {
        out.push('"');
        out.push_str(&value.replace('"', "\\\""));
        out.push('"');
    }
}

/// The items in the order a writer uses: styles as given, then keys in the order of the vocabulary, then unknown keys,
/// then extension keys (`x-…`), each group keeping its own order.
pub fn canonical(items: &[Item]) -> Vec<Item> {
    let mut styles: Vec<Item> = items
        .iter()
        .filter(|i| matches!(i, Item::Style { .. }))
        .cloned()
        .collect();
    let mut pairs: Vec<(usize, usize, Item)> = items
        .iter()
        .enumerate()
        .filter_map(|(n, i)| match i {
            Item::Pair { key, .. } => Some((vocab::key_rank(key), n, i.clone())),
            _ => None,
        })
        .collect();
    pairs.sort_by_key(|(rank, n, _)| (*rank, *n));
    styles.extend(pairs.into_iter().map(|(_, _, i)| i));
    styles
}

/// The items written as an annotation body: `.late size=l`, in canonical order.
pub fn write_items(items: &[Item]) -> String {
    let mut out = String::new();
    for item in canonical(items) {
        if !out.is_empty() {
            out.push(' ');
        }
        match item {
            Item::Style { name } => {
                out.push('.');
                out.push_str(&name);
            }
            Item::Pair { key, values } => {
                out.push_str(&key);
                out.push('=');
                for (n, v) in values.iter().enumerate() {
                    if n > 0 {
                        out.push(',');
                    }
                    write_value(&mut out, v);
                }
            }
        }
    }
    out
}

impl Annotation {
    /// The annotation as a writer puts it: `<!-- fili: float=right width=40% -->`.
    pub fn write(&self) -> String {
        let body = write_items(&self.items);
        let head = match self.kind {
            Kind::Block => "",
            Kind::Begin => "begin ",
            Kind::End => "end",
        };
        if body.is_empty() {
            format!("<!-- fili: {} -->", head.trim_end())
        } else {
            format!("<!-- fili: {head}{body} -->")
        }
    }
}

/// The opening comment of a span: `<!--fili: color=red-->`.
pub fn write_span_open(items: &[Item]) -> String {
    format!("{SPAN_OPEN} {}-->", write_items(items))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(line: &str) -> Vec<Item> {
        parse_line(line).unwrap().unwrap().items
    }

    #[test]
    fn reads_styles_and_pairs() {
        assert_eq!(
            items("<!-- fili: .boxed float=right margin=0,0,m,m -->"),
            vec![
                Item::style("boxed"),
                Item::pair("float", &["right"]),
                Item::pair("margin", &["0", "0", "m", "m"])
            ]
        );
    }

    #[test]
    fn reads_dotted_and_colour_keys() {
        assert_eq!(
            items("<!--fili: fill.#ffcc00=A2:B2,C4 x-fili-notes.collapsed=true-->"),
            vec![
                Item::pair("fill.#ffcc00", &["A2:B2", "C4"]),
                Item::pair("x-fili-notes.collapsed", &["true"])
            ]
        );
    }

    #[test]
    fn reads_quoted_values() {
        assert_eq!(
            items(r#"<!-- fili: x-a.b="two words, \"quoted\"" -->"#),
            vec![Item::pair("x-a.b", &["two words, \"quoted\""])]
        );
    }

    #[test]
    fn reads_region_bounds() {
        let a = parse_line("<!-- fili: begin columns=2 gap=l -->")
            .unwrap()
            .unwrap();
        assert_eq!(a.kind, Kind::Begin);
        assert_eq!(a.items.len(), 2);
        assert_eq!(
            parse_line("  <!-- fili: end -->").unwrap().unwrap().kind,
            Kind::End
        );
        assert!(parse_line("<!-- fili: end x=1 -->").unwrap().is_err());
    }

    #[test]
    fn other_lines_are_not_annotations() {
        assert!(parse_line("<!-- a comment -->").is_none());
        assert!(parse_line("<!-- fili: x=1 --> trailing text").is_none());
        assert!(parse_line("text <!-- fili: x=1 -->").is_none());
        assert!(parse_line("<!-- fili: x=1").is_none());
    }

    #[test]
    fn malformed_annotations_are_errors() {
        for bad in [
            "<!-- fili: width -->",
            "<!-- fili: Width=1 -->",
            "<!-- fili: a=\"x -->",
            "<!-- fili: a=1=2 -->",
        ] {
            assert!(parse_line(bad).unwrap().is_err(), "{bad}");
        }
    }

    #[test]
    fn writes_in_vocabulary_order() {
        let a = Annotation {
            kind: Kind::Block,
            items: vec![
                Item::pair("x-app.k", &["v"]),
                Item::pair("margin", &["m"]),
                Item::style("late"),
                Item::pair("width", &["40%"]),
            ],
        };
        assert_eq!(
            a.write(),
            "<!-- fili: .late width=40% margin=m x-app.k=v -->"
        );
    }

    #[test]
    fn written_annotations_read_back() {
        let a = Annotation {
            kind: Kind::Begin,
            items: vec![Item::pair("x-a.t", &["a b", "c\"d", ""])],
        };
        assert_eq!(parse_line(&a.write()).unwrap().unwrap(), a);
        let e = Annotation {
            kind: Kind::End,
            items: vec![],
        };
        assert_eq!(e.write(), "<!-- fili: end -->");
        assert_eq!(parse_line(&e.write()).unwrap().unwrap(), e);
    }
}
