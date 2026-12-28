//! The front matter (`fili:` page settings and style definitions) and the resolution of styles.

use std::ops::Range;

use serde::Serialize;
use yaml_rust2::{Yaml, YamlLoader};

use crate::annotation::Item;
use crate::vocab::{self, Context};

/// A key with its values, as it applies once styles are resolved.
pub type Pairs = Vec<(String, Vec<String>)>;

/// A named style: the keys it sets, and the style it starts from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct StyleDef {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    pub pairs: Pairs,
}

/// The `fili` key of a front matter.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Page {
    /// Page settings other than `styles` and `define`.
    pub pairs: Pairs,
    /// Links to style sheets, as written (`[[Styles]]`).
    pub styles: Vec<String>,
    /// The styles this document defines, in their order.
    pub define: Vec<(String, StyleDef)>,
}

/// Where the front matter sits in the source.
#[derive(Clone, Debug, Serialize)]
pub struct FrontMatter {
    /// The whole front matter, both `---` lines included.
    pub range: Range<usize>,
    /// The YAML between them.
    pub yaml: Range<usize>,
}

/// Something wrong in the front matter, `line` counted from 0 in the YAML.
#[derive(Clone, Debug)]
pub struct PageProblem {
    pub line: usize,
    pub message: String,
}

/// Finds the front matter: a `---` first line, up to the next `---` (or `...`) line.
pub fn find_front_matter(source: &str) -> Option<FrontMatter> {
    let first = source.lines().next()?;
    if first.trim_end() != "---" {
        return None;
    }
    let yaml_start = source.find('\n')? + 1;
    let mut at = yaml_start;
    for line in source[yaml_start..].split_inclusive('\n') {
        let t = line.trim_end();
        if t == "---" || t == "..." {
            return Some(FrontMatter {
                range: 0..at + line.len(),
                yaml: yaml_start..at,
            });
        }
        at += line.len();
    }
    None
}

fn scalar(y: &Yaml) -> Option<String> {
    match y {
        Yaml::String(s) | Yaml::Real(s) => Some(s.clone()),
        Yaml::Integer(n) => Some(n.to_string()),
        Yaml::Boolean(b) => Some(b.to_string()),
        _ => None,
    }
}

/// A YAML value as Fili values: a scalar is read like an annotation value (`0,0,m,m` is four values), a list gives one
/// value per entry.
fn values(y: &Yaml) -> Option<Vec<String>> {
    match y {
        Yaml::Array(a) => a.iter().map(scalar).collect(),
        _ => scalar(y).map(|s| s.split(',').map(|v| v.trim().to_string()).collect()),
    }
}

/// The line of `name:` in the YAML, to point problems at it.
fn line_of(yaml: &str, name: &str) -> usize {
    yaml.lines()
        .position(|l| l.trim_start().starts_with(&format!("{name}:")))
        .unwrap_or(0)
}

/// Reads the `fili` key of a front matter's YAML.
pub fn read_page(yaml: &str) -> (Page, Vec<PageProblem>) {
    let mut page = Page::default();
    let mut problems = Vec::new();
    let docs = match YamlLoader::load_from_str(yaml) {
        Ok(docs) => docs,
        Err(e) => {
            problems.push(PageProblem {
                line: e.marker().line().saturating_sub(1),
                message: format!("front matter: {e}"),
            });
            return (page, problems);
        }
    };
    let Some(Yaml::Hash(top)) = docs.first() else {
        return (page, problems);
    };
    let Some(fili) = top.get(&Yaml::String("fili".into())) else {
        return (page, problems);
    };
    let Yaml::Hash(fili) = fili else {
        problems.push(PageProblem {
            line: line_of(yaml, "fili"),
            message: "`fili` is a map of page settings".into(),
        });
        return (page, problems);
    };
    for (k, v) in fili {
        let Some(key) = scalar(k) else { continue };
        match key.as_str() {
            "styles" => match values(v) {
                Some(links) => page.styles = links.into_iter().filter(|l| !l.is_empty()).collect(),
                None => problems.push(PageProblem {
                    line: line_of(yaml, "styles"),
                    message: "`styles` is a link or a list of links".into(),
                }),
            },
            "define" => {
                let Yaml::Hash(defs) = v else {
                    problems.push(PageProblem {
                        line: line_of(yaml, "define"),
                        message: "`define` is a map of styles".into(),
                    });
                    continue;
                };
                for (name, body) in defs {
                    let Some(name) = scalar(name) else { continue };
                    let line = line_of(yaml, &name);
                    if !valid_style_name(&name) {
                        problems.push(PageProblem {
                            line,
                            message: format!("style name `{name}`: lowercase letters, digits and `-`, starting with a letter"),
                        });
                        continue;
                    }
                    let Yaml::Hash(body) = body else {
                        problems.push(PageProblem {
                            line,
                            message: format!("style `{name}` is a map of keys"),
                        });
                        continue;
                    };
                    let mut def = StyleDef::default();
                    for (k, v) in body {
                        let Some(k) = scalar(k) else { continue };
                        match (k.as_str(), values(v)) {
                            ("base", Some(b)) if b.len() == 1 => def.base = Some(b[0].clone()),
                            (_, Some(vals)) => def.pairs.push((k, vals)),
                            _ => problems.push(PageProblem {
                                line,
                                message: format!("style `{name}`: `{k}` has no readable value"),
                            }),
                        }
                    }
                    page.define.push((name, def));
                }
            }
            _ => match values(v) {
                Some(vals) => page.pairs.push((key, vals)),
                None => problems.push(PageProblem {
                    line: line_of(yaml, &key),
                    message: format!("`{key}` has no readable value"),
                }),
            },
        }
    }
    (page, problems)
}

pub fn valid_style_name(name: &str) -> bool {
    name.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The note a style-sheet link names: `[[Styles]]`, `[[Styles|alias]]`, `[[Styles#part]]` or a plain `Styles.md`.
pub fn link_target(link: &str) -> String {
    let inner = link.trim().trim_start_matches("[[").trim_end_matches("]]");
    let inner = inner.split(['|', '#']).next().unwrap_or("").trim();
    inner.strip_suffix(".md").unwrap_or(inner).to_string()
}

/// Where a style comes from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Origin {
    Document,
    Sheet { link: String },
    BuiltIn,
}

/// Every style a document can use, in the order they are looked up.
#[derive(Clone, Debug, Default)]
pub struct Styles {
    pub layers: Vec<(Origin, Vec<(String, StyleDef)>)>,
}

impl Styles {
    /// The document's own styles, then its sheets in order, then the built-in styles.
    pub fn new(page: &Page, sheets: Vec<(String, Page)>) -> Styles {
        let mut layers = vec![(Origin::Document, page.define.clone())];
        for (link, sheet) in sheets {
            layers.push((Origin::Sheet { link }, sheet.define));
        }
        let built_in = vocab::BUILT_IN_STYLES
            .iter()
            .map(|(name, pairs)| {
                let pairs = pairs
                    .iter()
                    .map(|(k, v)| (k.to_string(), vec![v.to_string()]))
                    .collect();
                (name.to_string(), StyleDef { base: None, pairs })
            })
            .collect();
        layers.push((Origin::BuiltIn, built_in));
        Styles { layers }
    }

    pub fn lookup(&self, name: &str) -> Option<(&StyleDef, &Origin)> {
        self.layers.iter().find_map(|(origin, defs)| {
            defs.iter()
                .find(|(n, _)| n == name)
                .map(|(_, d)| (d, origin))
        })
    }

    /// The keys of a style with its base under them (one level), for any context.
    pub fn style_pairs(&self, name: &str) -> Option<Pairs> {
        let (def, _) = self.lookup(name)?;
        let mut pairs = Pairs::new();
        if let Some((base, _)) = def.base.as_deref().and_then(|b| self.lookup(b)) {
            overlay(&mut pairs, &base.pairs);
        }
        overlay(&mut pairs, &def.pairs);
        Some(pairs)
    }

    /// The keys that apply to an element in `ctx`: its styles left to right, then its own keys, each later one winning;
    /// only keys of the vocabulary of `ctx` with valid values (and extension keys) are kept, in canonical order.
    pub fn resolve(&self, ctx: Context, items: &[Item]) -> Pairs {
        let mut pairs = Pairs::new();
        for item in items {
            if let Item::Style { name } = item
                && let Some(style) = self.style_pairs(name)
            {
                overlay(&mut pairs, &style);
            }
        }
        let own: Pairs = items
            .iter()
            .filter_map(|i| match i {
                Item::Pair { key, values } => Some((key.clone(), values.clone())),
                _ => None,
            })
            .collect();
        overlay(&mut pairs, &own);
        pairs.retain(|(k, v)| vocab::key_allowed(ctx, k) && vocab::check_values(ctx, k, v).is_ok());
        pairs.sort_by_key(|(k, _)| vocab::key_rank(k));
        pairs
    }

    /// The names of all known styles, in lookup order, each once.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for (_, defs) in &self.layers {
            for (n, _) in defs {
                if !names.contains(n) {
                    names.push(n.clone());
                }
            }
        }
        names
    }
}

/// Puts `top` over `pairs`: a key of `top` replaces the same key below.
pub fn overlay(pairs: &mut Pairs, top: &Pairs) {
    for (k, v) in top {
        match pairs.iter_mut().find(|(pk, _)| pk == k) {
            Some(slot) => slot.1 = v.clone(),
            None => pairs.push((k.clone(), v.clone())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "---\ntitle: Garden\nfili:\n  width: wide\n  margin: [m, l]\n  styles: \"[[Styles]]\"\n  define:\n    late: { color: red, weight: bold }\n    warning: { base: boxed, fill: \"#ffd6cc\" }\n---\n# Garden\n";

    #[test]
    fn finds_the_front_matter() {
        let fm = find_front_matter(DOC).unwrap();
        assert!(DOC[fm.range.clone()].ends_with("---\n"));
        assert!(DOC[fm.yaml.clone()].starts_with("title:"));
        assert!(find_front_matter("# Title\n---\n").is_none());
    }

    #[test]
    fn reads_page_and_styles() {
        let fm = find_front_matter(DOC).unwrap();
        let (page, problems) = read_page(&DOC[fm.yaml]);
        assert!(problems.is_empty());
        assert_eq!(
            page.pairs,
            vec![
                ("width".to_string(), vec!["wide".to_string()]),
                ("margin".to_string(), vec!["m".to_string(), "l".to_string()])
            ]
        );
        assert_eq!(page.styles, vec!["[[Styles]]"]);
        assert_eq!(page.define.len(), 2);
        assert_eq!(page.define[1].1.base.as_deref(), Some("boxed"));
    }

    #[test]
    fn resolves_left_to_right_own_keys_last() {
        let fm = find_front_matter(DOC).unwrap();
        let (page, _) = read_page(&DOC[fm.yaml]);
        let styles = Styles::new(&page, vec![]);
        let warning = styles.resolve(Context::Block, &[Item::style("warning")]);
        assert_eq!(
            warning,
            vec![
                ("padding".to_string(), vec!["m".to_string()]),
                ("fill".to_string(), vec!["#ffd6cc".to_string()]),
                ("radius".to_string(), vec!["s".to_string()]),
            ]
        );
        let span = styles.resolve(
            Context::Span,
            &[
                Item::style("late"),
                Item::style("muted"),
                Item::pair("size", &["l"]),
            ],
        );
        assert_eq!(
            span,
            vec![
                ("color".to_string(), vec!["gray".to_string()]),
                ("size".to_string(), vec!["l".to_string()]),
                ("weight".to_string(), vec!["bold".to_string()]),
            ]
        );
        assert!(
            styles
                .resolve(Context::Span, &[Item::style("nothing")])
                .is_empty()
        );
    }

    #[test]
    fn link_targets() {
        assert_eq!(link_target("[[Styles]]"), "Styles");
        assert_eq!(link_target("[[Notes/Styles|house]]"), "Notes/Styles");
        assert_eq!(link_target("Styles.md"), "Styles");
    }
}
