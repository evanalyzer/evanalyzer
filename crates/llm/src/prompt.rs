//! # evanalyzer_llm::prompt
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! The chat sent to the model: one system message (rules + schema), each
//! example as a user/assistant pair, then the request.

use crate::{LlmError, Message, PipelineRequest, Role, Task};

const RULES: &str = "\
You create and change image analysis projects of EVAnalyzer, a bioimage \
analysis program. A project is a JSON file; its JSON schema follows below.

Rules:
- Answer with exactly one JSON object: the complete project file. No text \
before or after it, no comments inside it.
- The project must be valid against the schema. Use only commands, fields \
and enum values the schema contains.
- Keep everything of the current project the request does not ask to \
change, with its ids.
- New pipelines and steps get new unique ids.";

/// The chat for `task`: system message, examples, request.
pub fn build(task: Task, request: &PipelineRequest) -> Result<Vec<Message>, LlmError> {
    let mut messages = Vec::with_capacity(2 + 2 * request.examples.len());
    messages.push(Message::new(
        Role::System,
        format!(
            "{RULES}\n\nProject file JSON schema:\n{}",
            compact(request.project_schema)
        ),
    ));
    for example in request.examples {
        messages.push(Message::new(Role::User, example.prompt.clone()));
        messages.push(Message::new(Role::Assistant, example.project.clone()));
    }
    messages.push(Message::new(Role::User, request_text(task, request)?));
    Ok(messages)
}

/// `json` without its indentation: the pretty-printed project schema is
/// about 30 % whitespace, which costs tokens and tells the model nothing.
/// Text that isn't JSON stays as it is.
fn compact(json: &str) -> std::borrow::Cow<'_, str> {
    match serde_json::from_str::<serde_json::Value>(json) {
        Ok(value) => value.to_string().into(),
        Err(_) => json.into(),
    }
}

/// The message after an answer that didn't load.
pub fn correction(problem: &str) -> String {
    format!(
        "Your answer is not a valid project file:\n{problem}\n\n\
         Answer again with the complete corrected project file only."
    )
}

fn request_text(task: Task, request: &PipelineRequest) -> Result<String, LlmError> {
    let mut text = String::from(match task {
        Task::Generate => {
            "Create a new project for the request below. If a current project \
             is given, take over its images, channels and classes where they fit."
        }
        Task::Adapt => {
            "Change the current project as the request below asks. You may add, \
             remove or replace steps and pipelines."
        }
        Task::AdaptParameters => {
            "Change only setting values of the current project's steps as the \
             request below asks. Do not add, remove, reorder or replace any \
             pipeline or step and keep every step's command or module."
        }
    });
    if !request.context.is_empty() {
        text.push_str("\n\nContext:\n");
        text.push_str(request.context);
    }
    if let Some(project) = request.project {
        let json = serde_json::to_string_pretty(project)
            .map_err(|e| LlmError::Backend(format!("cannot write the project: {e}")))?;
        text.push_str("\n\nCurrent project:\n");
        text.push_str(&json);
    }
    text.push_str("\n\nRequest:\n");
    text.push_str(request.user_prompt);
    Ok(text)
}
