//! Fili Layout: presentation annotations for Markdown (see `SPEC.md`).
//!
//! [`Document::parse`] reads a document with its page settings, blocks, regions and spans, each pointing at its bytes;
//! [`Document::with_block_items`] and [`Document::with_region_items`] rewrite one annotation and leave every other byte
//! alone; [`Document::with_page_key`], [`Document::with_style`] and [`Document::with_span`] do the same for the front matter
//! and the inline spans; [`Document::inlined`] makes a self-contained copy; [`check`] lists the problems; [`html::page`] exports the document as an HTML page.

pub mod annotation;
pub mod check;
pub mod document;
pub mod edit;
pub mod front;
#[cfg(feature = "html")]
pub mod html;
pub mod style;
pub mod vocab;

pub use annotation::{Annotation, Item, Kind, SPAN_CLOSE, write_span_open};
pub use check::check;
pub use document::{Block, BlockKind, Diagnostic, Document, Region, Severity, Span};
pub use front::EditError;
pub use style::{Pairs, StyleDef, Styles};
pub use vocab::Context;

/// The document as JSON: page, blocks, regions, spans and every problem found by [`check`].
#[cfg(feature = "json")]
pub fn json(doc: &Document) -> String {
    let mut value = serde_json::to_value(doc).expect("a document serializes");
    value["diagnostics"] = serde_json::to_value(check(doc)).expect("diagnostics serialize");
    value["styles"] = serde_json::Value::Array(
        doc.styles
            .names()
            .into_iter()
            .map(|n| {
                let (def, origin) = doc.styles.lookup(&n).unwrap();
                serde_json::json!({ "name": n, "origin": origin, "base": def.base, "keys": doc.styles.style_pairs(&n) })
            })
            .collect(),
    );
    let mut out = serde_json::to_string_pretty(&value).expect("JSON is written");
    out.push('\n');
    out
}
