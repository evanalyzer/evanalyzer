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
pub use evanalyzer_llm::{
    LlmError, Message, PipelineGenerator, PipelineRequest, Role, Task, references,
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
