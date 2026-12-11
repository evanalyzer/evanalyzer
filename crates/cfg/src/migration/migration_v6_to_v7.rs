//! # migration_v6_to_v7
//!
//! Migrates a [`ProjectSettings`](crate::settings::project_settings::ProjectSettings)
//! document from schema version 6 to version 7.
//!
//! Version 7 gives export scripts a third runner, Python code kept in the
//! project and run by the app: a `SCRIPT` entry's `language` (`R` |
//! `PYTHON`, the interpreter of its file) becomes `runner` (`INTERNAL` |
//! `PYTHON` | `R`) with the same value.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use serde_json::Value;

pub fn migrate_from_v6_to_v7(raw: &mut Value) {
    let Some(exports) = raw.get_mut("exports").and_then(Value::as_array_mut) else {
        return;
    };
    for export in exports {
        let Some(entries) = export.get_mut("entries").and_then(Value::as_array_mut) else {
            continue;
        };
        for entry in entries {
            if entry.get("kind").and_then(Value::as_str) != Some("SCRIPT") {
                continue;
            }
            let Some(object) = entry.as_object_mut() else {
                continue;
            };
            if let Some(language) = object.remove("language") {
                object.entry("runner").or_insert(language);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_script_language_becomes_its_runner() {
        let mut raw = json!({ "exports": [{ "entries": [
            { "kind": "DATA", "outputs": ["OBJECTS"], "language": "keep" },
            { "kind": "SCRIPT", "language": "R", "file": "scripts/a.R", "output": "" },
            { "kind": "SCRIPT", "language": "PYTHON", "file": "scripts/b.py" }
        ]}]});
        migrate_from_v6_to_v7(&mut raw);
        let entries = &raw["exports"][0]["entries"];
        assert_eq!(entries[0]["language"], "keep", "only script entries");
        assert_eq!(
            entries[1],
            json!({ "kind": "SCRIPT", "runner": "R", "file": "scripts/a.R", "output": "" })
        );
        assert_eq!(entries[2]["runner"], "PYTHON");
        assert!(entries[2].get("language").is_none());
    }

    #[test]
    fn a_document_without_exports_or_already_migrated_stays() {
        let mut raw = json!({ "pipelines": [] });
        migrate_from_v6_to_v7(&mut raw);
        assert_eq!(raw, json!({ "pipelines": [] }));
        let mut raw = json!({ "exports": [{ "entries": [{ "kind": "SCRIPT", "runner": "INTERNAL", "code": "x = 1\n" }] }] });
        let before = raw.clone();
        migrate_from_v6_to_v7(&mut raw);
        assert_eq!(raw, before);
    }
}
