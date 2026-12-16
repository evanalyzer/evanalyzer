//! # llm
//!
//! The LLM settings of this user (`llm` in the app settings: the provider
//! used and the settings of each) and their API keys (`llm_keys.json`).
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

/// Which provider creates and changes pipelines.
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

/// The LLM settings of this user: the provider used, and the settings of
/// each provider (kept when another one is active).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LlmSettings {
    pub active: LlmProvider,
    pub claude: ClaudeSettings,
    /// Ollama's address by default: ready once its model is pulled
    /// (`ollama pull qwen3:8b`).
    pub open_ai_compatible: OpenAiSettings,
}

/// See [`ClaudeConfig`]; a field left out has its default there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClaudeSettings {
    pub model: String,
    /// `low`, `medium`, `high`, `xhigh` or `max`.
    pub effort: String,
    pub max_tokens: u32,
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
            max_tokens: c.max_tokens,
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
    /// Unset: the server's limit.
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

/// The API keys, by provider (`llm_keys.json`).
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmKeys {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub keys: BTreeMap<LlmProvider, String>,
}

impl std::fmt::Debug for LlmKeys {
    /// The providers only, never a key.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LlmKeys")
            .field("providers", &self.keys.keys().collect::<Vec<_>>())
            .finish()
    }
}

/// The format of `llm_keys.json`; a change that older versions would
/// misread raises it.
pub const LLM_KEYS_VERSION: u32 = 1;

/// The key of `provider`, if one is stored (an empty one counts as none).
pub fn stored_key(keys: &LlmKeys, provider: LlmProvider) -> Option<&str> {
    keys.keys
        .get(&provider)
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
        let json = r#"{"active":"openAiCompatible","openAiCompatible":{"model":"llama3"}}"#;
        let settings: LlmSettings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.active, LlmProvider::OpenAiCompatible);
        let s = &settings.open_ai_compatible;
        assert_eq!(s.model, "llama3");
        assert_eq!(s.base_url, "http://localhost:11434/v1");
        assert!(s.json_mode);
        assert_eq!(settings.claude, ClaudeSettings::default());
    }

    #[test]
    fn keys_never_show_in_debug_output() {
        let mut keys = LlmKeys::default();
        keys.keys.insert(LlmProvider::Claude, "sk-secret".into());
        let shown = format!("{keys:?}");
        assert!(
            shown.contains("Claude") && !shown.contains("sk-secret"),
            "{shown}"
        );
    }

    #[test]
    fn keys_round_trip_and_a_missing_file_has_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("llm_keys.json");
        assert_eq!(load_llm_keys_from(&path).unwrap(), LlmKeys::default());
        let mut keys = LlmKeys::default();
        keys.keys.insert(LlmProvider::Claude, "sk-secret".into());
        keys.keys
            .insert(LlmProvider::OpenAiCompatible, String::new());
        save_llm_keys_to(&path, &keys).unwrap();
        let loaded = load_llm_keys_from(&path).unwrap();
        assert_eq!(stored_key(&loaded, LlmProvider::Claude), Some("sk-secret"));
        assert_eq!(stored_key(&loaded, LlmProvider::OpenAiCompatible), None);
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
