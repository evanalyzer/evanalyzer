//! # llm
//!
//! The AI assistant (see `docs/llm.md`): the [`PipelineGenerator`] of a
//! provider, made from the user's LLM settings and API keys (both in
//! [`crate::user::llm`]), and a Build answer as changes to tick off
//! ([`proposal`]).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

pub mod proposal;

use crate::user::llm::{LlmKeys, LlmProvider, LlmSettings, stored_key};
use evanalyzer_cfg::core_types::InternalErrors;
use evanalyzer_llm::backends::claude::{Claude, ClaudeConfig};
use evanalyzer_llm::backends::openai::{OpenAiCompatible, OpenAiConfig};
pub use evanalyzer_llm::backends::openai::{ServerModel, list_models};
pub use evanalyzer_llm::{
    Budget, Completion, LlmError, Message, PipelineGenerator, PipelineRequest, Requests, Role,
    Task, Tokens, references,
};
use std::time::Duration;

/// The generator of `provider` (default: the active one), with `model`
/// instead of the saved one if given and the key from `keys`.
pub fn generator(
    settings: &LlmSettings,
    provider: Option<LlmProvider>,
    model: Option<&str>,
    keys: &LlmKeys,
) -> Result<Box<dyn PipelineGenerator>, InternalErrors> {
    let provider = provider.unwrap_or(settings.active);
    let key = stored_key(keys, provider);
    Ok(match provider {
        LlmProvider::Claude => {
            let s = &settings.claude;
            let key = key.ok_or_else(|| {
                InternalErrors::InvalidArgument(
                    "no API key for claude - set it with `evanalyzer cli llm set-key claude`"
                        .into(),
                )
            })?;
            Box::new(Claude::new(ClaudeConfig {
                api_key: key.to_owned(),
                model: model.unwrap_or(&s.model).to_owned(),
                base_url: s.base_url.trim_end_matches('/').to_owned(),
                max_tokens: s.max_tokens,
                effort: s.effort.clone(),
                refusal_fallback: s.refusal_fallback,
                timeout: Duration::from_secs(s.timeout_secs),
            }))
        }
        LlmProvider::OpenAiCompatible => {
            let s = &settings.open_ai_compatible;
            Box::new(OpenAiCompatible::new(OpenAiConfig {
                base_url: s.base_url.trim_end_matches('/').to_owned(),
                model: model.unwrap_or(&s.model).to_owned(),
                api_key: key.map(str::to_owned),
                json_mode: s.json_mode,
                max_tokens: s.max_tokens,
                timeout: Duration::from_secs(s.timeout_secs),
            }))
        }
    })
}

/// The models the OpenAI-compatible server offers, sorted by name: the one
/// at `base_url` (default: the saved address), asked with the key from
/// `keys` if there is one.
pub fn server_models(
    settings: &LlmSettings,
    base_url: Option<&str>,
    keys: &LlmKeys,
) -> Result<Vec<ServerModel>, LlmError> {
    let url = base_url
        .unwrap_or(&settings.open_ai_compatible.base_url)
        .trim();
    if url.is_empty() {
        return Err(LlmError::Backend("no server address".into()));
    }
    list_models(url, stored_key(keys, LlmProvider::OpenAiCompatible))
}

/// The tokens one request to `provider` (default: the active one) may
/// take, and how many of them are kept for the answer: the most it may
/// write (`maxTokens`), at most half; for a local server without
/// `maxTokens` a third, which holds a small project and the thinking
/// before it.
pub fn budget(settings: &LlmSettings, provider: Option<LlmProvider>) -> Budget {
    let (context, answer) = match provider.unwrap_or(settings.active) {
        LlmProvider::Claude => {
            let s = &settings.claude;
            (s.context_size, s.max_tokens)
        }
        LlmProvider::OpenAiCompatible => {
            let s = &settings.open_ai_compatible;
            (s.context_size, s.max_tokens.unwrap_or(s.context_size / 3))
        }
    };
    Budget {
        context: context as usize,
        answer: answer.min(context / 2) as usize,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without an address there is no one to ask.
    #[test]
    fn server_models_need_an_address() {
        let mut settings = LlmSettings::default();
        settings.open_ai_compatible.base_url = " ".into();
        let err = server_models(&settings, None, &LlmKeys::default()).unwrap_err();
        assert!(err.to_string().contains("no server address"), "{err}");
    }

    #[test]
    fn claude_needs_a_key_a_local_server_does_not() {
        let settings = LlmSettings::default();
        let none = LlmKeys::default();
        let err = generator(&settings, None, None, &none).err().unwrap();
        assert!(err.to_string().contains("set-key claude"), "{err}");
        let local = generator(
            &settings,
            Some(LlmProvider::OpenAiCompatible),
            Some("phi4"),
            &none,
        )
        .unwrap();
        assert_eq!(local.name(), "phi4 (http://localhost:11434/v1)");
    }

    #[test]
    fn the_answer_gets_at_most_half_of_the_budget() {
        let mut settings = LlmSettings::default();
        let claude = budget(&settings, None);
        assert_eq!((claude.context, claude.answer), (128_000, 64_000));
        settings.claude.max_tokens = 200_000;
        assert_eq!(budget(&settings, None).answer, 64_000);
        let local = budget(&settings, Some(LlmProvider::OpenAiCompatible));
        assert_eq!((local.context, local.answer), (16_384, 5_461));
        settings.open_ai_compatible.max_tokens = Some(2_000);
        let local = budget(&settings, Some(LlmProvider::OpenAiCompatible));
        assert_eq!(local.answer, 2_000);
    }
}
