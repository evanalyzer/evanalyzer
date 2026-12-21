//! # llm
//!
//! The LLM settings of this user (`llm` in the app settings: the
//! connections - Claude, a local Ollama, ChatGPT, ... - and what Ask and
//! Build ask)
//! and their API keys (`llm_keys.json`, by connection).
//! The keys are kept in a file of their own, never in the settings, which
//! get copied to other computers and attached to bug reports; on Linux and
//! macOS only this account may read it (0600). Plain data and its file;
//! the generator made from both is `crate::llm`.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use evanalyzer_cfg::core_types::InternalErrors;
use evanalyzer_llm::Task;
use evanalyzer_llm::backends::claude::ClaudeConfig;
use evanalyzer_llm::backends::openai::OpenAiConfig;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// What a connection talks to.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "camelCase")]
pub enum LlmProvider {
    /// Anthropic's Claude API. Needs an API key.
    #[default]
    Claude,
    /// A server with OpenAI's chat completions API: a local one (llama.cpp,
    /// Ollama, vLLM, LM Studio), OpenRouter or OpenAI. A key only if it
    /// asks for one.
    OpenAiCompatible,
}

/// The Claude models offered: id, name shown, and whether it has the
/// server-side fallback on refusals (Haiku hasn't).
pub const CLAUDE_MODELS: [(&str, &str, bool); 3] = [
    ("claude-opus-5-5", "Claude Opus 5.5", true),
    ("claude-sonnet-5-5", "Claude Sonnet 5.5", true),
    ("claude-haiku-5-5", "Claude Haiku 5.5", false),
];

/// Whether the Claude model `model` has the server-side fallback on
/// refusals; `None` for a model not offered (the connection's setting
/// decides).
pub fn claude_refusal_fallback(model: &str) -> Option<bool> {
    CLAUDE_MODELS.iter().find(|m| m.0 == model).map(|m| m.2)
}

/// The Claude model asked when a choice names none.
pub fn default_claude_model() -> String {
    ClaudeConfig::new("").model
}

/// The thinking level of a Claude model when a choice names none.
pub fn default_claude_effort() -> String {
    ClaudeConfig::new("").effort
}

/// What a task (Ask or Build) asks: a connection and, if not its own, a
/// model and thinking level.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmChoice {
    /// The connection's id.
    pub connection: String,
    /// The model, e.g. `claude-haiku-5-5`; unset: Claude's default
    /// ([`default_claude_model`]), a server's own model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Claude's thinking level (`low`, `medium`, `high`, `xhigh`, `max`);
    /// unset: [`default_claude_effort`]. A server has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

impl LlmChoice {
    /// Connection `id` with its default model and level.
    pub fn of(id: impl Into<String>) -> Self {
        Self {
            connection: id.into(),
            ..Default::default()
        }
    }
}

/// A connection as a task asks it: with the model and thinking level its
/// choice gives. Reads as the connection (`Deref`).
#[derive(Debug, Clone, PartialEq)]
pub struct LlmUse {
    pub connection: LlmConnection,
    /// The model asked.
    pub model: String,
    /// Claude's thinking level; a server's none.
    pub effort: Option<String>,
}

impl std::ops::Deref for LlmUse {
    type Target = LlmConnection;
    fn deref(&self) -> &LlmConnection {
        &self.connection
    }
}

impl LlmUse {
    /// `connection` with `choice`'s model and level (each unset: the
    /// default).
    pub fn new(connection: &LlmConnection, choice: Option<&LlmChoice>) -> Self {
        let model = choice.and_then(|c| c.model.clone());
        let effort = choice.and_then(|c| c.effort.clone());
        match &connection.kind {
            LlmConnectionKind::Claude(_) => Self {
                connection: connection.clone(),
                model: model.unwrap_or_else(default_claude_model),
                effort: Some(effort.unwrap_or_else(default_claude_effort)),
            },
            LlmConnectionKind::OpenAiCompatible(server) => Self {
                connection: connection.clone(),
                model: model.unwrap_or_else(|| server.model.clone()),
                effort: None,
            },
        }
    }

    /// Whether a Claude request falls back to another model on a refusal:
    /// the connection's setting, never for a model without one (Haiku).
    pub fn refusal_fallback(&self) -> bool {
        match &self.connection.kind {
            LlmConnectionKind::Claude(claude) => {
                claude.refusal_fallback && claude_refusal_fallback(&self.model).unwrap_or(true)
            }
            LlmConnectionKind::OpenAiCompatible(_) => false,
        }
    }

    /// This use as a choice, its model and level named.
    pub fn choice(&self) -> LlmChoice {
        let own = match &self.connection.kind {
            LlmConnectionKind::OpenAiCompatible(server) => server.model == self.model,
            LlmConnectionKind::Claude(_) => false,
        };
        LlmChoice {
            connection: self.connection.id.clone(),
            model: (!own).then(|| self.model.clone()),
            effort: self.effort.clone(),
        }
    }
}

/// What an Ask asks: no model - the manual on this computer is searched,
/// nothing is sent - or a model.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "AskSaved", into = "AskSaved")]
pub enum AskChoice {
    /// `"manual"` in the file.
    #[default]
    Manual,
    Model(LlmChoice),
}

/// [`AskChoice`] as saved: the word `"manual"`, or a choice.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum AskSaved {
    Word(ManualWord),
    Model(LlmChoice),
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum ManualWord {
    Manual,
}

impl From<AskSaved> for AskChoice {
    fn from(saved: AskSaved) -> Self {
        match saved {
            AskSaved::Word(ManualWord::Manual) => Self::Manual,
            AskSaved::Model(choice) => Self::Model(choice),
        }
    }
}

impl From<AskChoice> for AskSaved {
    fn from(ask: AskChoice) -> Self {
        match ask {
            AskChoice::Manual => Self::Word(ManualWord::Manual),
            AskChoice::Model(choice) => Self::Model(choice),
        }
    }
}

/// The LLM settings of this user: the connections set up (Claude, a local
/// Ollama, ChatGPT, ...) and what Ask and Build ask. By default nothing is
/// sent anywhere: an Ask searches the manual, Build is off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LlmSettings {
    /// What an Ask asks; its connection removed: the manual.
    pub ask: AskChoice,
    /// What a Build asks; unset, or its connection removed: Build is off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub build: Option<LlmChoice>,
    /// The most earlier turns of the chat sent with a request (0: none),
    /// fewer if they'd take more than a quarter of it
    /// ([`evanalyzer_llm::prompt::earlier`]): a chat never started anew
    /// doesn't get dearer and crowd out the manual.
    pub earlier_turns: u32,
    pub connections: Vec<LlmConnection>,
}

/// The earlier turns sent with a request unless set.
pub const EARLIER_TURNS: u32 = 3;

impl Default for LlmSettings {
    /// The manual searched, Build off; Claude and a local Ollama set up,
    /// ready once a key is set or its model is pulled (`ollama pull
    /// qwen3:8b`).
    fn default() -> Self {
        Self {
            ask: AskChoice::Manual,
            build: None,
            earlier_turns: EARLIER_TURNS,
            connections: vec![
                LlmConnection::new(
                    "claude",
                    "Claude",
                    LlmConnectionKind::Claude(Default::default()),
                ),
                LlmConnection::new(
                    "ollama",
                    "Ollama",
                    LlmConnectionKind::OpenAiCompatible(Default::default()),
                ),
            ],
        }
    }
}

impl LlmSettings {
    /// `task`'s choice, as set (none: the manual, or Build off).
    pub fn choice(&self, task: Task) -> Option<&LlmChoice> {
        match task {
            Task::Ask => match &self.ask {
                AskChoice::Manual => None,
                AskChoice::Model(choice) => Some(choice),
            },
            Task::Build => self.build.as_ref(),
        }
    }

    /// Sets `task`'s choice (none: the manual, or Build off).
    pub fn set_choice(&mut self, task: Task, choice: Option<LlmChoice>) {
        match task {
            Task::Ask => self.ask = choice.map_or(AskChoice::Manual, AskChoice::Model),
            Task::Build => self.build = choice,
        }
    }

    /// The connection `task` asks, with its model and level; none for the
    /// manual, Build off or a connection removed.
    pub fn connection_for(&self, task: Task) -> Option<LlmUse> {
        let choice = self.choice(task)?;
        let connection = self
            .connections
            .iter()
            .find(|c| c.id == choice.connection)?;
        Some(LlmUse::new(connection, Some(choice)))
    }

    /// What `task` asks now, as a choice with its model and level named.
    pub fn choice_for(&self, task: Task) -> Option<LlmChoice> {
        self.connection_for(task).map(|u| u.choice())
    }

    /// The tasks that ask connection `id`: "Ask · Build", "Build", "".
    pub fn used_by(&self, id: &str) -> String {
        [(Task::Ask, "Ask"), (Task::Build, "Build")]
            .into_iter()
            .filter(|(task, _)| self.connection_for(*task).is_some_and(|u| u.id == id))
            .map(|(_, name)| name)
            .collect::<Vec<_>>()
            .join(" · ")
    }

    /// Connection `id` is gone: a choice of it goes too (Ask to the
    /// manual, Build off).
    pub fn forget_connection(&mut self, id: &str) {
        for task in [Task::Ask, Task::Build] {
            if self.choice(task).is_some_and(|c| c.connection == id) {
                self.set_choice(task, None);
            }
        }
    }

    /// The connection `name_or_id` names (its id, or its name in any case),
    /// else `None`.
    pub fn connection(&self, name_or_id: &str) -> Option<&LlmConnection> {
        let wanted = name_or_id.trim();
        self.connections
            .iter()
            .find(|c| c.id == wanted)
            .or_else(|| {
                self.connections
                    .iter()
                    .find(|c| c.name.trim().eq_ignore_ascii_case(wanted))
            })
    }

    pub fn connection_mut(&mut self, id: &str) -> Option<&mut LlmConnection> {
        self.connections.iter_mut().find(|c| c.id == id)
    }

    /// An id no connection has: `base` made lower case, other characters
    /// `-`, and `-2`, `-3`, ... if taken.
    pub fn new_id(&self, base: &str) -> String {
        let mut stem: String = base
            .trim()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        stem = stem.trim_matches('-').to_string();
        if stem.is_empty() {
            stem = "connection".into();
        }
        unique(&stem, |id| self.connections.iter().any(|c| c.id == id), "-")
    }

    /// A name no other connection than `id` has: `base`, else `base 2`, ...
    pub fn unique_name(&self, base: &str, id: &str) -> String {
        let base = base.trim();
        let base = if base.is_empty() { "Connection" } else { base };
        unique(
            base,
            |name| {
                self.connections
                    .iter()
                    .any(|c| c.id != id && c.name.trim().eq_ignore_ascii_case(name))
            },
            " ",
        )
    }
}

/// `base`, or `base{sep}2`, `base{sep}3`, ... - the first not `taken`.
fn unique(base: &str, taken: impl Fn(&str) -> bool, sep: &str) -> String {
    if !taken(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base}{sep}{n}"))
        .find(|c| !taken(c))
        .expect("an unused number")
}

/// One connection: Claude, or a server with OpenAI's API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmConnection {
    /// Fixed once made: its key and the choices follow a rename.
    pub id: String,
    /// Shown in the chip and the settings ("Ollama", "ChatGPT"); unique.
    pub name: String,
    #[serde(flatten)]
    pub kind: LlmConnectionKind,
    /// The user agreed to send pictures of images to it ("Don't ask
    /// again"); off: asked before the first one goes to a server on
    /// another computer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pictures_allowed: bool,
}

impl LlmConnection {
    pub fn new(id: impl Into<String>, name: impl Into<String>, kind: LlmConnectionKind) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
            pictures_allowed: false,
        }
    }

    pub fn provider(&self) -> LlmProvider {
        match self.kind {
            LlmConnectionKind::Claude(_) => LlmProvider::Claude,
            LlmConnectionKind::OpenAiCompatible(_) => LlmProvider::OpenAiCompatible,
        }
    }

    /// A server's own model (e.g. `qwen3:8b`); Claude has none of its own
    /// (a task's choice names it).
    pub fn own_model(&self) -> Option<&str> {
        match &self.kind {
            LlmConnectionKind::Claude(_) => None,
            LlmConnectionKind::OpenAiCompatible(s) => Some(&s.model),
        }
    }

    pub fn base_url(&self) -> &str {
        match &self.kind {
            LlmConnectionKind::Claude(c) => &c.base_url,
            LlmConnectionKind::OpenAiCompatible(s) => &s.base_url,
        }
    }

    /// The most tokens of one request, prompt and answer.
    pub fn context_size(&self) -> u32 {
        match &self.kind {
            LlmConnectionKind::Claude(c) => c.context_size,
            LlmConnectionKind::OpenAiCompatible(s) => s.context_size,
        }
    }

    /// The most tokens of one answer, if set.
    pub fn max_tokens(&self) -> Option<u32> {
        match &self.kind {
            LlmConnectionKind::Claude(c) => c.max_tokens,
            LlmConnectionKind::OpenAiCompatible(s) => s.max_tokens,
        }
    }
}

/// The settings of a connection, by what it talks to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "provider", rename_all = "camelCase")]
pub enum LlmConnectionKind {
    Claude(ClaudeSettings),
    OpenAiCompatible(OpenAiSettings),
}

/// How Claude is reached; see [`ClaudeConfig`], a field left out has its
/// default there. The model and thinking level are a task's
/// ([`LlmChoice`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClaudeSettings {
    /// The most tokens of one answer, thinking included. Unset: the API is
    /// asked for [`evanalyzer_llm::backends::claude::MAX_TOKENS`], and a
    /// third of `context_size` is kept for the answer - as for every
    /// connection ([`crate::llm::budget`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    pub base_url: String,
    /// The API runs a declined request again on another model; never for
    /// a model without one (Haiku, [`LlmUse::refusal_fallback`]).
    pub refusal_fallback: bool,
    pub timeout_secs: u64,
    /// The most tokens of one request, prompt and answer: the reference
    /// excerpts fill what the rest leaves. A cost limit - the model reads
    /// more.
    pub context_size: u32,
}

impl Default for ClaudeSettings {
    fn default() -> Self {
        let c = ClaudeConfig::new("");
        Self {
            max_tokens: None,
            base_url: c.base_url,
            refusal_fallback: c.refusal_fallback,
            timeout_secs: c.timeout.as_secs(),
            context_size: 128_000,
        }
    }
}

/// See [`OpenAiConfig`]; a field left out has its default there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OpenAiSettings {
    /// Up to and with the version, e.g. `http://localhost:11434/v1` or
    /// `https://openrouter.ai/api/v1`.
    pub base_url: String,
    pub model: String,
    /// Asks for JSON only; off for a server that rejects it.
    pub json_mode: bool,
    /// The most tokens of one answer, thinking included. Unset: the
    /// server's limit, and a third of `context_size` is kept for the answer
    /// - as for every connection ([`crate::llm::budget`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    pub timeout_secs: u64,
    /// The model's context window in tokens, prompt and answer: the
    /// reference excerpts fill what the rest leaves. A local server must be
    /// started with at least this much (Ollama: `OLLAMA_CONTEXT_LENGTH`),
    /// else it cuts the request off without saying so.
    pub context_size: u32,
}

impl Default for OpenAiSettings {
    fn default() -> Self {
        let c = OpenAiConfig::local("http://localhost:11434/v1", "qwen3:8b");
        Self {
            base_url: c.base_url,
            model: c.model,
            json_mode: c.json_mode,
            max_tokens: c.max_tokens,
            timeout_secs: c.timeout.as_secs(),
            context_size: 16_384,
        }
    }
}

/// The API keys, by connection id (`llm_keys.json`).
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmKeys {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub keys: BTreeMap<String, String>,
}

impl std::fmt::Debug for LlmKeys {
    /// The connections only, never a key.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LlmKeys")
            .field("connections", &self.keys.keys().collect::<Vec<_>>())
            .finish()
    }
}

/// The format of `llm_keys.json`; a change that older versions would
/// misread raises it. 2: by connection id, no longer by provider.
pub const LLM_KEYS_VERSION: u32 = 2;

/// The key of the connection `id`, if one is stored (an empty one counts
/// as none).
pub fn stored_key<'k>(keys: &'k LlmKeys, id: &str) -> Option<&'k str> {
    keys.keys
        .get(id)
        .map(String::as_str)
        .filter(|k| !k.is_empty())
}

/// Reads the keys from `path`: none if the file isn't there. A file that
/// doesn't parse is an error, not "no keys" - saving over it would lose
/// every key in it.
pub fn load_llm_keys_from(path: &Path) -> Result<LlmKeys, InternalErrors> {
    match std::fs::read_to_string(path) {
        Ok(data) => serde_json::from_str(&data).map_err(|e| {
            InternalErrors::ParseError(format!("{} is not readable: {e}", path.display()))
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(LlmKeys::default()),
        Err(e) => Err(InternalErrors::Io(format!(
            "Could not read {}: {e}",
            path.display()
        ))),
    }
}

/// Writes the keys to `path`, creating its folder if needed. On Linux and
/// macOS only this account may read the file (0600); on Windows the user
/// folder already is this account's.
pub fn save_llm_keys_to(path: &Path, keys: &LlmKeys) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let keys = LlmKeys {
        version: LLM_KEYS_VERSION,
        ..keys.clone()
    };
    let json = serde_json::to_string_pretty(&keys).map_err(std::io::Error::other)?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        options.mode(0o600);
        // `mode` only applies to a new file; an older one is narrowed too.
        if path.exists() {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
    }
    std::io::Write::write_all(&mut options.open(path)?, json.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// By default nothing is asked: an Ask searches the manual, Build is
    /// off. Each task asks its own choice; Haiku goes without the refusal
    /// fallback.
    #[test]
    fn ask_and_build_ask_their_own_choice() {
        let mut settings = LlmSettings::default();
        assert_eq!(settings.ask, AskChoice::Manual);
        assert_eq!(settings.connection_for(Task::Ask), None);
        assert_eq!(settings.connection_for(Task::Build), None);
        let saved = serde_json::to_value(&settings).unwrap();
        assert_eq!(saved["ask"], "manual");
        assert_eq!(saved["earlierTurns"], 3);
        assert!(saved.get("build").is_none());

        settings.set_choice(
            Task::Ask,
            Some(LlmChoice {
                connection: "claude".into(),
                model: Some("claude-haiku-5-5".into()),
                effort: Some("low".into()),
            }),
        );
        settings.set_choice(Task::Build, Some(LlmChoice::of("claude")));
        let model = |task| {
            let used = settings.connection_for(task).unwrap();
            (
                used.model.clone(),
                used.effort.clone().unwrap(),
                used.refusal_fallback(),
            )
        };
        assert_eq!(
            model(Task::Ask),
            ("claude-haiku-5-5".into(), "low".into(), false)
        );
        assert_eq!(
            model(Task::Build),
            ("claude-opus-5-5".into(), "high".into(), true)
        );
        assert_eq!(settings.used_by("claude"), "Ask · Build");
        assert_eq!(settings.used_by("ollama"), "");
        let saved = serde_json::to_value(&settings).unwrap();
        assert_eq!(saved["ask"]["model"], "claude-haiku-5-5");
        let again: LlmSettings = serde_json::from_value(saved).unwrap();
        assert_eq!(again, settings);

        // A choice of a connection that isn't there asks nothing.
        settings.set_choice(Task::Build, Some(LlmChoice::of("gone")));
        assert_eq!(settings.connection_for(Task::Build), None);
    }

    /// A removed connection takes its choices along: Ask to the manual,
    /// Build off. A server's model named in a choice replaces its own.
    #[test]
    fn a_removed_connection_takes_its_choices_along() {
        let mut settings = LlmSettings::default();
        settings.set_choice(Task::Ask, Some(LlmChoice::of("ollama")));
        settings.set_choice(Task::Build, Some(LlmChoice::of("claude")));
        settings.forget_connection("ollama");
        assert_eq!(settings.ask, AskChoice::Manual);
        assert!(settings.build.is_some());
        settings.forget_connection("claude");
        assert_eq!(settings.build, None);

        settings.set_choice(
            Task::Build,
            Some(LlmChoice {
                connection: "ollama".into(),
                model: Some("gemma3:4b".into()),
                effort: None,
            }),
        );
        let used = settings.connection_for(Task::Build).unwrap();
        assert_eq!(
            (used.model.as_str(), used.effort.as_deref()),
            ("gemma3:4b", None)
        );
        assert_eq!(Some(used.choice()), settings.build);
        assert_eq!(
            LlmUse::new(&used.connection, None).choice(),
            LlmChoice::of("ollama"),
            "its own model is not named"
        );
    }

    #[test]
    fn settings_fill_left_out_fields_with_defaults() {
        let json = r#"{"ask":{"connection":"lab"},"connections":[
            {"id":"lab","name":"Lab GPU","provider":"openAiCompatible","model":"llama3"},
            {"id":"claude","name":"Claude","provider":"claude"}]}"#;
        let settings: LlmSettings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.build, None);
        let lab = settings.connection_for(Task::Ask).unwrap().connection;
        assert_eq!(lab.name, "Lab GPU");
        let LlmConnectionKind::OpenAiCompatible(s) = &lab.kind else {
            panic!("{lab:?}");
        };
        assert_eq!(s.model, "llama3");
        assert_eq!(s.base_url, "http://localhost:11434/v1");
        assert!(s.json_mode);
        assert_eq!(
            settings.connection("claude").unwrap().kind,
            LlmConnectionKind::Claude(ClaudeSettings::default())
        );
        // Written back the same way.
        let again: LlmSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(again, settings);
    }

    #[test]
    fn connections_are_found_by_id_or_name_and_get_unique_ones() {
        let settings = LlmSettings::default();
        assert_eq!(settings.connection("OLLAMA").unwrap().id, "ollama");
        assert!(settings.connection("nope").is_none());

        assert_eq!(settings.new_id("Ollama"), "ollama-2");
        assert_eq!(settings.new_id("LM Studio"), "lm-studio");
        assert_eq!(settings.new_id(" !! "), "connection");
        assert_eq!(settings.unique_name("ollama", "x"), "ollama 2");
        // Its own name is no clash.
        assert_eq!(settings.unique_name("Ollama", "ollama"), "Ollama");
        assert_eq!(settings.unique_name("", "x"), "Connection");
    }

    #[test]
    fn keys_never_show_in_debug_output() {
        let mut keys = LlmKeys::default();
        keys.keys.insert("claude".into(), "sk-secret".into());
        let shown = format!("{keys:?}");
        assert!(
            shown.contains("claude") && !shown.contains("sk-secret"),
            "{shown}"
        );
    }

    #[test]
    fn keys_round_trip_and_a_missing_file_has_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("llm_keys.json");
        assert_eq!(load_llm_keys_from(&path).unwrap(), LlmKeys::default());
        let mut keys = LlmKeys::default();
        keys.keys.insert("claude".into(), "sk-secret".into());
        keys.keys.insert("ollama".into(), String::new());
        save_llm_keys_to(&path, &keys).unwrap();
        let loaded = load_llm_keys_from(&path).unwrap();
        assert_eq!(stored_key(&loaded, "claude"), Some("sk-secret"));
        assert_eq!(stored_key(&loaded, "ollama"), None);
        assert_eq!(loaded.version, LLM_KEYS_VERSION);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn an_unreadable_key_file_is_an_error_not_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("llm_keys.json");
        std::fs::write(&path, "{ not json").unwrap();
        assert!(load_llm_keys_from(&path).is_err());
    }

    /// Keys that can't be read (a folder where the file should be) are an
    /// error, not "no keys".
    #[test]
    fn unreadable_keys_are_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keys.json");
        std::fs::create_dir_all(&path).unwrap();
        let err = load_llm_keys_from(&path).unwrap_err();
        assert!(matches!(err, InternalErrors::Io(_)), "{err:?}");
        assert!(
            load_llm_keys_from(&dir.path().join("none.json"))
                .unwrap()
                .keys
                .is_empty()
        );
    }

    #[test]
    fn a_connection_names_its_provider() {
        let settings = LlmSettings::default();
        assert_eq!(
            settings.connection("claude").unwrap().provider(),
            LlmProvider::Claude
        );
        assert_eq!(
            settings.connection("ollama").unwrap().provider(),
            LlmProvider::OpenAiCompatible
        );
        let server = LlmUse::new(settings.connection("ollama").unwrap(), None);
        assert!(!server.refusal_fallback(), "only Claude falls back");
    }
}
