//! `fili-layout`: check a Markdown document's Fili Layout annotations, print it as JSON, or export it as HTML.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use fili_layout::{Document, Severity, check, html, json};

const USAGE: &str = "Usage: fili-layout COMMAND FILE…

Commands:
  check FILE…          list malformed annotations, unknown keys and values, missing styles,
                       table references outside the table (exit status 1 if any warning or error)
  json FILE            the parsed document: page, blocks, regions, spans, styles, problems
  html FILE [-o OUT]   an HTML page with its CSS (to standard output without -o)
  inline FILE [-o OUT] a self-contained copy: the styles used from its style sheets become its own
                       (exit status 1 if a style sheet is not found; OUT may be FILE)

FILE may be `-` for standard input. Style sheets (`fili.styles: \"[[Styles]]\"`) are looked up next to
the file, then in its vault (the nearest folder above it holding `.obsidian`).

Options:
  -h, --help       this help
  -V, --version    the version";

fn read(file: &str) -> Result<String, String> {
    if file == "-" {
        let mut s = String::new();
        std::io::stdin()
            .read_to_string(&mut s)
            .map_err(|e| format!("standard input: {e}"))?;
        Ok(s)
    } else {
        std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))
    }
}

/// The folder a document's links are resolved from: the nearest folder above it holding `.obsidian`, else its own.
fn vault_of(dir: &Path) -> PathBuf {
    dir.ancestors()
        .find(|d| d.join(".obsidian").is_dir())
        .unwrap_or(dir)
        .to_path_buf()
}

fn find_note(root: &Path, file_name: &str, depth: usize) -> Option<PathBuf> {
    let entries = std::fs::read_dir(root).ok()?;
    let mut dirs = Vec::new();
    for e in entries.flatten() {
        let path = e.path();
        let name = e.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            dirs.push(path);
        } else if name == file_name {
            return Some(path);
        }
    }
    dirs.sort();
    if depth == 0 {
        return None;
    }
    dirs.iter().find_map(|d| find_note(d, file_name, depth - 1))
}

fn load(file: &str) -> Result<Document, String> {
    let source = read(file)?;
    let dir = if file == "-" {
        std::env::current_dir().unwrap_or_default()
    } else {
        Path::new(file)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default()
    };
    let dir = if dir.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        dir
    };
    Ok(Document::parse_with(&source, |target| {
        let note = format!("{target}.md");
        let vault = vault_of(&dir);
        let base = Path::new(&note).file_name()?.to_string_lossy().to_string();
        [dir.join(&note), vault.join(&note)]
            .into_iter()
            .find(|p| p.is_file())
            .or_else(|| find_note(&vault, &base, 8))
            .and_then(|p| std::fs::read_to_string(p).ok())
    }))
}

/// `FILE [-o OUT]`, in either order.
fn file_and_out<'a>(
    command: &str,
    rest: &'a [String],
) -> Result<(&'a String, Option<&'a String>), String> {
    match rest {
        [file] => Ok((file, None)),
        [file, o, out] | [o, out, file] if o == "-o" => Ok((file, Some(out))),
        _ => Err(format!("{command}: give one file, and optionally -o OUT")),
    }
}

fn write(out: Option<&String>, text: &str) -> Result<(), String> {
    match out {
        Some(out) => std::fs::write(out, text).map_err(|e| format!("{out}: {e}")),
        None => std::io::stdout()
            .write_all(text.as_bytes())
            .map_err(|e| e.to_string()),
    }
}

fn run(args: &[String]) -> Result<ExitCode, String> {
    let Some(command) = args.first() else {
        return Err(USAGE.into());
    };
    let rest = &args[1..];
    match command.as_str() {
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            Ok(ExitCode::SUCCESS)
        }
        "-V" | "--version" => {
            println!("fili-layout {}", env!("CARGO_PKG_VERSION"));
            Ok(ExitCode::SUCCESS)
        }
        "check" => {
            if rest.is_empty() {
                return Err("check: no file given".into());
            }
            let mut failed = false;
            for file in rest {
                let doc = load(file)?;
                for d in check(&doc) {
                    let severity = match d.severity {
                        Severity::Note => "note",
                        Severity::Warning => "warning",
                        Severity::Error => "error",
                    };
                    failed |= d.severity >= Severity::Warning;
                    println!("{file}:{}:{}: {severity}: {}", d.line, d.column, d.message);
                }
            }
            Ok(if failed {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            })
        }
        "json" => {
            let [file] = rest else {
                return Err("json: give one file".into());
            };
            print!("{}", json(&load(file)?));
            Ok(ExitCode::SUCCESS)
        }
        "html" => {
            let (file, out) = file_and_out("html", rest)?;
            let doc = load(file)?;
            let title = doc
                .front_matter
                .as_ref()
                .and_then(|fm| {
                    doc.source[fm.yaml.clone()].lines().find_map(|l| {
                        l.strip_prefix("title:")
                            .map(|t| t.trim().trim_matches('"').to_string())
                    })
                })
                .or_else(|| {
                    doc.source
                        .lines()
                        .find_map(|l| l.strip_prefix("# ").map(|t| t.trim().to_string()))
                })
                .unwrap_or_else(|| {
                    Path::new(file)
                        .file_stem()
                        .map_or("Document".into(), |s| s.to_string_lossy().to_string())
                });
            write(out, &html::page(&doc, &title))?;
            Ok(ExitCode::SUCCESS)
        }
        "inline" => {
            let (file, out) = file_and_out("inline", rest)?;
            let inlined = load(file)?.inlined().map_err(|e| format!("{file}: {e}"))?;
            write(out, &inlined)?;
            let missing = Document::parse(&inlined).page.styles;
            for link in &missing {
                eprintln!("fili-layout: {file}: style sheet {link} not found, its link is kept");
            }
            Ok(if missing.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }
        other => Err(format!("unknown command `{other}`\n\n{USAGE}")),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("fili-layout: {e}");
            ExitCode::from(2)
        }
    }
}
