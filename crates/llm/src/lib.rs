//! # evanalyzer_llm
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! The AI assistant: builds or changes the pipelines of a project
//! ([`Task::Build`]) or answers questions about EVAnalyzer and image
//! processing ([`Task::Ask`]) with the help of an LLM.
//!
//! The app talks only to [`PipelineGenerator`]. A provider (Claude, Gemini,
//! ChatGPT, a local model from Hugging Face, ...) implements just
//! [`PipelineGenerator::complete`]: a chat in, the model's text out. All
//! the rest is shared and lives here, so every provider behaves the same:
//!
//! - [`references`] - what the model knows of EVAnalyzer: the user guide,
//!   the project and AI training schemas (with a description of each
//!   command) and the script reference from `docs/reference`, embedded at
//!   build time (the list is in `build.rs`).
//! - [`excerpts`] - the parts of the references that match a request, as
//!   many as fit its [`Budget`]: the whole reference is far more than any
//!   model reads at once.
//! - [`help`] - the manual's pages an Ask is answered from, found without
//!   the model and shown to the user as numbered sources.
//! - [`prompt`] - the chat sent to the model: rules and the list of all
//!   commands, the examples, the conversation so far, then the request
//!   with its excerpts, the current project and the user's prompt.
//! - [`reply`] - reads the project file out of a Build answer and loads it
//!   like a saved file (migration, every problem with its place).
//! - [`backends`] - the providers: Claude, and every server with OpenAI's
//!   chat completions API (OpenAI, OpenRouter, llama.cpp, Ollama, vLLM,
//!   LM Studio).
//!
//! A Build whose budget can't hold the settings of every command takes two
//! requests: the model first chooses the commands it needs from the list
//! of all ([`prompt::choose`]), then gets their settings to write the
//! project. With a large budget (Claude) one request gets every command.
//! An Ask takes one: the manual's pages that match the question
//! ([`help::find`]), numbered for the model to cite.
//!
//! A Build answer that doesn't load is sent back to the model with its
//! problems, up to [`MAX_ATTEMPTS`] times in all.

pub mod backends;
mod errors;
pub mod excerpts;
pub mod help;
pub mod prompt;
pub mod reply;
pub mod usage;

pub use errors::LlmError;

use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use std::sync::Arc;
use std::time::Instant;

pub use usage::{Request, Requests, Tokens};

/// A file of `docs/reference`, embedded at build time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reference {
    /// Its file name, e.g. `project.schema.json`.
    pub name: &'static str,
    pub text: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/references.rs"));

/// The files of `docs/reference` the model gets (the list is in
/// `build.rs`), as this build documents them. Part of the program, so
/// nothing is read or kept at run time.
pub fn references() -> &'static [Reference] {
    REFERENCES
}

/// A command figure of the manual (`cmd-cellpose.svg`), as SVG; `None`
/// for a name no page names. Part of the program like the references.
pub fn figure(name: &str) -> Option<&'static [u8]> {
    FIGURES
        .binary_search_by(|(n, _)| (*n).cmp(name))
        .ok()
        .map(|i| FIGURES[i].1)
}

/// How often the model is asked in all for one Build request: the first
/// try plus corrections after a reply that didn't load.
pub const MAX_ATTEMPTS: usize = 3;

/// What the model is asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    /// Create a project for the user's prompt, or change the current one
    /// as it asks: steps and pipelines may be added, removed or replaced.
    Build,
    /// Answer the user's question about EVAnalyzer or image processing.
    /// Nothing is changed.
    Ask,
}

/// A worked example for the model: a prompt and the project file that
/// answers it.
#[derive(Debug, Clone)]
pub struct Example {
    /// What the example project was made for, written like a user prompt.
    pub prompt: String,
    /// The answering project file (JSON, as saved).
    pub project: String,
}

/// Everything one request to the model needs. Borrowed, so the app keeps
/// its project, references and examples without copying them per request.
#[derive(Debug, Clone, Copy)]
pub struct PipelineRequest<'a> {
    /// What the user asks for.
    pub user_prompt: &'a str,
    /// What the model knows of EVAnalyzer - usually [`references`]. Must
    /// hold `project.schema.json` for [`Task::Build`].
    pub references: &'a [Reference],
    /// The project as it is now. [`Task::Build`] changes it (none: a new
    /// one), [`Task::Ask`] answers about it.
    pub project: Option<&'a ProjectSettings>,
    /// Example projects, shown to the model before the request.
    pub examples: &'a [Example],
    /// The conversation so far: the user's earlier prompts and the
    /// answers, alternating, oldest first. Empty for a new one.
    pub history: &'a [Message],
    /// More to know, e.g. the image's channels or pixel size. Empty for
    /// none.
    pub context: &'a str,
    /// Where the user is in the app: the pipeline shown, where new steps
    /// go, the script open in the editor. Sent, but not searched (its
    /// words would pull the manual towards pipelines and scripts). Empty
    /// for none.
    pub workspace: &'a str,
    /// Pictures of the image for the model to look at (regions the user
    /// picked in the viewer): sent with the request, each with its facts
    /// in the text. Empty for none.
    pub pictures: &'a [Picture],
    /// The user's library modules, one `- Name: what it does` line each:
    /// an Ask may recommend them (each is added as one step). Not searched
    /// and not sent with a Build (a built project holds commands only).
    /// Empty for none.
    pub modules: &'a str,
    /// How many tokens the model may get: the reference excerpts fill
    /// what the rest of the request leaves.
    pub budget: Budget,
}

/// The tokens of one request to the model, prompt and answer together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    /// The most tokens the model reads and writes: its context window for
    /// a local server, a cost limit for a paid one.
    pub context: usize,
    /// Of these, kept free for the answer (thinking included).
    pub answer: usize,
}

impl Budget {
    /// No limit: every reference chunk is sent.
    pub const UNLIMITED: Self = Self {
        context: usize::MAX,
        answer: 0,
    };
}

/// A [`Task::Build`] answer.
#[derive(Debug, Clone)]
pub struct Built {
    /// The project as the model made or changed it, loaded and checked.
    pub project: ProjectSettings,
    /// What the model says it did, e.g. "Added a Median before the
    /// threshold." Empty if it said nothing.
    pub note: String,
    /// The requests it took: tokens and time of each.
    pub requests: Requests,
}

/// What one request returned: the answer, and its tokens as far as the
/// provider tells them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    pub text: String,
    pub tokens: Tokens,
}

impl Completion {
    /// An answer whose tokens aren't known.
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            tokens: Tokens::default(),
        }
    }
}

/// A piece of an answer while the model writes it: every provider streams
/// ([`PipelineGenerator::complete_streamed`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delta<'a> {
    /// The model thinks: its thoughts as far as the provider shows them,
    /// often nothing (a sign that it thinks).
    Thinking(&'a str),
    /// The next piece of the answer's text.
    Text(&'a str),
}

/// Gets each [`Delta`] of a streamed answer; `false` stops the request
/// ([`LlmError::Stopped`]) - the connection is closed, a local server
/// stops writing.
pub type OnDelta<'a> = dyn for<'d> FnMut(Delta<'d>) -> bool + 'a;

/// A [`Task::Ask`] answer.
#[derive(Debug, Clone)]
pub struct Asked {
    /// The answer (Markdown), citing `sources` as `[1]`.
    pub text: String,
    pub requests: Requests,
    /// The manual's pages it was answered from, numbered from 1.
    pub sources: Vec<help::Source>,
}

/// Who wrote a [`Message`] of the chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Rules for the model. Always the first message, at most one.
    System,
    /// The user's side.
    User,
    /// The model's side: earlier answers, also the example answers.
    Assistant,
}

/// One message of the chat sent to the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub role: Role,
    pub content: String,
    /// Shown to the model with the text (a [`Role::User`] message only).
    pub pictures: Vec<Picture>,
}

impl Message {
    pub fn new(role: Role, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
            pictures: Vec::new(),
        }
    }

    /// About how many tokens the model reads for it: text and pictures.
    pub fn tokens(&self) -> usize {
        excerpts::tokens(&self.content) + self.pictures.iter().map(Picture::tokens).sum::<usize>()
    }
}

/// A picture of the image for the model: a region as the viewer shows it.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    /// How the text refers to it, e.g. "Region 1".
    pub name: String,
    /// The picture as PNG. Shared: the request's chat is cloned per
    /// attempt, the bytes are not.
    pub png: Arc<[u8]>,
    pub width: u32,
    pub height: u32,
    /// What the picture can't show - where it lies in the image, the
    /// pixel size, the channels - one fact per line. Sent as text.
    pub facts: String,
}

impl Picture {
    /// About how many tokens a model reads for it: Claude's rule (width x
    /// height / 750), close for the others too.
    pub fn tokens(&self) -> usize {
        (self.width as usize * self.height as usize / 750).max(1)
    }
}

impl std::fmt::Debug for Picture {
    /// The name and size, not the bytes.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Picture")
            .field("name", &self.name)
            .field("width", &self.width)
            .field("height", &self.height)
            .field("png", &self.png.len())
            .finish()
    }
}

/// The interface of the app to an LLM.
///
/// A provider implements [`complete`](Self::complete) and, if it can
/// stream (both backends do), [`complete_streamed`](Self::complete_streamed);
/// the other methods are the same for every provider and should not be
/// overridden. The calls block until the model answered: the app runs
/// them off the UI thread.
///
/// The `*_streamed` methods tell each piece of the answer as it comes
/// ([`Delta`]), so the app can show the model thinking and writing, and
/// stop it.
pub trait PipelineGenerator: Send + Sync {
    /// Shown to the user, e.g. "Claude Sonnet 5.5" or "local: qwen3-8b".
    fn name(&self) -> &str;

    /// Sends the chat to the model and returns its answer as text, with
    /// the tokens the model read if the provider tells them.
    ///
    /// `messages` starts with one [`Role::System`] message and ends with a
    /// [`Role::User`] one. A provider without a system role puts the system
    /// text in front of the first user message. `task` says what answer is
    /// expected: a provider that can ask for JSON only does so for
    /// [`Task::Build`], never for [`Task::Ask`] (its answer is Markdown).
    fn complete(&self, messages: &[Message], task: Task) -> Result<Completion, LlmError>;

    /// [`complete`](Self::complete), telling `on` each piece of the answer
    /// as the model writes it. This default (a provider that can't stream)
    /// tells the whole answer at once.
    fn complete_streamed(
        &self,
        messages: &[Message],
        task: Task,
        on: &mut OnDelta<'_>,
    ) -> Result<Completion, LlmError> {
        let reply = self.complete(messages, task)?;
        if !on(Delta::Text(&reply.text)) {
            return Err(LlmError::Stopped);
        }
        Ok(reply)
    }

    /// The request that sends `messages`, for the user to read before it
    /// goes ("What is sent"): its address, then its body as indented
    /// JSON, each picture's data as a placeholder. The API key goes in a
    /// header and is never in it. `None`: the provider doesn't show it.
    fn shown_request(&self, _messages: &[Message], _task: Task) -> Option<String> {
        None
    }

    /// [`Task::Build`]: the project made or changed as the prompt asks -
    /// first the commands it needs, if not all fit the budget.
    fn build(&self, request: &PipelineRequest) -> Result<Built, LlmError> {
        self.build_streamed(request, &mut |_| true)
    }

    /// [`build`](Self::build), telling `on` each piece of every request's
    /// answer.
    fn build_streamed(
        &self,
        request: &PipelineRequest,
        on: &mut OnDelta<'_>,
    ) -> Result<Built, LlmError> {
        let mut requests = Requests::default();
        let chosen = match prompt::choose(Task::Build, request)? {
            Some(chat) => {
                let reply = timed(
                    self,
                    &chat,
                    Task::Build,
                    "Choose commands",
                    &mut requests,
                    on,
                )?;
                prompt::read_chosen(&reply, request.references, prompt::MAX_CHOSEN)
            }
            None => Vec::new(),
        };
        let mut messages = prompt::build_with(request, &chosen)?;
        let mut problem = String::new();
        for attempt in 0..MAX_ATTEMPTS {
            let label = if attempt == 0 { "Build" } else { "Correction" };
            let answer = timed(self, &messages, Task::Build, label, &mut requests, on)?;
            match reply::read(&answer) {
                Ok(built) => return Ok(Built { requests, ..built }),
                Err(e) => {
                    problem = e;
                    messages.push(Message::new(Role::Assistant, answer));
                    messages.push(Message::new(Role::User, prompt::correction(&problem)));
                }
            }
        }
        Err(LlmError::InvalidReply(problem))
    }

    /// [`Task::Ask`]: the model's answer (Markdown), from the manual's
    /// pages that match the question - [`prompt::ask`], then
    /// [`answer`](Self::answer).
    fn ask(&self, request: &PipelineRequest) -> Result<Asked, LlmError> {
        self.answer(prompt::ask(request)?)
    }

    /// The model's answer to an Ask's chat, made with [`prompt::ask`]: the
    /// app shows the chat's sources while the model answers.
    fn answer(&self, chat: prompt::AskChat) -> Result<Asked, LlmError> {
        self.answer_streamed(chat, &mut |_| true)
    }

    /// [`answer`](Self::answer), telling `on` each piece of it as the
    /// model writes it.
    fn answer_streamed(
        &self,
        chat: prompt::AskChat,
        on: &mut OnDelta<'_>,
    ) -> Result<Asked, LlmError> {
        let mut requests = Requests::default();
        let answer = timed(self, &chat.messages, Task::Ask, "Ask", &mut requests, on)?;
        Ok(Asked {
            text: answer.trim().to_string(),
            requests,
            sources: chat.sources,
        })
    }
}

/// Sends one request, adds its tokens and time to `requests`, and returns
/// the answer text.
fn timed<G: PipelineGenerator + ?Sized>(
    generator: &G,
    messages: &[Message],
    task: Task,
    label: &'static str,
    requests: &mut Requests,
    on: &mut OnDelta<'_>,
) -> Result<String, LlmError> {
    let start = Instant::now();
    let reply = generator.complete_streamed(messages, task, on)?;
    requests.0.push(Request {
        label,
        tokens: reply.tokens,
        estimated: messages.iter().map(Message::tokens).sum(),
        duration: start.elapsed(),
    });
    Ok(reply.text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use evanalyzer_cfg::load_project_settings_from_str;
    use std::sync::Mutex;

    /// Answers with the given texts in turn and keeps every chat it got.
    struct Replay {
        answers: Mutex<Vec<String>>,
        chats: Mutex<Vec<Vec<Message>>>,
    }

    impl Replay {
        fn new(answers: &[&str]) -> Self {
            Self {
                answers: Mutex::new(answers.iter().rev().map(|a| a.to_string()).collect()),
                chats: Mutex::new(Vec::new()),
            }
        }
    }

    impl PipelineGenerator for Replay {
        fn name(&self) -> &str {
            "replay"
        }
        fn complete(&self, messages: &[Message], _task: Task) -> Result<Completion, LlmError> {
            self.chats.lock().unwrap().push(messages.to_vec());
            self.answers
                .lock()
                .unwrap()
                .pop()
                .map(|text| Completion {
                    tokens: Tokens {
                        sent: Some(messages.iter().map(|m| m.content.len() as u32).sum()),
                        cached: None,
                        received: Some(text.len() as u32),
                    },
                    text,
                })
                .ok_or_else(|| LlmError::Backend("no more answers".into()))
        }
    }

    fn example_json() -> String {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/example.improj"
        );
        let project = load_project_settings_from_str(&std::fs::read_to_string(path).unwrap())
            .expect("fixture loads");
        serde_json::to_string(&project).unwrap()
    }

    const REFS: &[Reference] = &[Reference {
        name: "project.schema.json",
        text: "{\"title\": \"nuclei schema\"}",
    }];

    fn request<'a>(
        project: Option<&'a ProjectSettings>,
        history: &'a [Message],
    ) -> PipelineRequest<'a> {
        PipelineRequest {
            user_prompt: "count nuclei",
            references: REFS,
            project,
            examples: &[],
            history,
            context: "",
            workspace: "",
            pictures: &[],
            modules: "",
            budget: Budget::UNLIMITED,
        }
    }

    #[test]
    fn build_reads_the_note_and_a_fenced_project_without_schema_version() {
        let mut raw: serde_json::Value = serde_json::from_str(&example_json()).unwrap();
        raw.as_object_mut().unwrap().remove("schemaVersion");
        let answer = format!("Added two pipelines.\n```json\n{raw}\n```\nDone.");
        let llm = Replay::new(&[&answer]);
        let built = llm.build(&request(None, &[])).unwrap();
        assert_eq!(built.project.pipelines.len(), 2);
        assert_eq!(built.note, "Added two pipelines.");
        assert_eq!(
            built.project.schema_version,
            evanalyzer_cfg::CURRENT_PROJECT_SCHEMA_VERSION
        );

        let chats = llm.chats.lock().unwrap();
        let chat = &chats[0];
        assert_eq!(chat[0].role, Role::System);
        let last = &chat.last().unwrap().content;
        assert!(last.contains("{\"title\":\"nuclei schema\"}"), "compacted");
        assert!(last.contains("=== project.schema.json ==="));
        assert_eq!(chat.last().unwrap().role, Role::User);
        assert!(chat.last().unwrap().content.ends_with("count nuclei"));
    }

    #[test]
    fn invalid_answer_is_sent_back_with_its_problem() {
        let good = example_json();
        let llm = Replay::new(&["no json here", &good]);
        let built = llm.build(&request(None, &[])).unwrap();
        let chats = llm.chats.lock().unwrap();
        assert_eq!(chats.len(), 2);
        // Both requests count, the invalid one too.
        let labels: Vec<_> = built.requests.0.iter().map(|r| r.label).collect();
        assert_eq!(labels, ["Build", "Correction"]);
        let sizes: u64 = chats
            .iter()
            .map(|c| c.iter().map(|m| m.content.len() as u64).sum::<u64>())
            .sum();
        assert_eq!(built.requests.sent(), Some(sizes));
        let retry = &chats[1];
        assert_eq!(retry[retry.len() - 2].content, "no json here");
        assert!(
            retry
                .last()
                .unwrap()
                .content
                .contains("contains no JSON object")
        );
    }

    #[test]
    fn gives_up_after_max_attempts() {
        let llm = Replay::new(&["{}x", "{\"pipelines\": 3}", "{\"pipelines\": 4}"]);
        let err = llm.build(&request(None, &[])).unwrap_err();
        assert!(matches!(err, LlmError::InvalidReply(_)), "{err}");
        assert_eq!(llm.chats.lock().unwrap().len(), MAX_ATTEMPTS);
    }

    /// Ask sends the project and the conversation so far, and gives the
    /// answer back as it is - no project is read, nothing is retried.
    #[test]
    fn ask_answers_with_the_project_and_the_conversation() {
        let current = load_project_settings_from_str(&example_json()).unwrap();
        let history = [
            Message::new(Role::User, "what does Rolling Ball do?"),
            Message::new(Role::Assistant, "It removes uneven background."),
        ];
        let llm = Replay::new(&["  Use **Median** first.\n"]);
        let answer = llm.ask(&request(Some(&current), &history)).unwrap();
        assert_eq!(answer.text, "Use **Median** first.");
        assert_eq!(answer.requests.len(), 1);
        assert_eq!(answer.requests.0[0].label, "Ask");
        assert!(answer.requests.sent().is_some());

        let chats = llm.chats.lock().unwrap();
        assert_eq!(chats.len(), 1);
        let chat = &chats[0];
        assert_eq!(chat[1], history[0]);
        assert_eq!(chat[2], history[1]);
        let last = &chat.last().unwrap().content;
        assert!(last.contains("Task: Ask"));
        assert!(last.contains("Current project:"));
    }

    /// With a large budget the system message is the same for Build and
    /// Ask, so a provider's prompt cache serves both. A small one keeps
    /// the list of commands out of an Ask: the manual needs the room.
    #[test]
    fn a_large_ask_shares_the_system_message_a_small_one_has_no_command_list() {
        let schema = r##"{"properties": {"pipelines": {"items": {"$ref": "#/$defs/PipelineCommand"}}},
          "$defs": {
            "PipelineCommand": {"oneOf": [
              {"properties": {"type": {"const": "BLUR"}}, "$ref": "#/$defs/BlurSettings"}
            ]},
            "BlurSettings": {"description": "Smooths noise."}
          }}"##;
        let refs = [Reference {
            name: "project.schema.json",
            text: schema,
        }];
        let mut request = request(None, &[]);
        request.references = &refs;
        let build = prompt::build(Task::Build, &request).unwrap();
        let ask = prompt::build(Task::Ask, &request).unwrap();
        assert_eq!(build[0], ask[0]);
        assert!(ask[0].content.contains("- BLUR: Smooths noise."));
        assert_ne!(build.last(), ask.last());

        request.budget = Budget {
            context: 4_096,
            answer: 1_000,
        };
        let small = prompt::build(Task::Ask, &request).unwrap();
        assert!(!small[0].content.contains("BLUR"), "{}", small[0].content);
    }

    /// An Ask is one request: the manual's matching pages go along
    /// numbered, and come back as the answer's sources.
    #[test]
    fn ask_is_answered_from_the_manual_s_pages() {
        let manual = "# AI Cellpose Segmentation\nSource: /commands/ai-segmentation/cellpose/\n\n> Runs Cellpose-SAM.\n\nCellpose segments cells.\n";
        let refs = [Reference {
            name: help::MANUAL,
            text: manual,
        }];
        let mut request = request(None, &[]);
        request.user_prompt = "is there a cellpose command?";
        request.references = &refs;
        let llm = Replay::new(&["Yes, **AI Cellpose Segmentation** [1]."]);
        let answer = llm.ask(&request).unwrap();
        assert_eq!(answer.requests.len(), 1);
        assert_eq!(answer.sources.len(), 1);
        assert_eq!(answer.sources[0].title, "AI Cellpose Segmentation");
        let chats = llm.chats.lock().unwrap();
        let last = &chats[0].last().unwrap().content;
        assert!(
            last.contains("=== [1] AI Cellpose Segmentation ==="),
            "{last}"
        );
    }

    /// The user's library modules go along with an Ask, not into the
    /// search of the manual.
    #[test]
    fn an_ask_knows_the_user_s_library_modules() {
        let mut request = request(None, &[]);
        request.user_prompt = "how do I count nuclei?";
        request.modules = "- Nuclei Count: segments and counts nuclei";
        let chat = prompt::ask(&request).unwrap();
        let last = &chat.messages.last().unwrap().content;
        assert!(last.contains("Modules in the user's library"), "{last}");
        assert!(
            last.contains("- Nuclei Count: segments and counts nuclei"),
            "{last}"
        );
        assert!(!crate::prompt::query(&request).contains("Nuclei Count"));
    }

    /// A budget too small for every command: the model chooses first, and
    /// the Build gets the settings of the chosen command, not the other.
    #[test]
    fn a_small_budget_builds_in_two_steps() {
        let pad = "x ".repeat(15_000);
        let schema: &'static str = format!(
            r##"{{"properties": {{"pipelines": {{"items": {{"$ref": "#/$defs/PipelineCommand"}}}}}},
              "$defs": {{
                "PipelineCommand": {{"oneOf": [
                  {{"properties": {{"type": {{"const": "BLUR"}}}}, "$ref": "#/$defs/BlurSettings"}},
                  {{"properties": {{"type": {{"const": "WATERSHED"}}}}, "$ref": "#/$defs/WatershedSettings"}}
                ]}},
                "BlurSettings": {{"description": "Smooths. {pad}blur_only"}},
                "WatershedSettings": {{"description": "Splits. {pad}watershed_only"}}
              }}}}"##
        )
        .leak();
        let refs = [Reference {
            name: "project.schema.json",
            text: schema,
        }];
        let mut request = request(None, &[]);
        request.references = &refs;
        request.budget = Budget {
            context: 20_000,
            answer: 0,
        };
        let llm = Replay::new(&["{\"commands\": [\"WATERSHED\", \"NONE\"]}", &example_json()]);
        llm.build(&request).unwrap();
        let chats = llm.chats.lock().unwrap();
        assert_eq!(chats.len(), 2);
        let first = &chats[0].last().unwrap().content;
        assert!(first.contains("Task: Choose commands"));
        assert!(!first.contains("watershed_only"), "no settings yet");
        let second = &chats[1].last().unwrap().content;
        assert!(second.contains("watershed_only"));
        assert!(!second.contains("blur_only"));

        // Room for all: one request, every command in a system message
        // of its own.
        request.budget = Budget::UNLIMITED;
        assert!(prompt::choose(Task::Build, &request).unwrap().is_none());
        let all = prompt::build(Task::Build, &request).unwrap();
        let every = &all[1].content;
        assert_eq!(all[1].role, Role::System);
        assert!(every.contains("watershed_only") && every.contains("blur_only"));
    }

    /// Pictures go with the request's message of every request a Build
    /// takes (the model also chooses the commands from them), their facts
    /// in its text, and count in the estimate.
    #[test]
    fn pictures_go_with_the_request_and_its_facts_in_the_text() {
        let pictures = [Picture {
            name: "Region 1".into(),
            png: Arc::from(&[1u8, 2, 3][..]),
            width: 750,
            height: 100,
            facts: "pixel size 0.325 µm".into(),
        }];
        let mut request = request(None, &[]);
        request.pictures = &pictures;
        let llm = Replay::new(&[&example_json()]);
        let built = llm.build(&request).unwrap();
        let chats = llm.chats.lock().unwrap();
        let last = chats[0].last().unwrap();
        assert_eq!(last.pictures, pictures);
        assert!(
            last.content
                .contains("Picture 1 \"Region 1\":\npixel size 0.325 µm")
        );
        assert!(chats[0].iter().rev().skip(1).all(|m| m.pictures.is_empty()));
        assert_eq!(pictures[0].tokens(), 100);
        assert!(built.requests.0[0].estimated >= excerpts::tokens(&last.content) + 100);

        let ask = prompt::ask(&request).unwrap();
        let last = ask.messages.last().unwrap();
        assert_eq!(last.pictures.len(), 1);
        assert!(last.content.contains("Region 1"));
    }

    #[test]
    fn the_reference_files_are_embedded() {
        let names: Vec<&str> = references().iter().map(|r| r.name).collect();
        assert!(names.contains(&"project.schema.json"), "{names:?}");
        assert!(names.contains(&"script_reference.md"), "{names:?}");
        assert!(references().iter().all(|r| !r.text.is_empty()));
    }

    #[test]
    fn a_text_completion_knows_no_tokens() {
        let completion = Completion::text("hello");
        assert_eq!(completion.text, "hello");
        assert_eq!(completion.tokens, Tokens::default());
    }

    #[test]
    fn a_picture_s_debug_output_has_its_size_not_its_bytes() {
        let picture = Picture {
            name: "Region 1".into(),
            png: std::sync::Arc::from(&[7u8; 40][..]),
            width: 300,
            height: 200,
            facts: String::new(),
        };
        let shown = format!("{picture:?}");
        assert!(shown.contains("Region 1"), "{shown}");
        assert!(shown.contains("width: 300"), "{shown}");
        assert!(shown.contains("height: 200"), "{shown}");
        assert!(shown.contains("png: 40"), "{shown}");
        assert!(!shown.contains("[7, 7"), "{shown}");
        assert_eq!(picture.tokens(), 80);
    }
}
