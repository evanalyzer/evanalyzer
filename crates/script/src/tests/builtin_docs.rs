//! # builtin_docs: tests
//!
//! Every built-in function and type is documented, and only those.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::{BUILTIN_DOCS, ExcKind, builtin_doc, builtin_names};

#[test]
fn every_builtin_but_the_exceptions_is_documented() {
    let exceptions: Vec<String> = ExcKind::ALL.iter().map(|e| e.name().to_string()).collect();
    for name in builtin_names() {
        if exceptions.iter().any(|e| e == name) {
            assert!(builtin_doc(name).is_none(), "{name}");
            continue;
        }
        let doc = builtin_doc(name).unwrap_or_else(|| panic!("{name} has no doc"));
        assert!(
            doc.signature.starts_with(&format!("{name}(")),
            "{}",
            doc.signature
        );
        assert!(doc.summary.ends_with('.'), "{}", doc.summary);
    }
    for doc in BUILTIN_DOCS {
        assert!(
            builtin_names().contains(&doc.name),
            "{} is not a built-in",
            doc.name
        );
    }
}
