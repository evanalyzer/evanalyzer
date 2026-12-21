//! # build
//!
//! Lists the files the model gets for [`crate::references`]: each is
//! embedded with `include_str!`, so the model knows what this build
//! documents, without files next to the program. A listed file that isn't
//! there yet is skipped until it is.
//!
//! The manual (`docs/manual`, the pages of the website) is written into
//! one text, `docs/reference/llms-full.txt`, a page after the other - like
//! the schemas `evanalyzer_cfg`'s build writes there, and only when it
//! changed:
//!
//! ```text
//! # AI Cellpose Segmentation
//! Source: /commands/ai-segmentation/cellpose/
//! Commands: CELLPOSE
//! Image: cmd-cellpose.svg
//!
//! > Instance segmentation using a pretrained Cellpose-SAM model.
//!
//! The **AI Cellpose Segmentation** command runs ...
//! Figure: Every foreground pixel is pushed along the predicted flow field ...
//! ```
//!
//! `Source` is the page's address on the website, `Commands` the command
//! types it describes (its front matter's `commands`), `Image` its first
//! command figure (`assets/figures/cmd-*.svg`). Every such figure is
//! embedded too (`FIGURES`, by file name), for the AI assistant's source
//! cards. An image becomes its
//! description (`Figure: …`), an aside (`:::note`) a `Note:` line. A
//! command a page names that the project schema doesn't know stops the
//! build: the manual and the commands must not drift apart.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The files of `docs/reference` sent to the model after the manual, in
/// this order: the project file's schema (every command and setting
/// described), the AI training settings' schema and the script reference.
/// The template schemas are left out - they repeat the project schema.
const FILES: [&str; 3] = [
    "project.schema.json",
    "ai_learning.schema.json",
    "script_reference.md",
];

/// The manual as one text, written next to the other files.
const MANUAL: &str = "llms-full.txt";

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let docs = manifest.join("../../docs");
    let reference = docs.join("reference");
    let pages = docs.join("manual");
    // The files read, not the folder: the manual written into it would
    // run this script again.
    println!("cargo:rerun-if-changed={}", pages.display());
    for name in FILES {
        println!("cargo:rerun-if-changed={}", reference.join(name).display());
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("set by cargo"));

    let mut code = String::from("pub static REFERENCES: &[Reference] = &[\n");
    let mut figures = Vec::new();
    if pages.is_dir() {
        let schema =
            std::fs::read_to_string(reference.join("project.schema.json")).unwrap_or_default();
        let manual = manual(&pages, &schema);
        figures = manual
            .lines()
            .filter_map(|l| l.strip_prefix("Image: "))
            .map(str::to_owned)
            .collect();
        let path = reference.join(MANUAL);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(manual.as_str()) {
            std::fs::write(&path, manual).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        }
        let path = path.canonicalize().expect("just written");
        writeln!(
            code,
            "    Reference {{ name: {MANUAL:?}, text: include_str!({:?}) }},",
            path.display().to_string()
        )
        .expect("a String takes it");
    }
    for name in FILES {
        let Ok(path) = reference.join(name).canonicalize() else {
            continue;
        };
        writeln!(
            code,
            "    Reference {{ name: {name:?}, text: include_str!({:?}) }},",
            path.display().to_string()
        )
        .expect("a String takes it");
    }
    code.push_str("];\n");

    // Sorted, each once: looked up by binary search.
    figures.sort();
    figures.dedup();
    code.push_str("pub static FIGURES: &[(&str, &[u8])] = &[\n");
    for name in figures {
        let path = pages.join("assets/figures").join(&name);
        let path = path
            .canonicalize()
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        writeln!(
            code,
            "    ({name:?}, include_bytes!({:?})),",
            path.display().to_string()
        )
        .expect("a String takes it");
    }
    code.push_str("];\n");
    std::fs::write(out.join("references.rs"), code).expect("OUT_DIR is writable");
}

/// Every page below `root`, in path order (a folder's `overview` first).
/// `README.md` at the top says what the folder is; it is no page.
fn manual(root: &Path, schema: &str) -> String {
    let mut files = Vec::new();
    collect(root, &mut files);
    files.retain(|p| p != &root.join("README.md"));
    files.sort_by_key(|p| {
        let rel = p.strip_prefix(root).expect("below root").to_path_buf();
        let overview = rel
            .file_stem()
            .is_some_and(|s| s == "overview" || s == "index");
        (rel.parent().map(Path::to_path_buf), !overview, rel)
    });
    let mut text = String::new();
    for file in files {
        let source =
            std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let rel = file.strip_prefix(root).expect("below root");
        page(rel, &source, schema, &mut text)
            .unwrap_or_else(|e| panic!("docs/manual/{}: {e}", rel.display()));
    }
    text
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    for entry in entries {
        let path = entry.expect("a readable folder").path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|e| e == "md") {
            out.push(path);
        }
    }
}

/// One page as the module doc shows it, added to `out`.
fn page(rel: &Path, source: &str, schema: &str, out: &mut String) -> Result<(), String> {
    let source = source.replace("\r\n", "\n");
    let rest = source
        .strip_prefix("---\n")
        .ok_or("no front matter (--- at the start)")?;
    let (head, body) = rest
        .split_once("\n---\n")
        .ok_or("front matter not closed with ---")?;
    let field = |key: &str| {
        head.lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))
            .map(unquote)
    };
    let title = field("title").ok_or("no title in the front matter")?;
    let commands: Vec<String> = field("commands")
        .map(|list| {
            list.trim_start_matches('[')
                .trim_end_matches(']')
                .split(',')
                .map(|c| c.trim().to_string())
                .filter(|c| !c.is_empty())
                .collect()
        })
        .unwrap_or_default();
    for command in &commands {
        if !schema.is_empty() && !schema.contains(&format!("\"const\": \"{command}\"")) {
            return Err(format!("command {command} is not in project.schema.json"));
        }
    }

    let mut web = rel.with_extension("").to_string_lossy().replace('\\', "/");
    if web == "index" || web.ends_with("/index") {
        web.truncate(web.len() - "index".len());
    }
    let web = format!("/{}/", web.trim_end_matches('/')).replace("//", "/");

    writeln!(out, "# {title}").expect("a String takes it");
    writeln!(out, "Source: {web}").expect("a String takes it");
    if !commands.is_empty() {
        writeln!(out, "Commands: {}", commands.join(", ")).expect("a String takes it");
    }
    if let Some(image) = command_figure(body) {
        writeln!(out, "Image: {image}").expect("a String takes it");
    }
    out.push('\n');
    if let Some(description) = field("description") {
        writeln!(out, "> {description}\n").expect("a String takes it");
    }
    let mut fence = false;
    for line in body.trim_start_matches('\n').lines() {
        if line.trim_start().starts_with("```") {
            fence = !fence;
        }
        if fence {
            out.push_str(line);
        } else if let Some(aside) = line.trim().strip_prefix(":::") {
            if aside.is_empty() {
                continue;
            }
            out.push_str(&aside_line(aside));
        } else {
            out.push_str(&figures(line));
        }
        out.push('\n');
    }
    if !out.ends_with("\n\n") {
        out.push('\n');
    }
    Ok(())
}

/// A front matter value without its quotes.
fn unquote(value: &str) -> String {
    let value = value.trim();
    for quote in ['"', '\''] {
        if let Some(inner) = value
            .strip_prefix(quote)
            .and_then(|v| v.strip_suffix(quote))
        {
            return inner.to_string();
        }
    }
    value.to_string()
}

/// The file name of the page's first command figure.
fn command_figure(body: &str) -> Option<&str> {
    let at = body.find("figures/cmd-")? + "figures/".len();
    let end = body[at..].find(')')? + at;
    Some(&body[at..end])
}

/// `note[Watch out]` → "Note: Watch out", `tip` → "Tip:".
fn aside_line(aside: &str) -> String {
    let (kind, title) = match aside.split_once('[') {
        Some((kind, title)) => (kind, title.trim_end_matches(']')),
        None => (aside, ""),
    };
    let mut kind = kind.trim().to_string();
    if let Some(first) = kind.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    format!("{kind}: {title}").trim_end().to_string()
}

/// Every `![alt](path)` of `line` as "Figure: alt".
fn figures(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find("![") {
        let Some(mid) = rest[start..].find("](").map(|m| m + start) else {
            break;
        };
        let Some(end) = rest[mid..].find(')').map(|e| e + mid) else {
            break;
        };
        out.push_str(&rest[..start]);
        let alt = &rest[start + 2..mid];
        if !alt.is_empty() {
            if !out.is_empty() && !out.ends_with(char::is_whitespace) {
                out.push(' ');
            }
            out.push_str("Figure: ");
            out.push_str(alt);
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}
