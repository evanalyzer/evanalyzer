//! # llm
//!
//! The LLM settings of this user (`llm` in the app settings: the
//! connections - Claude, a local Ollama, ChatGPT, ... - and the one asked)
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

/// The LLM settings of this user: the connections set up (Claude, a local
/// Ollama, ChatGPT, ...) and the one asked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LlmSettings {
    /// Off: the AI assistant asks no model - an Ask only searches the
    /// manual on this computer, nothing is sent; Build is off.
    pub enabled: bool,
    /// The id of the connection asked; one that isn't there (removed)
    /// means the first.
    pub active: String,
    pub connections: Vec<LlmConnection>,
}

impl Default for LlmSettings {
    /// Claude, and a local Ollama: ready once its model is pulled
    /// (`ollama pull qwen3:8b`).
    fn default() -> Self {
        let claude = LlmConnection::new(
            "claude",
            "Claude",
            LlmConnectionKind::Claude(Default::default()),
        );
        let ollama = LlmConnection::new(
            "ollama",
            "Ollama",
            LlmConnectionKind::OpenAiCompatible(Default::default()),
        );
        Self {
            enabled: true,
            active: claude.id.clone(),
            connections: vec![claude, ollama],
        }
    }
}

impl LlmSettings {
    /// The connection asked: the active one, else the first.
    pub fn active_connection(&self) -> Option<&LlmConnection> {
        self.connections
            .iter()
            .find(|c| c.id == self.active)
            .or_else(|| self.connections.first())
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
    /// Fixed once made: its key and the active choice follow a rename.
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

    /// The model asked (its id, e.g. `claude-opus-5-5` or `qwen3:8b`).
    pub fn model(&self) -> &str {
        match &self.kind {
            LlmConnectionKind::Claude(c) => &c.model,
            LlmConnectionKind::OpenAiCompatible(s) => &s.model,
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

/// See [`ClaudeConfig`]; a field left out has its default there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClaudeSettings {
    pub model: String,
    /// `low`, `medium`, `high`, `xhigh` or `max`.
    pub effort: String,
    /// The most tokens of one answer, thinking included. Unset: the API is
    /// asked for [`evanalyzer_llm::backends::claude::MAX_TOKENS`], and a
    /// third of `context_size` is kept for the answer - as for every
    /// connection ([`crate::llm::budget`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    pub base_url: String,
    /// Off for models without server-side fallback (e.g. Haiku).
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
            model: c.model,
            effort: c.effort,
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

    #[test]
    fn settings_fill_left_out_fields_with_defaults() {
        let json = r#"{"active":"lab","connections":[
            {"id":"lab","name":"Lab GPU","provider":"openAiCompatible","model":"llama3"},
            {"id":"claude","name":"Claude","provider":"claude"}]}"#;
        let settings: LlmSettings = serde_json::from_str(json).unwrap();
        let lab = settings.active_connection().unwrap();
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
        let mut settings = LlmSettings::default();
        assert_eq!(settings.active_connection().unwrap().id, "claude");
        assert_eq!(settings.connection("OLLAMA").unwrap().id, "ollama");
        assert!(settings.connection("nope").is_none());
        // A removed active one: the first is asked.
        settings.active = "gone".into();
        assert_eq!(settings.active_connection().unwrap().id, "claude");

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
}
