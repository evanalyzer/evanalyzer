//! # evanalyzer_llm::prompt
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! The chat sent to the model: one system message (rules + the list of
//! all commands), each example as a user/assistant pair, the conversation
//! so far, then the request. The system message is the same for every
//! request, so a provider's prompt cache serves them all; what differs
//! goes into the last message: the task, the reference excerpts that
//! match it ([`excerpts`]), the current project and the user's prompt.
//! The excerpts get what the [`Budget`](crate::Budget) leaves after the
//! rest of the chat and the answer.
//!
//! An Ask takes two requests: the model first chooses the commands its
//! answer needs from the list of all ([`choose`]) - by what they do, which
//! a question needn't name ("noise" finds no Rolling Ball by its words) -
//! then gets their settings and the guide's sections about them.

use crate::excerpts::{self, tokens};
use crate::{LlmError, Message, PipelineRequest, Role, Task};
use evanalyzer_cfg::settings::images_settings::ImageList;
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use std::collections::BTreeSet;

const RULES: &str = "\
You are the AI assistant of EVAnalyzer, a bioimage analysis program. Each \
request says what to do:
- Build: create or change an image analysis project. A project is a JSON \
file described by project.schema.json; a Build request brings its file \
layout and the commands that match.
- Ask: answer a question about EVAnalyzer or about image processing.

Each request brings excerpts of what this version of EVAnalyzer documents, \
chosen to match it: parts of the JSON schemas of its files (a description \
of every command and setting), of the script reference and of the user \
guide. Every command is listed below; a command's settings are only in its \
excerpt. Rely on the excerpts. Where they say nothing, say so instead of \
guessing; never invent commands, settings or values.";

const BUILD: &str = "\
Task: Build. Create a project for the request below or, if a current \
project is given, change it as asked: you may add, remove or replace steps \
and pipelines.
Answer with one or two sentences saying what you did, then the complete \
project file in one ```json block. The project must be valid against \
project.schema.json: use only commands, fields and enum values it \
contains, no comments in the JSON. Keep everything of the current project \
the request does not ask to change, with its ids. New pipelines and steps \
get new unique ids. Only the pipelines, modules and classes of your project \
are used; the image list is shortened, leave it as it is.";

const ASK: &str = "\
Task: Ask. Answer the question below about EVAnalyzer or image processing. \
Do not write a project file; if the user wants the project changed, \
describe the steps and say that Build can apply them.
Your answer is shown in a narrow side panel (about 40 characters a line), \
in Markdown:
- Start with the answer itself in one or two sentences.
- Then at most 3 to 5 bullets or a short paragraph; about 150 words in \
all, unless the user asks for more.
- Name commands and settings as the program shows them; a command in bold \
(**Gaussian Blur**), a setting with its value in backticks \
(`Kernel size = 5`).
- No headings, no horizontal rules.
- To compare commands, use one table with exactly three columns: the \
command, what it is for, the settings to start with (each in its own \
backticks).
- A code block only for a script.";

const CHOOSE: &str = "\
Task: Choose commands. A project for the request below is built in a \
second step, which gets the settings of the commands you choose here - \
only of those. Choose from the list of all commands every command the \
project needs, in the order its steps would run: preprocessing, \
segmentation, objects, measurements. If a current project is given, \
choose the commands the requested change needs. Choose only commands of \
the list, at most 15.
Answer only with JSON: {\"commands\": [\"TYPE\", ...]}";

const ASK_CHOOSE: &str = "\
Task: Choose commands. The question below is answered in a second step, \
which gets the documentation of the commands you choose here - only of \
those. Choose from the list of all commands those the answer needs, the \
best fitting first, at most 5. Choose none if the question needs no \
command, e.g. a greeting or a general question.
Answer only with JSON: {\"commands\": [\"TYPE\", ...]}";

/// The most commands taken from a Build's [`choose`] answer.
pub const MAX_CHOSEN: usize = 15;

/// The most commands taken from an Ask's [`choose`] answer.
pub const MAX_ASK_CHOSEN: usize = 5;

/// The most tokens of guide excerpts in a [`choose`] request: enough for
/// the workflows that name the commands, so a large budget (Claude) doesn't
/// pay for more just to pick names.
pub const CHOOSE_EXCERPTS: usize = 16_000;

/// The chat for `task`: system message, examples, conversation, request.
pub fn build(task: Task, request: &PipelineRequest) -> Result<Vec<Message>, LlmError> {
    build_with(task, request, &[])
}

/// [`build`], with the commands `chosen` in a first request ([`choose`]):
/// their settings come first (for a Build after the file layout). An Ask
/// gets besides only the sections that match its question and the chosen
/// commands well ([`excerpts::ASK_MIN_SCORE`]), however large its budget.
pub fn build_with(
    task: Task,
    request: &PipelineRequest,
    chosen: &[String],
) -> Result<Vec<Message>, LlmError> {
    let task_text = match task {
        Task::Build => BUILD,
        Task::Ask => ASK,
    };
    let mut parts = Parts::new(request, task_text)?;
    let mut commands: Vec<String> = chosen.to_vec();
    if task == Task::Build {
        commands.extend(parts.in_use.iter().cloned());
    }
    // Every command fits (a large budget): all go, none left to chance.
    if task == Task::Build && chosen.is_empty() && all_commands_fit(&parts) {
        commands.extend(parts.chunks.iter().filter_map(|c| c.command.clone()));
    }
    let must = excerpts::must(&parts.chunks, task, &commands);
    let (share, min_score) = match task {
        Task::Build => (excerpts::BUILD_COMMAND_SHARE, 0.0),
        Task::Ask => (0.0, excerpts::ASK_MIN_SCORE),
    };
    let query = query(request);
    let picked = excerpts::pick(&parts.chunks, &query, &must, share, min_score, parts.left);
    let text = parts.request(task_text, &picked);
    parts.messages.push(Message::new(Role::User, text));
    Ok(parts.messages)
}

/// The first request of a `task`: the model chooses the commands it needs
/// from the list of all. `None` if there is nothing to choose - then one
/// request does:
/// - A Build whose budget can't hold the settings of every command (else
///   it gets them all), helped by the guide's sections that match the
///   request.
/// - An Ask with the list of commands and the question only, no excerpts:
///   the model knows from what the commands do which fit (`None` if the
///   references have no commands).
pub fn choose(task: Task, request: &PipelineRequest) -> Result<Option<Vec<Message>>, LlmError> {
    if task == Task::Ask {
        if excerpts::catalog(request.references).is_empty() {
            return Ok(None);
        }
        let mut parts = Parts::new(request, ASK_CHOOSE)?;
        let text = parts.request(ASK_CHOOSE, &[]);
        parts.messages.push(Message::new(Role::User, text));
        return Ok(Some(parts.messages));
    }
    let parts = Parts::new(request, BUILD)?;
    if all_commands_fit(&parts) {
        return Ok(None);
    }
    let mut parts = Parts::new(request, CHOOSE)?;
    // The guide's prose only: the schemas are what the second step gets.
    let texts: Vec<excerpts::Chunk> = std::mem::take(&mut parts.chunks)
        .into_iter()
        .filter(|c| !c.source.ends_with(".json"))
        .collect();
    let query = query(request);
    let picked = excerpts::pick(
        &texts,
        &query,
        &[],
        0.0,
        0.0,
        parts.left.min(CHOOSE_EXCERPTS),
    );
    let text = parts.request(CHOOSE, &picked);
    parts.messages.push(Message::new(Role::User, text));
    Ok(Some(parts.messages))
}

/// The commands a [`choose`] answer names, in its order: every word that
/// is a command type of `references`, at most `at_most` ([`MAX_CHOSEN`],
/// [`MAX_ASK_CHOSEN`]). Whatever else the answer holds (thinking, a
/// sentence, broken JSON) is ignored.
pub fn read_chosen(answer: &str, references: &[crate::Reference], at_most: usize) -> Vec<String> {
    let chunks = excerpts::chunks(references);
    let known: BTreeSet<&str> = chunks.iter().filter_map(|c| c.command.as_deref()).collect();
    let mut chosen: Vec<String> = Vec::new();
    for word in answer.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
        if known.contains(word) && !chosen.iter().any(|c| c == word) {
            chosen.push(word.to_owned());
            if chosen.len() == at_most {
                break;
            }
        }
    }
    chosen
}

/// Whether the file layout and every command's settings fit what a
/// request leaves for excerpts.
fn all_commands_fit(parts: &Parts) -> bool {
    let all: usize = parts
        .chunks
        .iter()
        .filter(|c| c.layout || c.command.is_some())
        .map(excerpts::cost)
        .sum();
    all <= parts.left
}

/// What every request is made of, and the tokens it leaves for excerpts.
struct Parts {
    /// System message, examples, conversation - without the request.
    messages: Vec<Message>,
    /// Context, current project and the user's prompt.
    rest: String,
    chunks: Vec<excerpts::Chunk>,
    /// The commands of the current project.
    in_use: BTreeSet<String>,
    /// Tokens left for the excerpts.
    left: usize,
}

impl Parts {
    fn new(request: &PipelineRequest, task_text: &str) -> Result<Self, LlmError> {
        let mut messages =
            Vec::with_capacity(2 + 2 * request.examples.len() + request.history.len());
        let mut system = String::from(RULES);
        let catalog = excerpts::catalog(request.references);
        if !catalog.is_empty() {
            system.push_str("\n\nAll commands (type: what it does):\n");
            system.push_str(&catalog);
        }
        messages.push(Message::new(Role::System, system));
        for example in request.examples {
            messages.push(Message::new(Role::User, example.prompt.clone()));
            messages.push(Message::new(Role::Assistant, example.project.clone()));
        }
        messages.extend(request.history.iter().cloned());

        let project = request
            .project
            .map(|p| serde_json::to_value(shortened(p)))
            .transpose()
            .map_err(|e| LlmError::Backend(format!("cannot write the project: {e}")))?;
        let rest = request_text(request, project.as_ref());
        let used = messages.iter().map(|m| tokens(&m.content)).sum::<usize>()
            + tokens(task_text)
            + tokens(EXCERPTS)
            + tokens(&rest);
        let left = request
            .budget
            .context
            .saturating_sub(used)
            .saturating_sub(request.budget.answer);
        let chunks = excerpts::chunks(request.references);
        let in_use = project
            .as_ref()
            .map(|p| excerpts::used_commands(&chunks, p))
            .unwrap_or_default();
        Ok(Self {
            messages,
            rest,
            chunks,
            in_use,
            left,
        })
    }

    /// The last message: the task, the excerpts, the rest.
    fn request(&self, task_text: &str, picked: &[&excerpts::Chunk]) -> String {
        let mut text = String::from(task_text);
        if !picked.is_empty() {
            text.push_str(EXCERPTS);
            text.push_str(&excerpts::render(picked));
        }
        text.push_str(&self.rest);
        text
    }
}

/// The heading of the excerpts in the request.
const EXCERPTS: &str = "\n\nReference excerpts (the parts of EVAnalyzer's documentation \
that match this request):\n";

/// What the excerpts are ranked by: the prompt, the user's two prompts
/// before it (a follow-up such as "and its settings?" names little) and
/// the context. Not the commands of the project: they'd match half the
/// guide for a question about none of them.
fn query(request: &PipelineRequest) -> String {
    let mut query = String::from(request.user_prompt);
    let earlier = request
        .history
        .iter()
        .rev()
        .filter(|m| m.role == Role::User)
        .take(2);
    for message in earlier {
        query.push('\n');
        query.push_str(&message.content);
    }
    query.push('\n');
    query.push_str(request.context);
    query
}

/// How many images of the project's list the model sees: enough for their
/// channels, while a list of thousands would fill the request.
pub const SHOWN_IMAGES: usize = 3;

/// `project` with only the first [`SHOWN_IMAGES`] images of its list.
fn shortened(project: &ProjectSettings) -> ProjectSettings {
    let mut shown = project.clone();
    if project.images.list.0.len() > SHOWN_IMAGES {
        let first = project
            .images
            .list
            .0
            .iter()
            .take(SHOWN_IMAGES)
            .map(|(path, entry)| (path.clone(), entry.clone()))
            .collect();
        shown.images.list = ImageList(std::sync::Arc::new(first));
    }
    shown
}

/// The message after a Build answer that didn't load.
pub fn correction(problem: &str) -> String {
    format!(
        "Your answer is not a valid project file:\n{problem}\n\n\
         Answer again: one sentence, then the complete corrected project \
         file in one ```json block."
    )
}

/// The request after the task and the excerpts: the context, the current
/// project (`shown`: shortened, as JSON, without indentation - it costs
/// tokens and tells the model nothing) and the user's prompt.
fn request_text(request: &PipelineRequest, shown: Option<&serde_json::Value>) -> String {
    let mut text = String::new();
    if !request.context.is_empty() {
        text.push_str("\n\nContext:\n");
        text.push_str(request.context);
    }
    if let (Some(project), Some(shown)) = (request.project, shown) {
        text.push_str("\n\nCurrent project:\n");
        text.push_str(&shown.to_string());
        let all = project.images.list.0.len();
        if all > SHOWN_IMAGES {
            text.push_str(&format!(
                "\n(The image list shows {SHOWN_IMAGES} of its {all} images.)"
            ));
        }
    }
    text.push_str("\n\nRequest:\n");
    text.push_str(request.user_prompt);
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use evanalyzer_cfg::settings::images_settings::ImageEntry;
    use std::path::PathBuf;
    use std::sync::Arc;

    /// A long image list goes to the model shortened, with its size.
    #[test]
    fn the_image_list_is_shortened() {
        let mut project = ProjectSettings::default();
        let list = (0..5)
            .map(|i| {
                (
                    PathBuf::from(format!("img_{i}.tif")),
                    Arc::new(ImageEntry::default()),
                )
            })
            .collect();
        project.images.list = ImageList(Arc::new(list));
        let request = PipelineRequest {
            user_prompt: "x",
            references: &[],
            project: Some(&project),
            examples: &[],
            history: &[],
            context: "",
            budget: crate::Budget::UNLIMITED,
        };
        let shown = serde_json::to_value(shortened(&project)).unwrap();
        let text = request_text(&request, Some(&shown));
        assert!(text.contains("img_2.tif"));
        assert!(!text.contains("img_3.tif"));
        assert!(text.contains("shows 3 of its 5 images"));
    }
}
