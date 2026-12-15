//! # evanalyzer_llm::reply
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! Reads the project file out of the model's answer and checks it. Every
//! error is a text for the model, sent back to it for a correction.

use evanalyzer_cfg::settings::pipeline_settings::StepContent;
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use evanalyzer_cfg::{CURRENT_PROJECT_SCHEMA_VERSION, load_project_settings_from_str};
use serde_json::Value;

use crate::Task;

/// The project in `answer`, loaded like a saved project file. For
/// [`Task::AdaptParameters`] also checked against `current`.
pub fn read(
    task: Task,
    answer: &str,
    current: Option<&ProjectSettings>,
) -> Result<ProjectSettings, String> {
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
    if task == Task::AdaptParameters
        && let Some(current) = current
    {
        same_steps(current, &project)?;
    }
    Ok(project)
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

/// Every pipeline and step of `before` is still there in `after`, in the
/// same order, with the same command or module.
fn same_steps(before: &ProjectSettings, after: &ProjectSettings) -> Result<(), String> {
    if before.pipelines.len() != after.pipelines.len() {
        return Err(format!(
            "only setting values may change, but the number of pipelines went from {} to {}",
            before.pipelines.len(),
            after.pipelines.len()
        ));
    }
    for (b, a) in before.pipelines.iter().zip(&after.pipelines) {
        if b.id != a.id || b.steps.len() != a.steps.len() {
            return Err(format!(
                "only setting values may change, but pipeline \u{201c}{}\u{201d} lost, gained or replaced steps",
                b.name
            ));
        }
        for (i, (bs, as_)) in b.steps.iter().zip(&a.steps).enumerate() {
            let same = bs.id == as_.id
                && match (&bs.content, &as_.content) {
                    (StepContent::Command(x), StepContent::Command(y)) => {
                        std::mem::discriminant(x) == std::mem::discriminant(y)
                    }
                    (StepContent::Module(x), StepContent::Module(y)) => x.key == y.key,
                    _ => false,
                };
            if !same {
                return Err(format!(
                    "only setting values may change, but step {} of pipeline \u{201c}{}\u{201d} was replaced",
                    i + 1,
                    b.name
                ));
            }
        }
    }
    Ok(())
}
