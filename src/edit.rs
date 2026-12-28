//! Changes to a document other than its block and region annotations: page settings, styles, spans, and the
//! self-contained copy.

use std::ops::Range;

use crate::annotation::{self, Item, SPAN_CLOSE};
use crate::document::{self, Block, BlockKind, Document};
use crate::front::{self, EditError, PageEdit, refuse};
use crate::style::{Origin, StyleDef};

impl Document {
    /// The source with a page setting (`width`, `margin`…) set, or removed when `values` is empty.
    pub fn with_page_key(&self, key: &str, values: &[&str]) -> Result<String, EditError> {
        let values = values.iter().map(|v| v.to_string()).collect();
        front::apply(&self.source, &PageEdit::Key(key.to_string(), values))
    }

    /// The source with its links to style sheets (`[[Styles]]`) replaced, or removed when there are none.
    pub fn with_style_sheets(&self, links: &[String]) -> Result<String, EditError> {
        front::apply(&self.source, &PageEdit::Sheets(links.to_vec()))
    }

    /// The source with a style of its own (`fili.define`) set, or removed.
    pub fn with_style(&self, name: &str, def: Option<&StyleDef>) -> Result<String, EditError> {
        front::apply(
            &self.source,
            &PageEdit::Style(name.to_string(), def.cloned()),
        )
    }

    /// The document made self-contained: the styles it uses from its style sheets are copied into its own
    /// `fili.define`, with their bases, and the links to those sheets removed. The link to a sheet that was not found
    /// stays. The built-in styles are not copied: every renderer knows them.
    pub fn inlined(&self) -> Result<String, EditError> {
        let items = (self.blocks.iter().map(|b| &b.items))
            .chain(self.regions.iter().map(|r| &r.items))
            .chain(self.blocks.iter().flat_map(|b| &b.spans).map(|s| &s.items));
        let mut names: Vec<&str> = items
            .flatten()
            .filter_map(|i| match i {
                Item::Style { name } => Some(name.as_str()),
                _ => None,
            })
            .collect();
        names.extend(
            self.page
                .define
                .iter()
                .filter_map(|(_, d)| d.base.as_deref()),
        );

        let mut source = self.source.clone();
        let mut done: Vec<&str> = Vec::new();
        let mut at = 0;
        while at < names.len() {
            let name = names[at];
            at += 1;
            if done.contains(&name) {
                continue;
            }
            done.push(name);
            if let Some((def, Origin::Sheet { .. })) = self.styles.lookup(name) {
                source = front::apply(&source, &PageEdit::Style(name.into(), Some(def.clone())))?;
                names.extend(def.base.as_deref());
            }
        }
        let found = |link: &String| {
            self.styles
                .layers
                .iter()
                .any(|(o, _)| matches!(o, Origin::Sheet { link: l } if l == link))
        };
        let missing = self.page.styles.iter().filter(|l| !found(l)).cloned();
        front::apply(&source, &PageEdit::Sheets(missing.collect()))
    }

    /// The source with the keys of span `s` of block `b` replaced; its two comments are removed when `items` is empty.
    pub fn with_span_items(&self, b: usize, s: usize, items: &[Item]) -> String {
        let span = &self.blocks[b].spans[s];
        let src = &self.source;
        if !items.is_empty() {
            let open = annotation::write_span_open(items);
            return format!("{}{open}{}", &src[..span.open.start], &src[span.open.end..]);
        }
        match &span.close {
            Some(c) => format!(
                "{}{}{}",
                &src[..span.open.start],
                &src[span.open.end..c.start],
                &src[c.end..]
            ),
            None => format!("{}{}", &src[..span.open.start], &src[span.open.end..]),
        }
    }

    /// The source with the text at `range` (bytes) put in a new span, spaces at its ends left out. Refused when the span would break the Markdown:
    /// text of several blocks, items or cells, half of a mark (`**`), of a link, of code or of another span.
    pub fn with_span(&self, range: Range<usize>, items: &[Item]) -> Result<String, EditError> {
        let src = &self.source;
        if items.is_empty() || src.get(range.clone()).is_none_or(|t| t.trim().is_empty()) {
            return refuse("a span needs text and at least one key");
        }
        let text = &src[range.clone()];
        let start = range.start + text.len() - text.trim_start().len();
        let range = start..start + text.trim().len();
        let Some(block) = self.blocks.iter().find(|b| {
            use BlockKind::{Heading, List, Paragraph, Table};
            matches!(b.kind, Heading | List | Paragraph | Table)
                && b.range.start <= range.start
                && range.end <= b.range.end
        }) else {
            return refuse("a span stays inside one paragraph, heading, list item or table cell");
        };
        let text = &src[range.clone()];
        if block.kind != BlockKind::Paragraph && text.contains('\n')
            || block.kind == BlockKind::Table && document::split_row(&format!("|{text}|")).len() > 1
        {
            return refuse("a span stays inside one heading, list item or table cell");
        }
        if [range.start, range.end]
            .iter()
            .any(|at| *at < self.text_start(block, *at))
        {
            return refuse("a span starts and ends after the marker of its line");
        }
        for s in &block.spans {
            let crosses = match &s.close {
                Some(c) => {
                    (range.start <= s.open.start && s.open.end <= range.end)
                        != (range.start <= c.start && c.end <= range.end)
                }
                None => range.start <= s.open.start && s.open.end <= range.end,
            };
            if crosses {
                return refuse("the text holds only one end of another span");
            }
        }
        if cuts_atom(&src[block.range.clone()], range.start - block.range.start)
            || cuts_atom(&src[block.range.clone()], range.end - block.range.start)
            || !balanced(text)
        {
            return refuse("the text holds only a part of a Markdown mark, a link or code");
        }

        let open = annotation::write_span_open(items);
        let out = format!(
            "{}{open}{text}{SPAN_CLOSE}{}",
            &src[..range.start],
            &src[range.end..]
        );
        let doc = Document::parse(&out);
        let same = doc.blocks.len() == self.blocks.len()
            && doc
                .blocks
                .iter()
                .zip(&self.blocks)
                .all(|(a, b)| a.kind == b.kind && a.lines == b.lines);
        let close = range.end + open.len();
        let there = doc.blocks.iter().flat_map(|b| &b.spans).any(|s| {
            s.open.start == range.start && s.close.as_ref().is_some_and(|c| c.start == close)
        });
        if same && there {
            Ok(out)
        } else {
            refuse("a span cannot be put there")
        }
    }

    /// Where the text starts on the line of byte `at`: after the quote marks, the `#`, the list marker, the checkbox.
    fn text_start(&self, block: &Block, at: usize) -> usize {
        let line = &self.lines[self.line_of(at)];
        let strip = block.range.start - self.lines[block.lines.start].start;
        let start = (line.start + strip).min(line.end);
        let text = &self.source[start..line.end];
        let t = text.trim_start();
        let marker = match block.kind {
            BlockKind::Heading => t.bytes().take_while(|b| *b == b'#').count(),
            BlockKind::List if document::is_list_item(t) => {
                let m = t.find([' ', '\t']).unwrap_or(t.len());
                let rest = t[m..].trim_start();
                let todo = ["[ ] ", "[x] ", "[X] "].iter().any(|b| rest.starts_with(b));
                t.len() - rest.len() + if todo { 3 } else { 0 }
            }
            _ => 0,
        };
        let rest = &t[marker..];
        line.end - rest.trim_start().len()
    }
}

/// Whether byte `at` is inside something a comment would break: a wiki link, the text of an image, a link target, an autolink, a comment, an
/// entity, an escape.
fn cuts_atom(text: &str, at: usize) -> bool {
    let before = &text[..at];
    let within = |open: &str, close: &str| {
        before.rfind(open).is_some_and(|o| {
            !before[o + open.len()..].contains(close) && text[at..].contains(close)
        })
    };
    let escapes = before.bytes().rev().take_while(|b| *b == b'\\').count();
    // Between the two characters of `[[`, `]]`, `](`, `**`, `~~`, `==`
    let pair = before
        .chars()
        .next_back()
        .zip(text[at..].chars().next())
        .is_some_and(|(a, b)| {
            matches!((a, b), ('[', '[') | (']', ']') | (']', '(') | ('!', '['))
                || a == b && matches!(a, '*' | '_' | '~' | '=' | '`')
        });
    let tag = before.rfind('<').is_some_and(|o| {
        text[o + 1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!')
    }) && within("<", ">");
    let entity = before.rfind('&').is_some_and(|o| {
        let rest = &text[o + 1..];
        rest.find(';').is_some_and(|end| {
            let name = &rest[..end];
            o + 1 + end >= at
                && !name.is_empty()
                && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'#')
        })
    });
    escapes % 2 == 1
        || entity
        || pair
        || tag
        || within("[[", "]]")
        || within("](", ")")
        || within("![", "](")
}

/// Whether the marks of `text` (`*`, `_`, `~~`, `==`, code, brackets) open and close inside it.
fn balanced(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut marks: Vec<(u8, usize)> = Vec::new();
    let mut brackets = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        let run = bytes[i..].iter().take_while(|c| **c == b).count();
        match b {
            b'\\' => {
                i += 2;
                continue;
            }
            b'`' => {
                let mut k = i + run;
                loop {
                    let Some(f) = text[k..].find('`') else {
                        return false;
                    };
                    let len = bytes[k + f..].iter().take_while(|c| **c == b'`').count();
                    k += f + len;
                    if len == run {
                        break;
                    }
                }
                i = k;
                continue;
            }
            b'<' if text[i..].starts_with("<!--") => {
                let Some(end) = text[i..].find("-->") else {
                    return false;
                };
                i += end + 3;
                continue;
            }
            b'[' => brackets += 1,
            b']' => match brackets.checked_sub(1) {
                Some(n) => brackets = n,
                None => return false,
            },
            b'*' | b'_' | b'~' | b'=' => {
                let prev = text[..i].chars().next_back();
                let next = text[i + run..].chars().next();
                let alnum = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
                let space = |c: Option<char>| c.is_some_and(char::is_whitespace);
                let literal = space(prev) && space(next)
                    || b == b'_' && alnum(prev) && alnum(next)
                    || matches!(b, b'~' | b'=') && run != 2;
                if !literal {
                    let mut left = run;
                    while left > 0
                        && let Some(top) = marks.last_mut()
                        && top.0 == b
                    {
                        let n = left.min(top.1);
                        left -= n;
                        top.1 -= n;
                        if top.1 == 0 {
                            marks.pop();
                        }
                    }
                    if left > 0 {
                        marks.push((b, left));
                    }
                }
                i += run;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    marks.is_empty() && brackets == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wraps the only occurrence of `text` in a red span.
    fn red(source: &str, text: &str) -> Result<String, EditError> {
        assert_eq!(source.matches(text).count(), 1, "{text:?} in {source:?}");
        let at = source.find(text).unwrap();
        Document::parse(source).with_span(at..at + text.len(), &[Item::pair("color", &["red"])])
    }

    #[test]
    fn wraps_text() {
        for (source, text) in [
            ("The late pear\n", "late"),
            ("The late pear\n", "The"),
            ("# The title\n", "The title"),
            ("- one\n- two\n", "two"),
            ("- [ ] water it\n", "water it"),
            ("> [!note] Title\n> quoted text\n", "quoted"),
            ("| a | b |\n|---|---|\n| cell | 2 |\n", "cell"),
            ("two\nlines here\n", "two\nlines"),
            ("a **bold** word\n", "bold"),
            ("a **bold** word\n", "a **bold**"),
            ("a [link](http://x.y) b\n", "[link](http://x.y)"),
            ("a [link](http://x.y) b\n", "link"),
            ("a `co*de` b\n", "`co*de` b"),
            ("2 * 3 snake_case\n", "2 * 3 snake_case"),
        ] {
            let out = red(source, text).unwrap_or_else(|e| panic!("{text:?} in {source:?}: {e}"));
            let wrapped = format!("<!--fili: color=red-->{text}<!--/fili-->");
            assert_eq!(out, source.replace(text, &wrapped));
            let doc = Document::parse(&out);
            let b = doc.blocks.iter().position(|b| !b.spans.is_empty()).unwrap();
            assert_eq!(doc.with_span_items(b, 0, &[]), source);
        }
    }

    #[test]
    fn refuses_to_break_markdown() {
        for (source, text) in [
            ("a **bold** word\n", "a **bo"),
            ("a **bold** word\n", "*bold*"),
            ("a `code b` c\n", "b` c"),
            ("a `code b` c\n", "code"),
            ("see [[The note]]\n", "note"),
            ("see [x](http://a.b)\n", "a.b"),
            ("see <http://a.b>\n", "a.b"),
            ("# Title\n", "# Title"),
            ("- one\n- two\n", "- two"),
            ("- one\n- two\n", "one\n- two"),
            ("- [ ] water\n", "[ ] water"),
            ("one\n\ntwo\n", "one\n\ntwo"),
            ("| aa | bb |\n|---|---|\n| 1 | 2 |\n", "aa | bb"),
            ("```\ncode\n```\n", "code"),
            ("![[pear.jpg]]\n", "![[pear.jpg]]"),
            ("a <!--fili: fill=red-->b c<!--/fili-->\n", "c<!--/fili-->"),
            (
                "a <!--fili: fill=red-->b c<!--/fili-->\n",
                "a <!--fili: fill=red-->b",
            ),
        ] {
            assert!(red(source, text).is_err(), "{text:?} in {source:?}");
        }
    }

    #[test]
    fn spans_nest_and_change() {
        let src = "a <!--fili: fill=red-->b c<!--/fili--> d\n";
        assert!(red(src, "b").is_ok());
        assert!(red(src, "a <!--fili: fill=red-->b c<!--/fili-->").is_ok());
        assert_eq!(
            Document::parse(src).with_span_items(0, 0, &[Item::style("late")]),
            "a <!--fili: .late-->b c<!--/fili--> d\n"
        );
    }

    #[test]
    fn inlined_copies_the_used_styles_and_their_bases() {
        let src = "---\ntitle: x\nfili:\n  styles: [\"[[House]]\", \"[[Lost]]\"]\n  define:\n    own: { base: root, size: l }\n---\n<!-- fili: .warning .own -->\nA <!--fili: .late-->word<!--/fili--> .unused\n";
        let sheet = "---\nfili:\n  define:\n    late: { color: red }\n    soft: { fill: \"#ffd6cc\" }\n    warning: { base: soft, padding: m }\n    root: { text: center }\n    unused: { color: blue }\n---\n";
        let doc = Document::parse_with(src, |t| (t == "House").then(|| sheet.to_string()));
        let out = doc.inlined().unwrap();
        assert_eq!(
            out,
            "---\ntitle: x\nfili:\n  styles: \"[[Lost]]\"\n  define:\n    own: { base: root, size: l }\n    warning: { base: soft, padding: m }\n    late: { color: red }\n    root: { text: center }\n    soft: { fill: \"#ffd6cc\" }\n---\n<!-- fili: .warning .own -->\nA <!--fili: .late-->word<!--/fili--> .unused\n"
        );
        let alone = Document::parse(&out);
        assert_eq!(alone.blocks[0].keys, doc.blocks[0].keys);
        assert_eq!(alone.blocks[0].spans[0].keys, doc.blocks[0].spans[0].keys);
        assert_eq!(alone.inlined().unwrap(), out);
    }

    /// Every selection of a tricky text: refused, or the page is the same but for the new `<span>`.
    #[cfg(feature = "html")]
    #[test]
    fn a_span_never_changes_the_rest_of_the_page() {
        let sources = [
            "# Été **gras**\n",
            "a **b *c* d** `e f` [g h](http://i.j) ==k== ~~l~~\n",
            "see [[N|m]] <http://o.p> \\*q\\* r_s __t__\n",
            "- [ ] a *b*\n- c\n  d\n",
            "> q *r*\n> s\n",
            "| a | *b* |\n|---|:-:|\n| c d | `e` |\n",
            "![alt](x.png) after &amp; end\n",
        ];
        let mut accepted = 0;
        for source in sources {
            let doc = Document::parse(source);
            let page = crate::html::body(&doc);
            for start in 0..source.len() {
                for end in start + 1..=source.len() {
                    let Ok(out) = doc.with_span(start..end, &[Item::pair("color", &["red"])])
                    else {
                        continue;
                    };
                    accepted += 1;
                    let html = crate::html::body(&Document::parse(&out));
                    let open = html.find("<span").unwrap_or_else(|| panic!("{out}"));
                    let open_end = open + html[open..].find('>').unwrap() + 1;
                    let close = html.rfind("</span>").unwrap();
                    let plain =
                        [&html[..open], &html[open_end..close], &html[close + 7..]].concat();
                    assert_eq!(plain, page, "{out}");
                }
            }
        }
        assert!(accepted > 200, "{accepted}");
    }
}
