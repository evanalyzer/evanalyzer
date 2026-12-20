//! # llm
//!
//! The AI assistant (see `docs/dev/llm.md`): the [`PipelineGenerator`] of a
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

use crate::user::llm::{LlmConnection, LlmConnectionKind, LlmKeys, LlmSettings, stored_key};
use evanalyzer_cfg::core_types::InternalErrors;
use evanalyzer_llm::backends::claude::{Claude, ClaudeConfig, MAX_TOKENS};
use evanalyzer_llm::backends::openai::{OpenAiCompatible, OpenAiConfig};
pub use evanalyzer_llm::backends::openai::{ServerModel, list_models};
pub use evanalyzer_llm::{
    Budget, Completion, Delta, LlmError, Message, OnDelta, Picture, PipelineGenerator,
    PipelineRequest, Requests, Role, Task, Tokens, excerpts, figure, help, prompt, references,
};
use std::time::Duration;

/// The connection `name_or_id` (default: the active one) of `settings`.
pub fn connection<'s>(
    settings: &'s LlmSettings,
    name_or_id: Option<&str>,
) -> Result<&'s LlmConnection, InternalErrors> {
    match name_or_id {
        Some(wanted) => settings.connection(wanted).ok_or_else(|| {
            let known: Vec<&str> = settings
                .connections
                .iter()
                .map(|c| c.name.as_str())
                .collect();
            InternalErrors::InvalidArgument(format!(
                "no AI connection \"{wanted}\" - set up: {}",
                known.join(", ")
            ))
        }),
        None => settings.active_connection().ok_or_else(|| {
            InternalErrors::InvalidArgument(
                "no AI connection set up - add one in Settings › AI assistant".into(),
            )
        }),
    }
}

/// The generator of the connection `name_or_id` (default: the active
/// one), with `model` instead of the saved one if given and its key from
/// `keys`.
pub fn generator(
    settings: &LlmSettings,
    name_or_id: Option<&str>,
    model: Option<&str>,
    keys: &LlmKeys,
) -> Result<Box<dyn PipelineGenerator>, InternalErrors> {
    let connection = connection(settings, name_or_id)?;
    let key = stored_key(keys, &connection.id);
    Ok(match &connection.kind {
        LlmConnectionKind::Claude(s) => {
            let key = key.ok_or_else(|| {
                InternalErrors::InvalidArgument(format!(
                    "no API key for {} - set it with `evanalyzer cli llm set-key {}`",
                    connection.name, connection.id
                ))
            })?;
            Box::new(Claude::new(ClaudeConfig {
                api_key: key.to_owned(),
                model: model.unwrap_or(&s.model).to_owned(),
                base_url: s.base_url.trim_end_matches('/').to_owned(),
                max_tokens: s.max_tokens.unwrap_or(MAX_TOKENS),
                effort: s.effort.clone(),
                refusal_fallback: s.refusal_fallback,
                timeout: Duration::from_secs(s.timeout_secs),
            }))
        }
        LlmConnectionKind::OpenAiCompatible(s) => Box::new(OpenAiCompatible::new(OpenAiConfig {
            base_url: s.base_url.trim_end_matches('/').to_owned(),
            model: model.unwrap_or(&s.model).to_owned(),
            api_key: key.map(str::to_owned),
            json_mode: s.json_mode,
            max_tokens: s.max_tokens,
            timeout: Duration::from_secs(s.timeout_secs),
        })),
    })
}

/// The models the connection `name_or_id` (default: the active one)
/// offers, sorted by name: an OpenAI-compatible server is asked
/// (`base_url` instead of its saved address if given), with its key.
pub fn server_models(
    settings: &LlmSettings,
    name_or_id: Option<&str>,
    base_url: Option<&str>,
    keys: &LlmKeys,
) -> Result<Vec<ServerModel>, InternalErrors> {
    let connection = connection(settings, name_or_id)?;
    let LlmConnectionKind::OpenAiCompatible(s) = &connection.kind else {
        return Err(InternalErrors::InvalidArgument(format!(
            "{} is a Claude connection: its models are Opus, Sonnet and Haiku",
            connection.name
        )));
    };
    let url = base_url.unwrap_or(&s.base_url).trim();
    if url.is_empty() {
        return Err(InternalErrors::InvalidArgument(format!(
            "{} has no server address",
            connection.name
        )));
    }
    list_models(url, stored_key(keys, &connection.id))
        .map_err(|e| InternalErrors::Generic(e.to_string()))
}

/// The tokens one request to the connection may take, and how many of
/// them are kept for the answer - one rule for every connection: the most
/// it may write (`maxTokens`), at most half; without `maxTokens` a third,
/// which holds a project and the thinking before it. The prompt gets the
/// rest, and whether a Build is one request or two follows from it
/// ([`evanalyzer_llm::prompt::choose`]).
pub fn budget(connection: &LlmConnection) -> Budget {
    let context = connection.context_size();
    let answer = connection.max_tokens().unwrap_or(context / 3);
    Budget {
        context: context as usize,
        answer: answer.min(context / 2) as usize,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::user::llm::OpenAiSettings;

    fn server(settings: &mut LlmSettings) -> &mut OpenAiSettings {
        match &mut settings.connection_mut("ollama").unwrap().kind {
            LlmConnectionKind::OpenAiCompatible(s) => s,
            other => panic!("{other:?}"),
        }
    }

    /// Without an address there is no one to ask; Claude has no list.
    #[test]
    fn server_models_need_a_server_with_an_address() {
        let mut settings = LlmSettings::default();
        server(&mut settings).base_url = " ".into();
        let none = LlmKeys::default();
        let err = server_models(&settings, Some("ollama"), None, &none).unwrap_err();
        assert!(err.to_string().contains("no server address"), "{err}");
        let err = server_models(&settings, None, None, &none).unwrap_err();
        assert!(err.to_string().contains("Claude connection"), "{err}");
    }

    #[test]
    fn claude_needs_a_key_a_local_server_does_not() {
        let settings = LlmSettings::default();
        let none = LlmKeys::default();
        let err = generator(&settings, None, None, &none).err().unwrap();
        assert!(err.to_string().contains("set-key claude"), "{err}");
        let local = generator(&settings, Some("Ollama"), Some("phi4"), &none).unwrap();
        assert_eq!(local.name(), "phi4 (http://localhost:11434/v1)");
        let err = generator(&settings, Some("ChatGPT"), None, &none)
            .err()
            .unwrap();
        assert!(err.to_string().contains("Claude, Ollama"), "{err}");
    }

    #[test]
    fn the_answer_gets_at_most_half_of_the_budget() {
        let mut settings = LlmSettings::default();
        // One rule for Claude and every server: unset, a third.
        let claude = budget(settings.connection("claude").unwrap());
        assert_eq!((claude.context, claude.answer), (128_000, 42_666));
        if let LlmConnectionKind::Claude(c) = &mut settings.connection_mut("claude").unwrap().kind {
            c.max_tokens = Some(200_000);
        }
        assert_eq!(
            budget(settings.connection("claude").unwrap()).answer,
            64_000
        );
        let local = budget(settings.connection("ollama").unwrap());
        assert_eq!((local.context, local.answer), (16_384, 5_461));
        server(&mut settings).max_tokens = Some(2_000);
        assert_eq!(budget(settings.connection("ollama").unwrap()).answer, 2_000);
    }
}
