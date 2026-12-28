//! A Markdown document read with its annotations: blocks, regions, spans and page settings, every one of them pointing
//! at its bytes in the source, so that a writer changes only what it means to change.

use std::ops::Range;

use serde::Serialize;

use crate::annotation::{self, Annotation, Item, Kind, SPAN_CLOSE, SPAN_OPEN};
use crate::style::{self, FrontMatter, Page, Pairs, Styles};
use crate::vocab::Context;

/// A line of the source; `end` excludes the line ending, `next` is where the next line starts.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Line {
    pub start: usize,
    pub end: usize,
    pub next: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockKind {
    Paragraph,
    Heading,
    List,
    Quote,
    Code,
    Table,
    Divider,
    Embed,
    Html,
}

/// A whole-line annotation as found in the source.
#[derive(Clone, Debug, Serialize)]
pub struct AnnotationLine {
    /// Index in `Document::lines`.
    pub line: usize,
    /// The bytes before the comment on its line: indentation and quote markers.
    pub prefix: Range<usize>,
    /// `None` when the annotation is malformed (it is then only a comment).
    pub annotation: Option<Annotation>,
    /// The block it applies to.
    pub block: Option<usize>,
    /// The region it opens or closes.
    pub region: Option<usize>,
}

/// The shape of a table: rows counting the header, columns of the header.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct TableShape {
    pub rows: usize,
    pub cols: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Block {
    pub kind: BlockKind,
    /// Indices in `Document::lines`, end excluded.
    pub lines: Range<usize>,
    /// From the start of its first line (container prefix included) to the end of its last line (line ending excluded).
    pub range: Range<usize>,
    /// 0 at the top of the document, 1 inside a quote, and so on.
    pub depth: usize,
    /// The quote it is in.
    pub parent: Option<usize>,
    /// The innermost region it is in.
    pub region: Option<usize>,
    /// Its annotations (indices in `Document::annotations`), in order.
    pub annotations: Vec<usize>,
    /// The items of its annotations merged, left to right.
    pub items: Vec<Item>,
    /// The keys that apply to it, styles resolved.
    pub keys: Pairs,
    pub spans: Vec<Span>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table: Option<TableShape>,
}

/// An inline span: `<!--fili: …-->text<!--/fili-->`.
#[derive(Clone, Debug, Serialize)]
pub struct Span {
    /// The opening comment.
    pub open: Range<usize>,
    /// The closing comment; `None` when the span runs to the end of its block.
    pub close: Option<Range<usize>>,
    pub items: Vec<Item>,
    pub keys: Pairs,
    /// The span it is nested in (index in the block's `spans`).
    pub parent: Option<usize>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Region {
    /// The `begin` annotation (index in `Document::annotations`).
    pub begin: usize,
    /// The `end` annotation; `None` when it runs to the end of the document.
    pub end: Option<usize>,
    pub parent: Option<usize>,
    pub items: Vec<Item>,
    pub keys: Pairs,
    /// Its blocks (indices in `Document::blocks`).
    pub blocks: Range<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Note,
    Warning,
    Error,
}

/// A problem found in the document; line and column count from 1.
#[derive(Clone, Debug, Serialize)]
pub struct Diagnostic {
    pub line: usize,
    pub column: usize,
    pub severity: Severity,
    pub message: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Document {
    #[serde(skip)]
    pub source: String,
    pub front_matter: Option<FrontMatter>,
    pub page: Page,
    /// The page settings that apply, checked.
    pub page_keys: Pairs,
    #[serde(skip)]
    pub styles: Styles,
    #[serde(skip)]
    pub lines: Vec<Line>,
    pub annotations: Vec<AnnotationLine>,
    pub blocks: Vec<Block>,
    pub regions: Vec<Region>,
    /// Problems met while reading (malformed annotations, unmatched bounds, missing style sheets); `check` adds the
    /// problems of meaning.
    pub diagnostics: Vec<Diagnostic>,
}

/// A line seen at some depth: `content` is where it starts once the container markers are stripped.
#[derive(Clone, Copy)]
struct View {
    line: usize,
    content: usize,
}

impl Document {
    /// Reads a document; style sheets are not looked up.
    pub fn parse(source: &str) -> Document {
        Document::parse_with(source, |_| None)
    }

    /// Reads a document; `sheet` returns the source of the note a style-sheet link names (`[[Styles]]` gives `Styles`).
    pub fn parse_with(source: &str, sheet: impl Fn(&str) -> Option<String>) -> Document {
        let mut lines = Vec::new();
        let mut at = 0;
        for l in source.split_inclusive('\n') {
            let body = l.trim_end_matches('\n').trim_end_matches('\r');
            lines.push(Line {
                start: at,
                end: at + body.len(),
                next: at + l.len(),
            });
            at += l.len();
        }
        let mut doc = Document {
            source: source.to_string(),
            front_matter: style::find_front_matter(source),
            page: Page::default(),
            page_keys: Pairs::new(),
            styles: Styles::default(),
            lines,
            annotations: Vec::new(),
            blocks: Vec::new(),
            regions: Vec::new(),
            diagnostics: Vec::new(),
        };

        let mut sheets = Vec::new();
        if let Some(fm) = doc.front_matter.clone() {
            let yaml_line = doc.line_of(fm.yaml.start);
            let (page, problems) = style::read_page(&source[fm.yaml.clone()]);
            for p in problems {
                doc.diagnostics.push(Diagnostic {
                    line: yaml_line + p.line + 1,
                    column: 1,
                    severity: Severity::Error,
                    message: p.message,
                });
            }
            for link in &page.styles {
                let target = style::link_target(link);
                match sheet(&target).and_then(|src| {
                    style::find_front_matter(&src).map(|fm| style::read_page(&src[fm.yaml]).0)
                }) {
                    Some(p) => sheets.push((link.clone(), p)),
                    None => doc.diagnostics.push(Diagnostic {
                        line: yaml_line + doc.yaml_line_of(&fm, "styles") + 1,
                        column: 1,
                        severity: Severity::Warning,
                        message: format!("style sheet {link} not found or without `fili.define`"),
                    }),
                }
            }
            doc.page = page;
        }
        doc.styles = Styles::new(&doc.page, sheets);
        doc.page_keys = doc.page.pairs.clone();
        doc.page_keys.retain(|(k, v)| {
            crate::vocab::key_allowed(Context::Page, k)
                && crate::vocab::check_values(Context::Page, k, v).is_ok()
        });

        let first = match &doc.front_matter {
            Some(fm) => doc
                .lines
                .iter()
                .position(|l| l.start >= fm.range.end)
                .unwrap_or(doc.lines.len()),
            None => 0,
        };
        let views: Vec<View> = (first..doc.lines.len())
            .map(|i| View {
                line: i,
                content: doc.lines[i].start,
            })
            .collect();
        let mut stack = Vec::new();
        doc.parse_level(&views, 0, None, &mut stack);
        for r in stack {
            let line = doc.annotations[doc.regions[r].begin].line;
            doc.diagnostics.push(Diagnostic {
                line: line + 1,
                column: 1,
                severity: Severity::Note,
                message: "region not closed: it runs to the end of the document".into(),
            });
            doc.regions[r].blocks.end = doc.blocks.len();
        }

        for b in 0..doc.blocks.len() {
            let ctx = if doc.blocks[b].kind == BlockKind::Table {
                Context::Table
            } else {
                Context::Block
            };
            doc.blocks[b].keys = doc.styles.resolve(ctx, &doc.blocks[b].items);
            if !matches!(doc.blocks[b].kind, BlockKind::Code | BlockKind::Quote) {
                doc.blocks[b].spans = doc.scan_spans(doc.blocks[b].range.clone());
            }
        }
        for r in 0..doc.regions.len() {
            doc.regions[r].keys = doc.styles.resolve(Context::Region, &doc.regions[r].items);
        }
        doc.diagnostics.sort_by_key(|d| (d.line, d.column));
        doc
    }

    fn yaml_line_of(&self, fm: &FrontMatter, key: &str) -> usize {
        self.source[fm.yaml.clone()]
            .lines()
            .position(|l| l.trim_start().starts_with(&format!("{key}:")))
            .unwrap_or(0)
    }

    /// The index of the line holding byte `offset`.
    pub fn line_of(&self, offset: usize) -> usize {
        self.lines
            .partition_point(|l| l.next <= offset)
            .min(self.lines.len().saturating_sub(1))
    }

    /// Line and column (from 1) of byte `offset`.
    pub fn position(&self, offset: usize) -> (usize, usize) {
        let l = self.line_of(offset);
        let start = self.lines.get(l).map_or(0, |l| l.start);
        (
            l + 1,
            self.source[start..offset.max(start)].chars().count() + 1,
        )
    }

    fn text(&self, v: View) -> &str {
        &self.source[v.content..self.lines[v.line].end]
    }

    fn parse_level(
        &mut self,
        views: &[View],
        depth: usize,
        parent: Option<usize>,
        stack: &mut Vec<usize>,
    ) {
        let mut pending: Vec<usize> = Vec::new();
        let mut i = 0;
        while i < views.len() {
            let v = views[i];
            let text = self.text(v).to_string();
            if text.trim().is_empty() {
                i += 1;
                continue;
            }
            if let Some(parsed) = annotation::parse_line(&text) {
                let lead = text.len() - text.trim_start().len();
                let idx = self.annotations.len();
                let line = &self.lines[v.line];
                self.annotations.push(AnnotationLine {
                    line: v.line,
                    prefix: line.start..v.content + lead,
                    annotation: parsed.as_ref().ok().cloned(),
                    block: None,
                    region: None,
                });
                match parsed {
                    Err(e) => self.diagnostics.push(Diagnostic {
                        line: v.line + 1,
                        column: self.source[line.start..v.content].chars().count() + e.offset + 1,
                        severity: Severity::Error,
                        message: format!("malformed annotation, ignored: {}", e.message),
                    }),
                    Ok(a) if a.kind == Kind::Block => pending.push(idx),
                    Ok(a) if depth > 0 => {
                        let _ = a;
                        self.diagnostics.push(Diagnostic {
                            line: v.line + 1,
                            column: 1,
                            severity: Severity::Warning,
                            message: "a region opens and closes at the top of the document, not inside a quote".into(),
                        });
                    }
                    Ok(a) if a.kind == Kind::Begin => {
                        let r = self.regions.len();
                        self.regions.push(Region {
                            begin: idx,
                            end: None,
                            parent: stack.last().copied(),
                            items: a.items,
                            keys: Pairs::new(),
                            blocks: self.blocks.len()..self.blocks.len(),
                        });
                        self.annotations[idx].region = Some(r);
                        stack.push(r);
                    }
                    Ok(_) => {
                        self.orphan(
                            &mut pending,
                            "annotation before the end of a region: it applies to nothing",
                        );
                        match stack.pop() {
                            Some(r) => {
                                self.regions[r].end = Some(idx);
                                self.regions[r].blocks.end = self.blocks.len();
                                self.annotations[idx].region = Some(r);
                            }
                            None => self.diagnostics.push(Diagnostic {
                                line: v.line + 1,
                                column: 1,
                                severity: Severity::Warning,
                                message: "`end` without a `begin`, ignored".into(),
                            }),
                        }
                    }
                }
                i += 1;
                continue;
            }

            let next = views.get(i + 1).map(|n| self.text(*n).to_string());
            let mut kind = classify(&text, next.as_deref());
            let mut end = i + 1;
            match kind {
                BlockKind::Code if fence(&text).is_some() => {
                    let (ch, len) = fence(&text).unwrap();
                    end = views.len();
                    for (j, w) in views.iter().enumerate().skip(i + 1) {
                        let t = self.text(*w);
                        let t = t.trim_start();
                        let run = t.bytes().take_while(|b| *b == ch).count();
                        if run >= len && t[run..].trim().is_empty() {
                            end = j + 1;
                            break;
                        }
                    }
                }
                BlockKind::Heading | BlockKind::Divider => {}
                _ => {
                    let mut j = i + 1;
                    while j < views.len() {
                        let t = self.text(views[j]);
                        if t.trim().is_empty() {
                            if kind == BlockKind::List && self.list_goes_on(views, j) {
                                j += 1;
                                continue;
                            }
                            break;
                        }
                        if annotation::parse_line(t).is_some() {
                            // An indented annotation inside a list item stays in the list.
                            if kind == BlockKind::List && t.starts_with([' ', '\t']) {
                                j += 1;
                                continue;
                            }
                            break;
                        }
                        if kind == BlockKind::Paragraph && is_setext(t) {
                            kind = BlockKind::Heading;
                            j += 1;
                            break;
                        }
                        let lazy = kind == BlockKind::Quote && t.trim_start().starts_with('>');
                        if !lazy && interrupts(t) && !(kind == BlockKind::List && is_list_item(t)) {
                            break;
                        }
                        j += 1;
                    }
                    end = j;
                }
            }

            // An image is a block of its own only alone in its paragraph.
            if kind == BlockKind::Embed && end - i > 1 {
                kind = BlockKind::Paragraph;
            }
            let b = self.blocks.len();
            let first = views[i];
            let last = views[end - 1];
            let table = (kind == BlockKind::Table).then(|| TableShape {
                rows: end - i - 1,
                cols: split_row(&text).len(),
            });
            let mut items = Vec::new();
            for a in &pending {
                self.annotations[*a].block = Some(b);
                if let Some(ann) = &self.annotations[*a].annotation {
                    items.extend(ann.items.iter().cloned());
                }
            }
            self.blocks.push(Block {
                kind,
                lines: first.line..last.line + 1,
                range: if depth == 0 {
                    self.lines[first.line].start
                } else {
                    first.content
                }..self.lines[last.line].end,
                depth,
                parent,
                region: stack.last().copied(),
                annotations: std::mem::take(&mut pending),
                items,
                keys: Pairs::new(),
                spans: Vec::new(),
                table,
            });
            if kind == BlockKind::Quote {
                let inner: Vec<View> = views[i..end]
                    .iter()
                    .map(|w| View {
                        line: w.line,
                        content: self.strip_quote(*w),
                    })
                    .collect();
                self.parse_level(&inner, depth + 1, Some(b), stack);
            }
            i = end;
        }
        self.orphan(
            &mut pending,
            "annotation with no block after it: it applies to nothing",
        );
    }

    fn orphan(&mut self, pending: &mut Vec<usize>, message: &str) {
        for a in pending.drain(..) {
            self.diagnostics.push(Diagnostic {
                line: self.annotations[a].line + 1,
                column: 1,
                severity: Severity::Note,
                message: message.to_string(),
            });
        }
    }

    /// After a blank line in a list: whether the next text line still belongs to it.
    fn list_goes_on(&self, views: &[View], blank: usize) -> bool {
        let Some(w) = views[blank..]
            .iter()
            .find(|w| !self.text(**w).trim().is_empty())
        else {
            return false;
        };
        let t = self.text(*w);
        if annotation::parse_line(t).is_some() && !t.starts_with([' ', '\t']) {
            return false;
        }
        is_list_item(t) || t.starts_with("  ") || t.starts_with('\t')
    }

    fn strip_quote(&self, v: View) -> usize {
        let t = self.text(v);
        let lead = t.len() - t.trim_start_matches(' ').len();
        if lead <= 3 && t[lead..].starts_with('>') {
            let mut at = v.content + lead + 1;
            if self.source[at..].starts_with(' ') {
                at += 1;
            }
            at
        } else {
            v.content
        }
    }

    fn scan_spans(&self, range: Range<usize>) -> Vec<Span> {
        let src = &self.source[range.clone()];
        let bytes = src.as_bytes();
        let mut spans: Vec<Span> = Vec::new();
        let mut open: Vec<usize> = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'`' {
                let run = bytes[i..].iter().take_while(|b| **b == b'`').count();
                let fence = "`".repeat(run);
                let mut k = i + run;
                let mut closed = None;
                while let Some(f) = src[k..].find(&fence) {
                    let at = k + f;
                    let len = bytes[at..].iter().take_while(|b| **b == b'`').count();
                    if len == run {
                        closed = Some(at + run);
                        break;
                    }
                    k = at + len;
                }
                i = closed.unwrap_or(i + run);
                continue;
            }
            if src[i..].starts_with(SPAN_CLOSE) {
                if let Some(s) = open.pop() {
                    spans[s].close = Some(range.start + i..range.start + i + SPAN_CLOSE.len());
                }
                i += SPAN_CLOSE.len();
                continue;
            }
            if src[i..].starts_with(SPAN_OPEN)
                && let Some(end) = src[i..].find("-->")
            {
                let body = &src[i + SPAN_OPEN.len()..i + end];
                if let Ok(items) = annotation::parse_items(body, 0) {
                    let keys = self.styles.resolve(Context::Span, &items);
                    spans.push(Span {
                        open: range.start + i..range.start + i + end + 3,
                        close: None,
                        items,
                        keys,
                        parent: open.last().copied(),
                    });
                    open.push(spans.len() - 1);
                }
                i += end + 3;
                continue;
            }
            i += src[i..].chars().next().map_or(1, char::len_utf8);
        }
        spans
    }

    /// The source with the annotation of block `b` replaced: one annotation line with `items` in canonical order on the
    /// line above the block (none when `items` is empty), every other byte untouched.
    pub fn with_block_items(&self, b: usize, items: &[Item]) -> String {
        let block = &self.blocks[b];
        let first = &self.lines[block.lines.start];
        let prefix = self.container_prefix(block);
        let written = Annotation {
            kind: Kind::Block,
            items: items.to_vec(),
        }
        .write();
        self.replace_annotations(
            &block.annotations,
            first.start,
            &prefix,
            (!items.is_empty()).then_some(written),
        )
    }

    /// The source with the keys of region `r` replaced (its `begin` line rewritten), every other byte untouched.
    pub fn with_region_items(&self, r: usize, items: &[Item]) -> String {
        let a = &self.annotations[self.regions[r].begin];
        let line = &self.lines[a.line];
        let written = Annotation {
            kind: Kind::Begin,
            items: items.to_vec(),
        }
        .write();
        let mut out = String::with_capacity(self.source.len());
        out.push_str(&self.source[..a.prefix.end]);
        out.push_str(&written);
        out.push_str(&self.source[line.end..]);
        out
    }

    /// The quote markers and indentation a line of this block starts with, for an annotation put above it.
    fn container_prefix(&self, block: &Block) -> String {
        let first = &self.lines[block.lines.start];
        if block.depth == 0 {
            return String::new();
        }
        self.source[first.start..block.range.start].to_string()
    }

    fn replace_annotations(
        &self,
        existing: &[usize],
        insert_at: usize,
        prefix: &str,
        line: Option<String>,
    ) -> String {
        let ending = if self.source.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut cuts: Vec<(Range<usize>, String)> = Vec::new();
        let mut line = line;
        for a in existing {
            let ann = &self.annotations[*a];
            let l = &self.lines[ann.line];
            match line.take() {
                Some(text) => cuts.push((ann.prefix.end..l.end, text)),
                None => cuts.push((l.start..l.next, String::new())),
            }
        }
        if let Some(text) = line {
            cuts.push((insert_at..insert_at, format!("{prefix}{text}{ending}")));
        }
        cuts.sort_by_key(|(r, _)| r.start);
        let mut out = String::with_capacity(self.source.len() + 64);
        let mut at = 0;
        for (r, text) in cuts {
            out.push_str(&self.source[at..r.start]);
            out.push_str(&text);
            at = r.end;
        }
        out.push_str(&self.source[at..]);
        out
    }

    /// The text of block `b` without its container prefixes.
    pub fn block_text(&self, b: usize) -> String {
        let block = &self.blocks[b];
        if block.depth == 0 {
            return self.source[block.range.clone()].to_string();
        }
        let strip = block.range.start - self.lines[block.lines.start].start;
        block
            .lines
            .clone()
            .map(|l| {
                let line = &self.source[self.lines[l].start..self.lines[l].end];
                line.get(strip..).unwrap_or("").to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn fence(text: &str) -> Option<(u8, usize)> {
    let lead = text.len() - text.trim_start_matches(' ').len();
    if lead > 3 {
        return None;
    }
    let t = &text[lead..];
    let ch = *t.as_bytes().first()?;
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let run = t.bytes().take_while(|b| *b == ch).count();
    (run >= 3 && !(ch == b'`' && t[run..].contains('`'))).then_some((ch, run))
}

fn is_heading(t: &str) -> bool {
    let t = t.trim_start_matches(' ');
    let hashes = t.bytes().take_while(|b| *b == b'#').count();
    (1..=6).contains(&hashes)
        && t[hashes..]
            .chars()
            .next()
            .is_none_or(|c| c == ' ' || c == '\t')
}

fn is_divider(t: &str) -> bool {
    let t = t.trim();
    let Some(ch) = t.chars().next() else {
        return false;
    };
    matches!(ch, '-' | '*' | '_')
        && t.chars().filter(|c| *c == ch).count() >= 3
        && t.chars().all(|c| c == ch || c == ' ' || c == '\t')
}

fn is_setext(t: &str) -> bool {
    let t = t.trim();
    !t.is_empty() && (t.bytes().all(|b| b == b'=') || t.bytes().all(|b| b == b'-'))
}

pub(crate) fn is_list_item(t: &str) -> bool {
    let t = t.trim_start_matches(' ');
    let mut chars = t.char_indices();
    match chars.next() {
        Some((_, '-' | '*' | '+')) => t[1..].is_empty() || t[1..].starts_with([' ', '\t']),
        Some((_, c)) if c.is_ascii_digit() => {
            let digits = t.bytes().take_while(u8::is_ascii_digit).count();
            digits <= 9
                && t[digits..].starts_with(['.', ')'])
                && (t[digits + 1..].is_empty() || t[digits + 1..].starts_with([' ', '\t']))
        }
        _ => false,
    }
}

/// Whether a line starts a block that ends a paragraph, a table or a list run.
fn interrupts(t: &str) -> bool {
    is_heading(t)
        || fence(t).is_some()
        || is_divider(t)
        || t.trim_start().starts_with('>')
        || is_list_item(t)
}

fn is_delimiter_row(t: &str) -> bool {
    let cells = split_row(t);
    !cells.is_empty()
        && t.contains(['|', '-'])
        && cells.iter().all(|c| {
            let c = c.trim();
            let inner = c.trim_start_matches(':').trim_end_matches(':');
            !inner.is_empty() && inner.bytes().all(|b| b == b'-')
        })
}

/// The cells of a table row, outer pipes dropped, `\|` kept inside a cell.
pub fn split_row(t: &str) -> Vec<String> {
    let t = t.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = if t.ends_with('|') && !t.ends_with("\\|") {
        &t[..t.len() - 1]
    } else {
        t
    };
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut chars = t.chars().peekable();
    let mut code = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                cell.push('\\');
                cell.push(chars.next().unwrap());
            }
            '`' => {
                code = !code;
                cell.push(c);
            }
            '|' if !code => cells.push(std::mem::take(&mut cell)),
            _ => cell.push(c),
        }
    }
    cells.push(cell);
    cells.into_iter().map(|c| c.trim().to_string()).collect()
}

fn classify(text: &str, next: Option<&str>) -> BlockKind {
    let t = text.trim_start();
    if fence(text).is_some() || text.starts_with("    ") || text.starts_with('\t') {
        BlockKind::Code
    } else if is_heading(text) {
        BlockKind::Heading
    } else if is_divider(text) {
        BlockKind::Divider
    } else if t.starts_with('>') {
        BlockKind::Quote
    } else if is_list_item(text) {
        BlockKind::List
    } else if t.contains('|') && next.is_some_and(is_delimiter_row) {
        BlockKind::Table
    } else if t.starts_with("![") && (t.trim_end().ends_with("]]") || t.trim_end().ends_with(')')) {
        BlockKind::Embed
    } else if t.starts_with('<')
        && !t.starts_with(SPAN_OPEN)
        && t[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!')
    {
        BlockKind::Html
    } else {
        BlockKind::Paragraph
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC_EXAMPLE: &str = r#"---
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
"#;

    fn kinds(doc: &Document) -> Vec<BlockKind> {
        doc.blocks.iter().map(|b| b.kind).collect()
    }

    #[test]
    fn reads_the_example_of_the_spec() {
        let doc = Document::parse(SPEC_EXAMPLE);
        assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
        use BlockKind::*;
        assert_eq!(
            kinds(&doc),
            vec![Heading, Embed, Paragraph, Quote, Paragraph, Table]
        );
        assert_eq!(doc.blocks[1].keys.len(), 4);
        let span = &doc.blocks[2].spans[0];
        assert_eq!(&doc.source[span.open.clone()], "<!--fili: .late-->");
        assert_eq!(
            span.keys,
            vec![
                ("color".into(), vec!["red".into()]),
                ("weight".into(), vec!["bold".into()])
            ]
        );
        assert_eq!(doc.blocks[3].keys[0].0, "padding");
        assert_eq!(doc.blocks[4].depth, 1);
        assert_eq!(doc.blocks[4].parent, Some(3));
        let table = doc.blocks[5].table.unwrap();
        assert_eq!((table.rows, table.cols), (4, 2));
        assert_eq!(doc.blocks[5].keys.len(), 3);
        assert_eq!(
            doc.page_keys,
            vec![("width".to_string(), vec!["wide".to_string()])]
        );
    }

    #[test]
    fn annotations_skip_blank_lines_and_merge() {
        let doc = Document::parse(
            "<!-- fili: width=wide fill=red -->\n\n<!-- fili: fill=blue -->\nText\n",
        );
        assert_eq!(doc.blocks.len(), 1);
        assert_eq!(doc.blocks[0].annotations, vec![0, 1]);
        assert_eq!(
            doc.blocks[0].keys,
            vec![
                ("width".to_string(), vec!["wide".to_string()]),
                ("fill".to_string(), vec!["blue".to_string()])
            ]
        );
    }

    #[test]
    fn code_blocks_hide_annotations() {
        let doc = Document::parse(
            "```markdown\n<!-- fili: width=wide -->\nText <!--fili: color=red-->x<!--/fili-->\n```\n",
        );
        assert_eq!(kinds(&doc), vec![BlockKind::Code]);
        assert!(doc.annotations.is_empty());
        assert!(doc.blocks[0].spans.is_empty());
    }

    #[test]
    fn spans_skip_inline_code_and_nest() {
        let doc = Document::parse(
            "a `<!--fili: color=red-->` <!--fili: fill=yellow-->b <!--fili: color=red-->c<!--/fili--><!--/fili--> <!--fili: .late-->d\n",
        );
        let spans = &doc.blocks[0].spans;
        assert_eq!(spans.len(), 3);
        assert_eq!(spans[1].parent, Some(0));
        assert!(spans[0].close.is_some() && spans[2].close.is_none());
    }

    #[test]
    fn a_paragraph_may_start_with_a_span() {
        let doc = Document::parse("<!--fili: color=red-->The<!--/fili--> pear\n\n<!-- note -->\n");
        assert_eq!(kinds(&doc), vec![BlockKind::Paragraph, BlockKind::Html]);
    }

    #[test]
    fn regions_nest_and_close() {
        let doc = Document::parse(
            "<!-- fili: begin columns=2 gap=l -->\nOne\n\n<!-- fili: break=column -->\nTwo\n<!-- fili: end -->\nAfter\n<!-- fili: end -->\n",
        );
        assert_eq!(doc.regions.len(), 1);
        assert_eq!(doc.regions[0].blocks, 0..2);
        assert_eq!(doc.regions[0].keys.len(), 2);
        assert_eq!(
            doc.blocks[1].keys,
            vec![("break".to_string(), vec!["column".to_string()])]
        );
        assert_eq!(doc.blocks[2].region, None);
        assert_eq!(doc.diagnostics.len(), 1);
        assert_eq!(doc.diagnostics[0].line, 8);
    }

    #[test]
    fn lists_with_blank_lines_are_one_block() {
        let doc = Document::parse("<!-- fili: .boxed -->\n- one\n\n- two\n  more\n\nAfter\n");
        assert_eq!(kinds(&doc), vec![BlockKind::List, BlockKind::Paragraph]);
        assert_eq!(doc.blocks[0].lines, 1..5);
    }

    #[test]
    fn setext_headings_and_interruptions() {
        let doc = Document::parse("Title\n=====\nText\n# Heading\n> quote\n---\n");
        use BlockKind::*;
        assert_eq!(
            kinds(&doc),
            vec![Heading, Paragraph, Heading, Quote, Paragraph, Divider]
        );
    }

    #[test]
    fn malformed_and_orphan_annotations() {
        let doc = Document::parse("<!-- fili: width -->\nText\n\n<!-- fili: width=wide -->\n");
        assert_eq!(doc.diagnostics.len(), 2);
        assert_eq!(doc.diagnostics[0].severity, Severity::Error);
        assert_eq!(doc.diagnostics[1].severity, Severity::Note);
        assert!(doc.blocks[0].items.is_empty());
    }

    #[test]
    fn setting_items_changes_only_the_annotation() {
        let doc = Document::parse(SPEC_EXAMPLE);
        let out = doc.with_block_items(2, &[Item::pair("text", &["justify"])]);
        assert_eq!(
            out,
            SPEC_EXAMPLE.replace("\nThe pear", "\n<!-- fili: text=justify -->\nThe pear")
        );
        let out = doc.with_block_items(1, &[]);
        assert_eq!(
            out,
            SPEC_EXAMPLE.replace(
                "<!-- fili: float=right width=35% margin=0,0,m,l radius=s -->\n",
                ""
            )
        );
        let out = doc.with_block_items(5, &[Item::pair("merge", &["A4:B4"])]);
        assert!(out.contains("\n<!-- fili: merge=A4:B4 -->\n| Plant"));
        let out = doc.with_block_items(4, &[Item::style("muted")]);
        assert!(
            out.contains("> <!-- fili: .muted -->\n> [!note] Remember"),
            "{out}"
        );
    }

    #[test]
    fn setting_items_merges_several_annotations_into_one() {
        let src = "Intro\n\n<!-- fili: width=wide -->\n<!-- fili: fill=red -->\nText\r\n";
        let doc = Document::parse(src);
        let out = doc.with_block_items(
            1,
            &[Item::pair("fill", &["red"]), Item::pair("width", &["wide"])],
        );
        assert_eq!(out, "Intro\n\n<!-- fili: width=wide fill=red -->\nText\r\n");
    }

    #[test]
    fn region_items_are_rewritten() {
        let src = "<!-- fili: begin columns=2 -->\nA\n<!-- fili: end -->\n";
        let doc = Document::parse(src);
        assert_eq!(
            doc.with_region_items(0, &[Item::pair("columns", &["3"])]),
            src.replace("columns=2", "columns=3")
        );
    }

    #[test]
    fn crlf_and_unicode() {
        let src = "<!-- fili: fill=red -->\r\nÉté <!--fili: color=blue-->chaud<!--/fili-->\r\n";
        let doc = Document::parse(src);
        assert_eq!(doc.blocks.len(), 1);
        assert_eq!(
            &src[doc.blocks[0].range.clone()],
            "Été <!--fili: color=blue-->chaud<!--/fili-->"
        );
        assert_eq!(doc.blocks[0].spans.len(), 1);
    }
}
