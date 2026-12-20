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
//! An Ask takes one request ([`ask`]): the manual's pages that match the
//! question, found without the model ([`help`]), numbered for the model
//! to cite. The list of all commands only goes with a large budget: a
//! small model needs its few thousand tokens for the manual.
//!
//! [`preview`] shows a request before it goes ("What is sent"): the same
//! chat, split into its [`Part`]s. The last message is built from these
//! parts, so what the preview shows is what is sent.

use crate::excerpts::{self, tokens};
use crate::help::{self, Source};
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
guide. Rely on the excerpts. Where they say nothing, say so instead of \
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
Task: Ask. Answer the question below about EVAnalyzer or image processing \
from the numbered excerpts of EVAnalyzer's manual. What you say about \
EVAnalyzer - its commands, settings, menus and files - must come from \
them: cite the excerpt after the sentence as [1], [2]. If they don't cover \
the question, say that the manual doesn't say; don't guess. General image \
processing knowledge needs no excerpt. Match the question: a how-to \
question gets the steps, a problem gets an approach with the commands in \
the order they would run. Do not write a project file; if the user wants \
the project changed, describe the steps and say that Build can apply them.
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

/// The most commands taken from a Build's [`choose`] answer.
pub const MAX_CHOSEN: usize = 15;

/// The smallest budget an Ask also gets the list of all commands with
/// (about 3,300 tokens): below, the manual's excerpts need the room.
pub const ASK_CATALOG_CONTEXT: usize = 32_000;

/// The most tokens of manual excerpts an Ask gets: enough for five pages'
/// sections, so a large budget (Claude) doesn't pay for more.
pub const ASK_EXCERPTS: usize = 12_000;

/// The most tokens of guide excerpts in a [`choose`] request: enough for
/// the workflows that name the commands, so a large budget (Claude) doesn't
/// pay for more just to pick names.
pub const CHOOSE_EXCERPTS: usize = 16_000;

/// The chat for `task`: system message, examples, conversation, request.
/// A Build's without commands chosen first, an Ask's as [`ask`] makes it.
pub fn build(task: Task, request: &PipelineRequest) -> Result<Vec<Message>, LlmError> {
    match task {
        Task::Build => build_with(request, &[]),
        Task::Ask => Ok(ask(request)?.messages),
    }
}

/// A Build's chat, with the commands `chosen` in a first request
/// ([`choose`]): the file layout, then their settings first.
pub fn build_with(request: &PipelineRequest, chosen: &[String]) -> Result<Vec<Message>, LlmError> {
    Ok(build_pieces(request, chosen)?.0)
}

/// [`build_with`], with the parts of its last message.
fn build_pieces(
    request: &PipelineRequest,
    chosen: &[String],
) -> Result<(Vec<Message>, Vec<Piece>), LlmError> {
    let mut parts = Parts::new(request, BUILD, true)?;
    let mut commands: Vec<String> = chosen.to_vec();
    commands.extend(parts.in_use.iter().cloned());
    // Every command fits (a large budget): all go, none left to chance.
    if chosen.is_empty() && all_commands_fit(&parts) {
        commands.extend(parts.chunks.iter().filter_map(|c| c.command.clone()));
    }
    let must = excerpts::must(&parts.chunks, &commands);
    let query = query(request);
    let picked = excerpts::pick(
        &parts.chunks,
        &query,
        &must,
        excerpts::BUILD_COMMAND_SHARE,
        0.0,
        parts.left,
    );
    let pieces = parts.request(BUILD, &picked);
    parts
        .messages
        .push(request_message(request, joined(&pieces)));
    Ok((parts.messages, pieces))
}

/// An Ask's chat and the manual's pages it is answered from.
#[derive(Debug, Clone)]
pub struct AskChat {
    pub messages: Vec<Message>,
    /// Numbered from 1 as the excerpts are: what the model cites.
    pub sources: Vec<Source>,
}

/// An Ask: the rules (with the list of all commands from
/// [`ASK_CATALOG_CONTEXT`] on), the conversation, then the task, the
/// manual's excerpts that match the question ([`help::find`], at most
/// [`ASK_EXCERPTS`] tokens), the current project and the question. The
/// project is left out where it would take more than a third of the
/// budget: the manual matters more for an answer.
pub fn ask(request: &PipelineRequest) -> Result<AskChat, LlmError> {
    Ok(ask_pieces(request)?.0)
}

/// [`ask`], with the parts of its last message.
fn ask_pieces(request: &PipelineRequest) -> Result<(AskChat, Vec<Piece>), LlmError> {
    let mut messages = Vec::with_capacity(2 + request.history.len());
    messages.push(Message::new(
        Role::System,
        system(request, request.budget.context >= ASK_CATALOG_CONTEXT),
    ));
    messages.extend(request.history.iter().cloned());

    let project = request
        .project
        .map(|p| serde_json::to_value(shortened(p)))
        .transpose()
        .map_err(|e| LlmError::Backend(format!("cannot write the project: {e}")))?;
    let mut rest = request_pieces(request, project.as_ref());
    if project.is_some() && tokens(&joined(&rest)) > request.budget.context / 3 {
        rest = request_pieces(request, None);
        rest.insert(
            0,
            (
                PartKind::Project,
                "\n\n(The current project is left out: too large for this model.)".into(),
            ),
        );
    }
    if !request.modules.is_empty() {
        rest.insert(
            0,
            (
                PartKind::Modules,
                format!("{ASK_MODULES}{}", request.modules),
            ),
        );
    }
    let used = messages.iter().map(Message::tokens).sum::<usize>()
        + picture_tokens(request)
        + tokens(ASK)
        + tokens(ASK_HEADING)
        + tokens(&joined(&rest));
    let left = request
        .budget
        .context
        .saturating_sub(used)
        .saturating_sub(request.budget.answer)
        .min(ASK_EXCERPTS);
    let found = help::find(request, left);

    let mut pieces = vec![(PartKind::Task, ASK.to_string())];
    if !found.text.is_empty() {
        pieces.push((PartKind::Excerpts, format!("{ASK_HEADING}{}", found.text)));
    }
    pieces.extend(rest);
    messages.push(request_message(request, joined(&pieces)));
    let chat = AskChat {
        messages,
        sources: found.sources,
    };
    Ok((chat, pieces))
}

/// The heading of the user's library modules in an Ask.
const ASK_MODULES: &str = "\n\nModules in the user's library (each is added as one step; \
recommend one by its exact name where it fits):\n";

/// The heading of the facts of the request's pictures.
const PICTURES: &str = "\n\nPictures of the user's image come with this request, in this \
order. They show the image as the viewer displays it (8-bit, the channels in their \
display colours and contrast), so brightness in them is not the measured intensity. \
Use the facts below for sizes and scale:";

/// The heading of an Ask's excerpts.
const ASK_HEADING: &str = "\n\nManual excerpts (numbered; cite them as [n]):\n";

/// The first request of a Build whose budget can't hold the settings of
/// every command: the model chooses the commands it needs from the list
/// of all, helped by the guide's sections that match the request. `None`
/// if all fit - then one request does - and always for an Ask (its pages
/// are found by [`help::find`]).
pub fn choose(task: Task, request: &PipelineRequest) -> Result<Option<Vec<Message>>, LlmError> {
    Ok(choose_pieces(task, request)?.map(|(messages, _)| messages))
}

/// [`choose`], with the parts of its last message.
fn choose_pieces(
    task: Task,
    request: &PipelineRequest,
) -> Result<Option<(Vec<Message>, Vec<Piece>)>, LlmError> {
    if task == Task::Ask {
        return Ok(None);
    }
    let parts = Parts::new(request, BUILD, true)?;
    if all_commands_fit(&parts) {
        return Ok(None);
    }
    let mut parts = Parts::new(request, CHOOSE, true)?;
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
    let pieces = parts.request(CHOOSE, &picked);
    parts
        .messages
        .push(request_message(request, joined(&pieces)));
    Ok(Some((parts.messages, pieces)))
}

/// The commands a [`choose`] answer names, in its order: every word that
/// is a command type of `references`, at most `at_most` ([`MAX_CHOSEN`]).
/// Whatever else the answer holds (thinking, a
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
    /// Context, pictures, current project and the user's prompt.
    rest: Vec<Piece>,
    chunks: Vec<excerpts::Chunk>,
    /// The commands of the current project.
    in_use: BTreeSet<String>,
    /// Tokens left for the excerpts.
    left: usize,
}

impl Parts {
    fn new(request: &PipelineRequest, task_text: &str, catalog: bool) -> Result<Self, LlmError> {
        let mut messages =
            Vec::with_capacity(2 + 2 * request.examples.len() + request.history.len());
        messages.push(Message::new(Role::System, system(request, catalog)));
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
        let rest = request_pieces(request, project.as_ref());
        let used = messages.iter().map(Message::tokens).sum::<usize>()
            + picture_tokens(request)
            + tokens(task_text)
            + tokens(EXCERPTS)
            + tokens(&joined(&rest));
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

    /// The last message's parts: the task, the excerpts, the rest.
    fn request(&self, task_text: &str, picked: &[&excerpts::Chunk]) -> Vec<Piece> {
        let mut pieces = vec![(PartKind::Task, task_text.to_string())];
        if !picked.is_empty() {
            pieces.push((
                PartKind::Excerpts,
                format!("{EXCERPTS}{}", excerpts::render(picked)),
            ));
        }
        pieces.extend(self.rest.iter().cloned());
        pieces
    }
}

/// The rules, with the list of all commands if `catalog` (and there is a
/// project schema). The same for Build and Ask, so a provider's prompt
/// cache serves both.
fn system(request: &PipelineRequest, catalog: bool) -> String {
    let mut system = String::from(RULES);
    let list = if catalog {
        excerpts::catalog(request.references)
    } else {
        String::new()
    };
    if !list.is_empty() {
        system.push_str(
            "\n\nEvery command (type: what it does); a command's settings are only in \
             its excerpt:\n",
        );
        system.push_str(&list);
    }
    system
}

/// The heading of the excerpts in the request.
const EXCERPTS: &str = "\n\nReference excerpts (the parts of EVAnalyzer's documentation \
that match this request):\n";

/// What the excerpts are ranked by: the prompt, the user's two prompts
/// before it (a follow-up such as "and its settings?" names little) and
/// the context. Not the commands of the project: they'd match half the
/// guide for a question about none of them.
pub(crate) fn query(request: &PipelineRequest) -> String {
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

/// The request's user message: its text with the request's pictures.
fn request_message(request: &PipelineRequest, text: String) -> Message {
    let mut message = Message::new(Role::User, text);
    message.pictures = request.pictures.to_vec();
    message
}

/// About how many tokens the model reads for the request's pictures.
fn picture_tokens(request: &PipelineRequest) -> usize {
    request.pictures.iter().map(crate::Picture::tokens).sum()
}

/// The message after a Build answer that didn't load.
pub fn correction(problem: &str) -> String {
    format!(
        "Your answer is not a valid project file:\n{problem}\n\n\
         Answer again: one sentence, then the complete corrected project \
         file in one ```json block."
    )
}

/// A part of the last message: what it is and its text.
type Piece = (PartKind, String);

/// The last message's text: its parts one after the other.
fn joined(pieces: &[Piece]) -> String {
    pieces.iter().map(|(_, text)| text.as_str()).collect()
}

/// The request after the task and the excerpts: the context, each
/// picture's facts (the first under the pictures' heading), the current
/// project (`shown`: shortened, as JSON, without indentation - it costs
/// tokens and tells the model nothing) and the user's prompt.
fn request_pieces(request: &PipelineRequest, shown: Option<&serde_json::Value>) -> Vec<Piece> {
    let mut pieces = Vec::new();
    if !request.context.is_empty() {
        pieces.push((
            PartKind::Context,
            format!("\n\nContext:\n{}", request.context),
        ));
    }
    for (i, picture) in request.pictures.iter().enumerate() {
        let heading = if i == 0 { PICTURES } else { "" };
        pieces.push((
            PartKind::Picture,
            format!(
                "{heading}\n\nPicture {} \"{}\":\n{}",
                i + 1,
                picture.name,
                picture.facts
            ),
        ));
    }
    if let (Some(project), Some(shown)) = (request.project, shown) {
        let mut text = format!("\n\nCurrent project:\n{shown}");
        let all = project.images.list.0.len();
        if all > SHOWN_IMAGES {
            text.push_str(&format!(
                "\n(The image list shows {SHOWN_IMAGES} of its {all} images.)"
            ));
        }
        pieces.push((PartKind::Project, text));
    }
    pieces.push((
        PartKind::Request,
        format!("\n\nRequest:\n{}", request.user_prompt),
    ));
    pieces
}

/// What a part of a request is: [`preview`] lists a request by its parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PartKind {
    /// EVAnalyzer's rules for the model: the system message's start.
    Rules,
    /// The list of all commands, one line each (in the system message).
    Commands,
    /// The worked examples.
    Examples,
    /// The conversation so far: the user's earlier prompts and answers.
    Earlier,
    /// What the model is asked to do.
    Task,
    /// The parts of EVAnalyzer's documentation that match the request.
    Excerpts,
    /// The user's library modules (an Ask).
    Modules,
    /// More about the image.
    Context,
    /// A picture's facts; its PNG goes with the message.
    Picture,
    /// The current project, shortened - or that it is left out.
    Project,
    /// The user's prompt.
    Request,
}

impl PartKind {
    /// Written by EVAnalyzer, the same for everyone; else the user's own
    /// data.
    pub fn from_evanalyzer(self) -> bool {
        matches!(
            self,
            Self::Rules | Self::Commands | Self::Examples | Self::Task | Self::Excerpts
        )
    }
}

/// One part of a request, as [`preview`] shows it.
#[derive(Debug, Clone)]
pub struct Part {
    pub kind: PartKind,
    /// Its text as sent. The earlier messages' parts are the messages one
    /// after the other, each under who wrote it.
    pub text: String,
    /// A [`PartKind::Picture`]'s picture.
    pub picture: Option<crate::Picture>,
}

impl Part {
    /// About how many tokens the model reads for it.
    pub fn tokens(&self) -> usize {
        tokens(&self.text) + self.picture.as_ref().map_or(0, crate::Picture::tokens)
    }
}

/// One request as it will be sent, for the user to read before it goes.
#[derive(Debug, Clone)]
pub struct Preview {
    /// What it does: "Choose commands", "Build" or "Ask".
    pub label: &'static str,
    /// Exactly what goes. `false` for a Build's second request: its
    /// excerpts are the settings of the commands the model picks in the
    /// first, so here they are only the ones the request itself matches.
    pub exact: bool,
    /// The chat as the model gets it.
    pub messages: Vec<Message>,
    pub parts: Vec<Part>,
}

/// The requests `task` sends for `request`, each split into its parts -
/// built as sending builds them, without sending. A Build takes one
/// request, or two if the model must first choose its commands
/// ([`choose`]); the corrections after an invalid answer aren't known
/// before.
pub fn preview(task: Task, request: &PipelineRequest) -> Result<Vec<Preview>, LlmError> {
    let one = |label, exact, (messages, pieces): (Vec<Message>, Vec<Piece>)| Preview {
        label,
        exact,
        parts: parts_of(request, &messages, pieces),
        messages,
    };
    Ok(match task {
        Task::Ask => {
            let (chat, pieces) = ask_pieces(request)?;
            vec![one("Ask", true, (chat.messages, pieces))]
        }
        Task::Build => match choose_pieces(task, request)? {
            Some(first) => vec![
                one("Choose commands", true, first),
                one("Build", false, build_pieces(request, &[])?),
            ],
            None => vec![one("Build", true, build_pieces(request, &[])?)],
        },
    })
}

/// The parts of a request's chat: the system message's rules and list of
/// commands, the examples, the conversation, then the last message's
/// `pieces`, each picture with its own.
fn parts_of(request: &PipelineRequest, messages: &[Message], pieces: Vec<Piece>) -> Vec<Part> {
    let part = |kind, text: String| Part {
        kind,
        text,
        picture: None,
    };
    let mut parts = Vec::with_capacity(pieces.len() + 4);
    let (system, rest) = messages
        .split_first()
        .expect("a chat starts with its rules");
    let (rules, commands) = system
        .content
        .split_at(RULES.len().min(system.content.len()));
    parts.push(part(PartKind::Rules, rules.to_string()));
    if !commands.is_empty() {
        parts.push(part(PartKind::Commands, commands.to_string()));
    }
    let earlier = &rest[..rest.len().saturating_sub(1)];
    let (examples, history) = earlier.split_at((2 * request.examples.len()).min(earlier.len()));
    for (kind, chat) in [(PartKind::Examples, examples), (PartKind::Earlier, history)] {
        if !chat.is_empty() {
            parts.push(part(kind, conversation(chat)));
        }
    }
    let mut pictures = request.pictures.iter();
    parts.extend(pieces.into_iter().map(|(kind, text)| {
        Part {
            picture: (kind == PartKind::Picture)
                .then(|| pictures.next().cloned())
                .flatten(),
            kind,
            text,
        }
    }));
    parts
}

/// Messages one after the other, each under who wrote it.
fn conversation(messages: &[Message]) -> String {
    messages
        .iter()
        .map(|m| {
            let who = match m.role {
                Role::User => "User",
                Role::Assistant => "Model",
                Role::System => "System",
            };
            format!("{who}:\n{}", m.content)
        })
        .collect::<Vec<_>>()
        .join("\n\n")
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
            pictures: &[],
            modules: "",
            budget: crate::Budget::UNLIMITED,
        };
        let shown = serde_json::to_value(shortened(&project)).unwrap();
        let text = joined(&request_pieces(&request, Some(&shown)));
        assert!(text.contains("img_2.tif"));
        assert!(!text.contains("img_3.tif"));
        assert!(text.contains("shows 3 of its 5 images"));
    }

    /// "What is sent" shows the chat that sending builds, request by
    /// request: its parts make up the system message and the last
    /// message exactly, a picture's part carries the picture, and a Build
    /// too large for one request shows both, the second not exact.
    #[test]
    fn a_preview_is_the_chat_that_is_sent_in_its_parts() {
        let project = ProjectSettings::default();
        let history = [
            Message::new(Role::User, "How do I open a folder?"),
            Message::new(Role::Assistant, "Use Other folder."),
        ];
        let picture = crate::Picture {
            name: "Region 1".into(),
            png: Arc::from(&b"png"[..]),
            width: 300,
            height: 200,
            facts: "Shows all of it.".into(),
        };
        let small = crate::Budget {
            context: 30_000,
            answer: 4_000,
        };
        for task in [Task::Ask, Task::Build] {
            for budget in [crate::Budget::UNLIMITED, small] {
                let request = PipelineRequest {
                    user_prompt: "count the nuclei",
                    references: crate::references(),
                    project: Some(&project),
                    examples: &[],
                    history: &history,
                    context: "",
                    pictures: std::slice::from_ref(&picture),
                    modules: if task == Task::Ask {
                        "- Nuclei: finds nuclei"
                    } else {
                        ""
                    },
                    budget,
                };
                let previews = preview(task, &request).unwrap();
                let sent = match task {
                    Task::Ask => vec![ask(&request).unwrap().messages],
                    Task::Build => {
                        let mut chats: Vec<_> =
                            choose(task, &request).unwrap().into_iter().collect();
                        chats.push(build_with(&request, &[]).unwrap());
                        chats
                    }
                };
                let shown: Vec<Vec<Message>> =
                    previews.iter().map(|p| p.messages.clone()).collect();
                assert_eq!(shown, sent, "{task:?}");
                for p in &previews {
                    let text = |kinds: &dyn Fn(PartKind) -> bool| -> String {
                        p.parts
                            .iter()
                            .filter(|x| kinds(x.kind))
                            .map(|x| x.text.as_str())
                            .collect()
                    };
                    assert_eq!(
                        text(&|k| matches!(k, PartKind::Rules | PartKind::Commands)),
                        p.messages[0].content
                    );
                    assert_eq!(
                        text(&|k| k >= PartKind::Task),
                        p.messages.last().unwrap().content
                    );
                    assert!(
                        text(&|k| k == PartKind::Earlier).contains("Model:\nUse Other folder.")
                    );
                    let shot = p
                        .parts
                        .iter()
                        .find(|x| x.kind == PartKind::Picture)
                        .unwrap();
                    assert_eq!(shot.picture.as_ref(), Some(&picture));
                    assert!(shot.text.contains("Shows all of it."));
                    assert_eq!(p.parts.last().unwrap().kind, PartKind::Request);
                    assert_eq!(
                        p.parts.iter().any(|x| x.kind == PartKind::Modules),
                        task == Task::Ask
                    );
                }
                let exact: Vec<bool> = previews.iter().map(|p| p.exact).collect();
                match (task, budget == small) {
                    (Task::Build, true) => assert_eq!(exact, [true, false]),
                    _ => assert_eq!(exact, [true]),
                }
            }
        }
    }
}
