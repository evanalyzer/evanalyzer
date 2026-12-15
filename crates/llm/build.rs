//! # build
//!
//! Lists the files of `docs/reference` the model gets for
//! [`crate::references`]: each is embedded with `include_str!`, so the
//! model knows what this build documents, without files next to the
//! program. A listed file that isn't there yet is skipped until it is.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use std::path::PathBuf;

/// The files sent to the model, in this order: the user guide, the
/// project file's schema (every command and setting described), the AI
/// training settings' schema and the script reference. The template
/// schemas are left out - they repeat the project schema.
const FILES: [&str; 4] = [
    "llms-full.txt",
    "project.schema.json",
    "ai_learning.schema.json",
    "script_reference.md",
];

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let folder = manifest.join("../../docs/reference");
    println!("cargo:rerun-if-changed={}", folder.display());

    let mut code = String::from("pub static REFERENCES: &[Reference] = &[\n");
    for name in FILES {
        let Ok(path) = folder.join(name).canonicalize() else {
            continue;
        };
        code.push_str(&format!(
            "    Reference {{ name: {name:?}, text: include_str!({:?}) }},\n",
            path.display().to_string()
        ));
    }
    code.push_str("];\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("set by cargo"));
    std::fs::write(out.join("references.rs"), code).expect("OUT_DIR is writable");
}
