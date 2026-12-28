//! Writing the front matter: page settings, style sheets and style definitions, one entry at a time.
//!
//! The YAML is edited as lines, never dumped again, so the other keys and the comments keep their bytes. Every edit is
//! read back before it is returned: when the result would not say exactly what was asked, or would change another key,
//! the edit is refused and the document stays as it is.

use std::fmt;
use std::ops::Range;

use yaml_rust2::{Yaml, YamlLoader};

use crate::style::{self, Page, StyleDef};

/// Why a document could not be edited as asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditError(pub String);

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EditError {}

pub(crate) fn refuse<T>(message: impl Into<String>) -> Result<T, EditError> {
    Err(EditError(message.into()))
}

/// One change of the `fili` key.
#[derive(Clone, Debug)]
pub(crate) enum PageEdit {
    /// A page setting; no values: removed.
    Key(String, Vec<String>),
    /// The links to style sheets; none: removed.
    Sheets(Vec<String>),
    /// A style of `define`; `None`: removed.
    Style(String, Option<StyleDef>),
}

impl PageEdit {
    /// Its key directly under `fili`.
    fn key(&self) -> &str {
        match self {
            PageEdit::Key(k, _) => k,
            PageEdit::Sheets(_) => "styles",
            PageEdit::Style(..) => "define",
        }
    }

    fn apply(&self, page: &mut Page) {
        match self {
            PageEdit::Key(k, v) => put(&mut page.pairs, k, (!v.is_empty()).then(|| v.clone())),
            PageEdit::Sheets(links) => page.styles = links.clone(),
            PageEdit::Style(name, def) => put(&mut page.define, name, def.clone()),
        }
    }
}

/// Sets, adds at the end or removes the entry `name`.
fn put<T>(list: &mut Vec<(String, T)>, name: &str, value: Option<T>) {
    let at = list.iter().position(|(n, _)| n == name);
    match (at, value) {
        (Some(i), Some(v)) => list[i].1 = v,
        (Some(i), None) => {
            list.remove(i);
        }
        (None, Some(v)) => list.push((name.to_string(), v)),
        (None, None) => {}
    }
}

/// An entry of a block map: its key line and the deeper lines under it (indices of lines).
struct Entry {
    name: String,
    indent: usize,
    lines: Range<usize>,
    /// Its value starts on the key line (a scalar, a flow map…).
    inline: bool,
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// The key of a line and whether a value follows on it.
fn key_of(line: &str) -> Option<(String, bool)> {
    let t = line.trim();
    let (name, rest) = match t.chars().next()? {
        q @ ('"' | '\'') => {
            let end = t[1..].find(q)? + 1;
            (&t[1..end], t[end + 1..].trim_start().strip_prefix(':')?)
        }
        _ => {
            let at = t
                .match_indices(':')
                .map(|(i, _)| i)
                .find(|i| t[i + 1..].is_empty() || t[i + 1..].starts_with([' ', '\t']))?;
            (t[..at].trim_end(), &t[at + 1..])
        }
    };
    let rest = rest.trim_start();
    Some((name.to_string(), !rest.is_empty() && !rest.starts_with('#')))
}

/// The entries of the block map written in `range`.
fn entries(lines: &[String], range: Range<usize>) -> Result<Vec<Entry>, EditError> {
    let mut out: Vec<Entry> = Vec::new();
    for i in range {
        let line = &lines[i];
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let indent = indent_of(line);
        if let Some(last) = out.last_mut() {
            // Deeper, or a list written at the level of its key
            if indent > last.indent || (indent == last.indent && line[indent..].starts_with("- ")) {
                last.lines.end = i + 1;
                continue;
            }
        }
        let known = out.first().map_or(indent, |e| e.indent);
        match key_of(line) {
            Some((name, inline)) if indent == known => out.push(Entry {
                name,
                indent,
                lines: i..i + 1,
                inline,
            }),
            _ => return refuse("front matter: written in a way that cannot be edited safely"),
        }
    }
    Ok(out)
}

/// A YAML scalar, quoted when it would read as something else.
fn scalar(v: &str) -> String {
    let word = v.chars().next().is_some_and(char::is_alphanumeric)
        && !v.ends_with(' ')
        && v.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-' | '.' | '%' | '/'));
    let special = ["true", "false", "null", "yes", "no", "on", "off", "y", "n"]
        .contains(&v.to_lowercase().as_str());
    let number = v.starts_with(|c: char| c.is_ascii_digit())
        && !v.ends_with('%')
        && v.parse::<u32>().map_or(true, |n| n.to_string() != v);
    if word && !special && !number {
        return v.to_string();
    }
    let mut out = String::from("\"");
    for c in v.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Values as the reader splits them: one scalar when it can, a list when a value holds a comma or outer spaces.
fn write_values(values: &[String]) -> String {
    if let [one] = values
        && !one.contains(',')
        && one.trim() == one
    {
        return scalar(one);
    }
    let list: Vec<String> = values.iter().map(|v| scalar(v)).collect();
    format!("[{}]", list.join(", "))
}

fn write_style(name: &str, def: &StyleDef) -> String {
    let mut keys: Vec<String> = Vec::new();
    if let Some(base) = &def.base {
        keys.push(format!("base: {}", scalar(base)));
    }
    keys.extend(
        def.pairs
            .iter()
            .map(|(k, v)| format!("{}: {}", scalar(k), write_values(v))),
    );
    if keys.is_empty() {
        format!("{}: {{}}", scalar(name))
    } else {
        format!("{}: {{ {} }}", scalar(name), keys.join(", "))
    }
}

fn write_define(page: &Page, indent: usize, step: usize) -> Vec<String> {
    let mut out = vec![format!("{:indent$}define:", "")];
    let deeper = indent + step;
    out.extend(
        page.define
            .iter()
            .map(|(n, d)| format!("{:deeper$}{}", "", write_style(n, d))),
    );
    out
}

/// The lines of the entry `key` of `page`, empty when it holds nothing.
fn write_entry(page: &Page, key: &str, indent: usize, step: usize) -> Vec<String> {
    match key {
        "define" if page.define.is_empty() => Vec::new(),
        "define" => write_define(page, indent, step),
        "styles" if page.styles.is_empty() => Vec::new(),
        "styles" => vec![format!(
            "{:indent$}styles: {}",
            "",
            write_values(&page.styles)
        )],
        _ => page
            .pairs
            .iter()
            .filter(|(k, _)| k == key)
            .map(|(k, v)| format!("{:indent$}{}: {}", "", scalar(k), write_values(v)))
            .collect(),
    }
}

fn write_page(page: &Page) -> Vec<String> {
    let mut out = vec!["fili:".to_string()];
    for (k, _) in &page.pairs {
        out.extend(write_entry(page, k, 2, 2));
    }
    out.extend(write_entry(page, "styles", 2, 2));
    out.extend(write_entry(page, "define", 2, 2));
    out
}

/// Edits the lines of the YAML so that its `fili` key reads as `page`, which `edit` has just changed.
fn edit_lines(
    lines: &mut Vec<String>,
    page: &Page,
    readable: bool,
    edit: &PageEdit,
) -> Result<(), EditError> {
    let empty = page.pairs.is_empty() && page.styles.is_empty() && page.define.is_empty();
    let top = entries(lines, 0..lines.len())?;
    let Some(fili) = top.iter().find(|e| e.name == "fili") else {
        if !empty {
            lines.extend(write_page(page));
        }
        return Ok(());
    };
    let children = if fili.inline {
        Vec::new()
    } else {
        entries(lines, fili.lines.start + 1..fili.lines.end)?
    };
    if children.is_empty() || empty {
        if !readable && (fili.inline || !children.is_empty()) {
            return refuse("front matter: `fili` holds something unreadable, correct it first");
        }
        let written = if empty { Vec::new() } else { write_page(page) };
        lines.splice(fili.lines.clone(), written);
        return Ok(());
    }

    let key = edit.key();
    let indent = children[0].indent;
    let Some(child) = children.iter().find(|e| e.name == key) else {
        // Settings stay above `styles`, itself above `define`
        let below = |e: &&Entry| {
            e.name == "define" && key != "define"
                || e.name == "styles" && matches!(edit, PageEdit::Key(..))
        };
        let at = match children.iter().find(below) {
            Some(e) => children
                .iter()
                .rfind(|p| {
                    matches!(edit, PageEdit::Key(..))
                        && !matches!(p.name.as_str(), "styles" | "define")
                })
                .map_or(e.lines.start, |p| p.lines.end),
            None => fili.lines.end,
        };
        lines.splice(at..at, write_entry(page, key, indent, indent));
        return Ok(());
    };
    if let PageEdit::Style(name, def) = edit
        && !child.inline
        && !page.define.is_empty()
    {
        let styles = entries(lines, child.lines.start + 1..child.lines.end)?;
        let deeper = styles.first().map_or(indent * 2, |e| e.indent);
        let written: Vec<String> = def
            .iter()
            .map(|d| format!("{:deeper$}{}", "", write_style(name, d)))
            .collect();
        let at = styles
            .iter()
            .find(|e| e.name == *name)
            .map_or(child.lines.end..child.lines.end, |e| e.lines.clone());
        lines.splice(at, written);
        return Ok(());
    }
    lines.splice(child.lines.clone(), write_entry(page, key, indent, indent));
    Ok(())
}

/// The keys of the front matter that are not ours; `None` when the YAML cannot be read as a map.
fn others(yaml: &str) -> Option<Vec<(Yaml, Yaml)>> {
    match YamlLoader::load_from_str(yaml).ok()?.into_iter().next() {
        None | Some(Yaml::Null) => Some(Vec::new()),
        Some(Yaml::Hash(map)) => Some(
            map.into_iter()
                .filter(|(k, _)| k.as_str() != Some("fili"))
                .collect(),
        ),
        Some(_) => None,
    }
}

/// The source with one change of its `fili` key; the front matter is created when there is none, and removed when
/// nothing is left in it.
pub(crate) fn apply(source: &str, edit: &PageEdit) -> Result<String, EditError> {
    match edit {
        PageEdit::Style(name, _) if !style::valid_style_name(name) => {
            return refuse(format!(
                "style name `{name}`: lowercase letters, digits and `-`, starting with a letter"
            ));
        }
        PageEdit::Key(k, _) if k.is_empty() || k == "styles" || k == "define" => {
            return refuse(format!("`{k}` is not a page setting"));
        }
        _ => {}
    }
    let eol = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let front = style::find_front_matter(source);
    let yaml = front.as_ref().map_or("", |f| &source[f.yaml.clone()]);
    let Some(kept) = others(yaml) else {
        return refuse("front matter: not a readable YAML map, correct it first");
    };
    let (before, problems) = style::read_page(yaml);
    let mut page = before.clone();
    edit.apply(&mut page);
    if page == before {
        return Ok(source.to_string());
    }

    let mut lines: Vec<String> = yaml.lines().map(str::to_string).collect();
    edit_lines(&mut lines, &page, problems.is_empty(), edit)?;
    let written: String = lines.iter().flat_map(|l| [l.as_str(), eol]).collect();

    let (read, after) = style::read_page(&written);
    if read != page || after.len() > problems.len() || others(&written).as_ref() != Some(&kept) {
        return refuse("front matter: written in a way that cannot be edited safely");
    }
    Ok(match front {
        Some(f) if lines.iter().all(|l| l.trim().is_empty()) => source[f.range.end..].to_string(),
        Some(f) => format!(
            "{}{written}{}",
            &source[..f.yaml.start],
            &source[f.yaml.end..]
        ),
        None => format!("---{eol}{written}---{eol}{source}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;

    fn key(source: &str, k: &str, v: &[&str]) -> Result<String, EditError> {
        Document::parse(source).with_page_key(k, v)
    }

    fn red() -> StyleDef {
        StyleDef {
            base: None,
            pairs: vec![("color".into(), vec!["red".into()])],
        }
    }

    #[test]
    fn creates_and_removes_the_front_matter() {
        let out = key("# Title\n", "width", &["wide"]).unwrap();
        assert_eq!(out, "---\nfili:\n  width: wide\n---\n# Title\n");
        assert_eq!(key(&out, "width", &[]).unwrap(), "# Title\n");
        assert_eq!(key("# Title\n", "width", &[]).unwrap(), "# Title\n");
        let crlf = key("a\r\n", "width", &["full"]).unwrap();
        assert_eq!(crlf, "---\r\nfili:\r\n  width: full\r\n---\r\na\r\n");
    }

    #[test]
    fn changes_one_line_and_keeps_the_others() {
        let src = "---\n# mine\ntitle:   'Garden'\nfili:\n    # wide on purpose\n    width: wide\n    define:\n        late: { color: red }   # urgent\ntags:\n- a\n- b\n---\ntext\n";
        assert_eq!(
            key(src, "width", &["full"]).unwrap(),
            src.replace("width: wide", "width: full")
        );
        assert_eq!(
            key(src, "margin", &["m", "l"]).unwrap(),
            src.replace("width: wide\n", "width: wide\n    margin: [m, l]\n")
        );
        let doc = Document::parse(src);
        assert_eq!(
            doc.with_style("calm", Some(&red())).unwrap(),
            src.replace("# urgent\n", "# urgent\n        calm: { color: red }\n")
        );
        assert_eq!(
            doc.with_style("late", None).unwrap(),
            src.replace("    define:\n        late: { color: red }   # urgent\n", "")
        );
        assert_eq!(
            doc.with_style_sheets(&["[[House]]".into()]).unwrap(),
            src.replace("    define:", "    styles: \"[[House]]\"\n    define:")
        );
    }

    #[test]
    fn flow_maps_become_block_maps() {
        let src = "---\nfili: { width: wide, define: { late: { color: red } } }\ntitle: x\n---\n";
        assert_eq!(
            key(src, "page", &["a4"]).unwrap(),
            "---\nfili:\n  width: wide\n  page: a4\n  define:\n    late: { color: red }\ntitle: x\n---\n"
        );
    }

    #[test]
    fn any_text_reads_back() {
        for text in [
            "Page {page} of {pages}, draft",
            "a: b # c",
            "007",
            "1.50",
            "1e3",
            "inf",
            "0x1F",
            "2026-12-28",
            "true",
            "~",
            "- x",
            "say \"hi\" \\ there",
            " spaced ",
            "",
            "Été",
        ] {
            let out = key("body\n", "header", &[text]).unwrap_or_else(|e| panic!("{text:?}: {e}"));
            assert_eq!(Document::parse(&out).page.pairs[0].1, [text], "{out}");
        }
    }

    #[test]
    fn refuses_what_it_would_damage() {
        let broken = "---\nfili: [\n---\n";
        assert!(key(broken, "width", &["wide"]).is_err());
        // The unreadable `gap` would be lost by writing the map again
        let unreadable = "---\nfili: { gap: { a: 1 }, width: wide }\n---\n";
        assert!(key(unreadable, "width", &["full"]).is_err());
        // The anchor is used elsewhere
        let anchor = "---\nfili: &f { width: wide }\nother: *f\n---\n";
        assert!(key(anchor, "width", &["full"]).is_err());
        let doc = Document::parse("x\n");
        assert!(doc.with_style("Late", Some(&red())).is_err());
        assert!(doc.with_page_key("define", &["x"]).is_err());
    }
}
