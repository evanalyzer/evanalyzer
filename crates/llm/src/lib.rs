//! # evanalyzer_llm
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! Creates or changes the pipelines of a project with the help of an LLM.
//!
//! The app talks only to [`PipelineGenerator`]. A provider (Claude, Gemini,
//! ChatGPT, a local model from Hugging Face, ...) implements just
//! [`PipelineGenerator::complete`]: a chat in, the model's text out. All
//! the rest is shared and lives here, so every provider behaves the same:
//!
//! - [`prompt`] - the chat sent to the model: rules, project schema,
//!   examples, the current project and the user's prompt.
//! - [`reply`] - reads the project file out of the model's answer, loads
//!   it like a saved file (migration, every problem with its place) and,
//!   for a parameter-only change, checks no step was added, removed or
//!   replaced.
//!
//! A reply that doesn't load is sent back to the model with its problems,
//! up to [`MAX_ATTEMPTS`] times in all.

pub mod prompt;
pub mod reply;

use evanalyzer_cfg::settings::project_settings::ProjectSettings;

/// How often the model is asked in all for one request: the first try plus
/// corrections after a reply that didn't load.
pub const MAX_ATTEMPTS: usize = 3;

/// What the model is asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    /// A new project from the user's prompt. A given current project is
    /// only a starting point (its images, channels, classes).
    Generate,
    /// Change the current project as the prompt asks: steps and pipelines
    /// may be added, removed or replaced.
    Adapt,
    /// Change only setting values of the current project's steps: every
    /// pipeline and step stays, with the same command or module.
    AdaptParameters,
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
/// its project, schema and examples without copying them per request.
#[derive(Debug, Clone, Copy)]
pub struct PipelineRequest<'a> {
    /// What the user asks for.
    pub user_prompt: &'a str,
    /// The JSON schema of the project file
    /// (`docs/reference/project.schema.json`).
    pub project_schema: &'a str,
    /// The project as it is now. Needed for [`Task::Adapt`] and
    /// [`Task::AdaptParameters`], optional for [`Task::Generate`].
    pub project: Option<&'a ProjectSettings>,
    /// Example projects, shown to the model before the request.
    pub examples: &'a [Example],
    /// More to know, e.g. the image's channels, pixel size or what was
    /// tried before. Empty for none.
    pub context: &'a str,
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
}

impl Message {
    pub fn new(role: Role, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LlmError {
    /// The provider couldn't be reached or refused the request (network,
    /// key, quota, model not loaded, ...). Its text as the provider gave it.
    #[error("LLM backend error: {0}")]
    Backend(String),

    /// The task needs the current project, but the request has none.
    #[error("this task needs the current project")]
    MissingProject,

    /// The model's last answer still wasn't a valid project file after
    /// [`MAX_ATTEMPTS`] tries. The problems of that last answer.
    #[error("the model's answer is not a valid project file: {0}")]
    InvalidReply(String),
}

/// The interface of the app to an LLM for pipelines.
///
/// A provider implements [`complete`](Self::complete) only; the other
/// methods are the same for every provider and should not be overridden.
/// The calls block until the model answered: the app runs them off the UI
/// thread.
pub trait PipelineGenerator: Send + Sync {
    /// Shown to the user, e.g. "Claude Sonnet 5.5" or "local: qwen3-8b".
    fn name(&self) -> &str;

    /// Sends the chat to the model and returns its answer as text.
    ///
    /// `messages` starts with one [`Role::System`] message and ends with a
    /// [`Role::User`] one. A provider without a system role puts the system
    /// text in front of the first user message.
    fn complete(&self, messages: &[Message]) -> Result<String, LlmError>;

    /// A new project from the user's prompt.
    fn generate_pipeline(&self, request: &PipelineRequest) -> Result<ProjectSettings, LlmError> {
        run(self, Task::Generate, request)
    }

    /// The current project, changed as the user's prompt asks.
    fn adapt_pipeline(&self, request: &PipelineRequest) -> Result<ProjectSettings, LlmError> {
        run(self, Task::Adapt, request)
    }

    /// The current project with only setting values changed, as the user's
    /// prompt asks. Every pipeline and step stays.
    fn adapt_pipeline_parameters(
        &self,
        request: &PipelineRequest,
    ) -> Result<ProjectSettings, LlmError> {
        run(self, Task::AdaptParameters, request)
    }
}

/// Asks the model, reads its answer and sends the problems back until the
/// answer loads or [`MAX_ATTEMPTS`] are used up.
fn run<G: PipelineGenerator + ?Sized>(
    generator: &G,
    task: Task,
    request: &PipelineRequest,
) -> Result<ProjectSettings, LlmError> {
    if task != Task::Generate && request.project.is_none() {
        return Err(LlmError::MissingProject);
    }
    let mut messages = prompt::build(task, request)?;
    let mut problem = String::new();
    for _ in 0..MAX_ATTEMPTS {
        let answer = generator.complete(&messages)?;
        match reply::read(task, &answer, request.project) {
            Ok(project) => return Ok(project),
            Err(e) => {
                problem = e;
                messages.push(Message::new(Role::Assistant, answer));
                messages.push(Message::new(Role::User, prompt::correction(&problem)));
            }
        }
    }
    Err(LlmError::InvalidReply(problem))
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
        fn complete(&self, messages: &[Message]) -> Result<String, LlmError> {
            self.chats.lock().unwrap().push(messages.to_vec());
            self.answers
                .lock()
                .unwrap()
                .pop()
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

    fn request<'a>(project: Option<&'a ProjectSettings>) -> PipelineRequest<'a> {
        PipelineRequest {
            user_prompt: "count nuclei",
            project_schema: "{\"title\":\"schema\"}",
            project,
            examples: &[],
            context: "",
        }
    }

    #[test]
    fn generate_reads_a_fenced_answer_without_schema_version() {
        let mut raw: serde_json::Value = serde_json::from_str(&example_json()).unwrap();
        raw.as_object_mut().unwrap().remove("schemaVersion");
        let answer = format!("Here it is:\n```json\n{raw}\n```\nDone.");
        let llm = Replay::new(&[&answer]);
        let project = llm.generate_pipeline(&request(None)).unwrap();
        assert_eq!(project.pipelines.len(), 2);
        assert_eq!(
            project.schema_version,
            evanalyzer_cfg::CURRENT_PROJECT_SCHEMA_VERSION
        );

        let chats = llm.chats.lock().unwrap();
        let chat = &chats[0];
        assert_eq!(chat[0].role, Role::System);
        assert!(chat[0].content.contains("{\"title\":\"schema\"}"));
        assert_eq!(chat.last().unwrap().role, Role::User);
        assert!(chat.last().unwrap().content.ends_with("count nuclei"));
    }

    #[test]
    fn invalid_answer_is_sent_back_with_its_problem() {
        let good = example_json();
        let llm = Replay::new(&["no json here", &good]);
        llm.generate_pipeline(&request(None)).unwrap();
        let chats = llm.chats.lock().unwrap();
        assert_eq!(chats.len(), 2);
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
        let err = llm.generate_pipeline(&request(None)).unwrap_err();
        assert!(matches!(err, LlmError::InvalidReply(_)), "{err}");
        assert_eq!(llm.chats.lock().unwrap().len(), MAX_ATTEMPTS);
    }

    #[test]
    fn adapt_needs_the_current_project() {
        let llm = Replay::new(&[]);
        let err = llm.adapt_pipeline(&request(None)).unwrap_err();
        assert!(matches!(err, LlmError::MissingProject));
        assert!(llm.chats.lock().unwrap().is_empty());
    }

    #[test]
    fn adapt_parameters_rejects_a_removed_step() {
        let current = load_project_settings_from_str(&example_json()).unwrap();
        let mut changed = current.clone();
        changed.pipelines[0].steps.pop();
        let changed = serde_json::to_string(&changed).unwrap();
        let llm = Replay::new(&[&changed, &changed, &changed]);
        let err = llm
            .adapt_pipeline_parameters(&request(Some(&current)))
            .unwrap_err();
        let LlmError::InvalidReply(text) = err else {
            panic!("{err}")
        };
        assert!(text.contains("only setting values may change"), "{text}");
        // The current project went to the model.
        let chats = llm.chats.lock().unwrap();
        assert!(
            chats[0]
                .last()
                .unwrap()
                .content
                .contains("Current project:")
        );
    }

    #[test]
    fn adapt_parameters_accepts_the_same_steps() {
        let current = load_project_settings_from_str(&example_json()).unwrap();
        let same = serde_json::to_string(&current).unwrap();
        let llm = Replay::new(&[&same]);
        llm.adapt_pipeline_parameters(&request(Some(&current)))
            .unwrap();
    }
}
