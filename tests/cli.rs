//! The `fili-layout` command on the files of tests/data.

use std::process::Command;

fn run(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_fili-layout"))
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("fili-layout runs");
    (out.status.code().unwrap_or(-1), String::from_utf8(out.stdout).unwrap())
}

#[test]
fn a_clean_document_checks_and_finds_its_style_sheet() {
    let (code, out) = run(&["check", "tests/data/vault/Garden.md"]);
    assert_eq!((code, out.as_str()), (0, ""));
}

#[test]
fn problems_are_listed_with_their_place() {
    let (code, out) = run(&["check", "tests/data/broken.md"]);
    assert_eq!(code, 1);
    assert_eq!(
        out,
        "tests/data/broken.md:1:17: error: malformed annotation, ignored: expected `=` after `width`\n\
         tests/data/broken.md:4:12: warning: style `.nope` is not defined, ignored\n\
         tests/data/broken.md:4:18: warning: unknown key `colour`, ignored\n\
         tests/data/broken.md:8:1: warning: `end` without a `begin`, ignored\n"
    );
}

#[test]
fn json_has_blocks_styles_and_problems() {
    let (code, out) = run(&["json", "tests/data/vault/Garden.md"]);
    assert_eq!(code, 0);
    assert!(out.contains("\"kind\": \"table\""), "{out}");
    assert!(out.contains("\"name\": \"note\""), "{out}");
    assert!(out.contains("\"link\": \"[[House]]\""), "{out}");
    assert!(out.contains("\"diagnostics\": []"), "{out}");
}

#[test]
fn html_is_a_whole_page() {
    let (code, out) = run(&["html", "tests/data/vault/Garden.md"]);
    assert_eq!(code, 0);
    assert!(out.starts_with("<!DOCTYPE html>"));
    assert!(out.contains("<title>Garden</title>"));
    assert!(out.contains("<main class=\"fili-page fili-page-wide\">"));
    assert!(out.contains(".fili-s.fili-note { background:var(--fili-cyan-fill);font-family:var(--fili-mono); }"), "{out}");
    assert!(out.contains("<span class=\"fili-s fili-note\">water</span>"));
    assert!(out.contains("<td colspan=\"2\">Rest in winter</td>"), "{out}");
}

#[test]
fn inline_makes_a_self_contained_copy() {
    let (code, out) = run(&["inline", "tests/data/vault/Garden.md"]);
    let source = include_str!("data/vault/Garden.md");
    assert_eq!(code, 0);
    assert_eq!(
        out,
        source.replace("  styles: \"[[House]]\"\n", "").replace(
            "weight: bold }\n",
            "weight: bold }\n    note: { fill: cyan, font: mono }\n"
        )
    );
}

#[test]
fn usage_errors() {
    assert_eq!(run(&["json"]).0, 2);
    assert_eq!(run(&["frobnicate", "x"]).0, 2);
    assert_eq!(run(&["--version"]).1, format!("fili-layout {}\n", env!("CARGO_PKG_VERSION")));
}
