//! # evanalyzer_llm::prompt
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! The chat sent to the model: one system message (rules + references),
//! each example as a user/assistant pair, the conversation so far, then
//! the request. The system message is the same for every task, so a
//! provider's prompt cache serves Build and Ask alike; what the task asks
//! goes into the last message.

use crate::{LlmError, Message, PipelineRequest, Role, Task};

const RULES: &str = "\
You are the AI assistant of EVAnalyzer, a bioimage analysis program. Each \
request says what to do:
- Build: create or change an image analysis project. A project is a JSON \
file described by project.schema.json below.
- Ask: answer a question about EVAnalyzer or about image processing.

The reference below is what this version of EVAnalyzer documents: the JSON \
schemas of its files with a description of every command and setting, the \
script reference and the user guide. Rely on it. Where it says nothing, say \
so instead of guessing; never invent commands, settings or values.";

const BUILD: &str = "\
Task: Build. Create a project for the request below or, if a current \
project is given, change it as asked: you may add, remove or replace steps \
and pipelines.
Answer with one or two sentences saying what you did, then the complete \
project file in one ```json block. The project must be valid against \
project.schema.json: use only commands, fields and enum values it \
contains, no comments in the JSON. Keep everything of the current project \
the request does not ask to change, with its ids. New pipelines and steps \
get new unique ids.";

const ASK: &str = "\
Task: Ask. Answer the question below about EVAnalyzer or image processing: \
short and practical, in Markdown. Name commands and settings as the program \
shows them. Do not write a project file; if the user wants the project \
changed, describe the steps and say that Build can apply them.";

/// The chat for `task`: system message, examples, conversation, request.
pub fn build(task: Task, request: &PipelineRequest) -> Result<Vec<Message>, LlmError> {
    let mut messages = Vec::with_capacity(2 + 2 * request.examples.len() + request.history.len());
    let mut system = String::from(RULES);
    for reference in request.references {
        system.push_str("\n\n=== ");
        system.push_str(reference.name);
        system.push_str(" ===\n");
        system.push_str(&compact(reference.text));
    }
    messages.push(Message::new(Role::System, system));
    for example in request.examples {
        messages.push(Message::new(Role::User, example.prompt.clone()));
        messages.push(Message::new(Role::Assistant, example.project.clone()));
    }
    messages.extend(request.history.iter().cloned());
    messages.push(Message::new(Role::User, request_text(task, request)?));
    Ok(messages)
}

/// `json` without its indentation: a pretty-printed schema is about 30 %
/// whitespace, which costs tokens and tells the model nothing. Text that
/// isn't JSON (Markdown, the user guide) stays as it is.
fn compact(json: &str) -> std::borrow::Cow<'_, str> {
    match serde_json::from_str::<serde_json::Value>(json) {
        Ok(value) => value.to_string().into(),
        Err(_) => json.into(),
    }
}

/// The message after a Build answer that didn't load.
pub fn correction(problem: &str) -> String {
    format!(
        "Your answer is not a valid project file:\n{problem}\n\n\
         Answer again: one sentence, then the complete corrected project \
         file in one ```json block."
    )
}

fn request_text(task: Task, request: &PipelineRequest) -> Result<String, LlmError> {
    let mut text = String::from(match task {
        Task::Build => BUILD,
        Task::Ask => ASK,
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
