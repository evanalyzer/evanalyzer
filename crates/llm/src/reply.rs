//! # evanalyzer_llm::reply
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! Reads a Build answer: what the model says it did, and the project file,
//! loaded and checked. Every error is a text for the model, sent back to
//! it for a correction.

use evanalyzer_cfg::{CURRENT_PROJECT_SCHEMA_VERSION, load_project_settings_from_str};
use serde_json::Value;

use crate::{Built, Requests};

/// The note and the project in `answer`, the project loaded like a saved
/// project file.
pub fn read(answer: &str) -> Result<Built, String> {
    let json = json_object(answer).ok_or("the answer contains no JSON object")?;
    let mut raw: Value = serde_json::from_str(json).map_err(|e| format!("invalid JSON: {e}"))?;
    let Value::Object(map) = &mut raw else {
        return Err("the answer is not a JSON object".into());
    };
    // The model was shown the current schema, so its answer has that
    // version - also without the field, which would otherwise read as 0
    // and run every migration over a current file.
    map.insert(
        "schemaVersion".into(),
        Value::from(CURRENT_PROJECT_SCHEMA_VERSION),
    );
    let project = load_project_settings_from_str(&raw.to_string()).map_err(|e| e.to_string())?;
    Ok(Built {
        project,
        note: note(answer),
        requests: Requests::default(),
    })
}

/// The JSON object in `answer`: the inside of a ```` ``` ```` block if there
/// is one, else from the first `{` to the last `}`.
pub fn json_object(answer: &str) -> Option<&str> {
    let text = match answer.find("```") {
        Some(start) => {
            let rest = &answer[start + 3..];
            // Skip the language tag ("json") up to the line end.
            let rest = &rest[rest.find('\n').map_or(0, |n| n + 1)..];
            rest.find("```").map_or(rest, |end| &rest[..end])
        }
        None => answer,
    };
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    (start < end).then(|| &text[start..=end])
}

/// What the model wrote before the project file: up to its ```` ``` ````
/// block, else up to its first `{`.
fn note(answer: &str) -> String {
    let end = answer
        .find("```")
        .or_else(|| answer.find('{'))
        .unwrap_or(answer.len());
    answer[..end].trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_note_is_the_text_before_the_project() {
        assert_eq!(note("Added a Median.\n```json\n{}\n```"), "Added a Median.");
        assert_eq!(note("Done: {\"a\":1}"), "Done:");
        assert_eq!(note("{\"a\":1}"), "");
    }
}
