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

use crate::user::llm::{
    LlmConnection, LlmConnectionKind, LlmKeys, LlmSettings, LlmUse, stored_key,
};
use evanalyzer_cfg::core_types::InternalErrors;
use evanalyzer_llm::backends::claude::{Claude, ClaudeConfig, MAX_TOKENS};
use evanalyzer_llm::backends::openai::{OpenAiCompatible, OpenAiConfig};
pub use evanalyzer_llm::backends::openai::{ServerModel, list_models};
pub use evanalyzer_llm::{
    Budget, Completion, Delta, LlmError, Message, OnDelta, Picture, PipelineGenerator,
    PipelineRequest, Requests, Role, Task, Tokens, excerpts, figure, help, prompt, references,
};
use std::time::Duration;

/// The connection `name_or_id` names in `settings`; none named: the one
/// Build asks, else Ask's, else the first.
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
        None => [Task::Build, Task::Ask]
            .into_iter()
            .find_map(|task| {
                let id = settings.connection_for(task)?.connection.id;
                settings.connection(&id)
            })
            .or_else(|| settings.connections.first())
            .ok_or_else(|| {
                InternalErrors::InvalidArgument(
                    "no AI connection set up - add one in Settings › AI assistant".into(),
                )
            }),
    }
}

/// The connection `name_or_id` as `task` asks it: with `task`'s model and
/// level if its choice is that connection, else its defaults; `model`
/// instead, if given. None named: the one `task` asks - an error if it asks
/// none (an Ask the manual, Build off).
pub fn connection_use(
    settings: &LlmSettings,
    name_or_id: Option<&str>,
    model: Option<&str>,
    task: Task,
) -> Result<LlmUse, InternalErrors> {
    let used = match name_or_id {
        Some(_) => {
            let named = connection(settings, name_or_id)?;
            settings
                .connection_for(task)
                .filter(|u| u.id == named.id)
                .unwrap_or_else(|| LlmUse::new(named, None))
        }
        None => settings.connection_for(task).ok_or_else(|| {
            InternalErrors::InvalidArgument(
                match task {
                    Task::Ask => "Ask only searches the manual - choose a model in the AI panel's chip, or name a connection with --connection",
                    Task::Build => "Build is off - choose a model in the AI panel's chip, or name a connection with --connection",
                }
                .into(),
            )
        })?,
    };
    Ok(match model {
        Some(model) => LlmUse {
            model: model.to_owned(),
            ..used
        },
        None => used,
    })
}

/// The generator of the connection `name_or_id` (see [`connection_use`]),
/// with its key from `keys`.
pub fn generator(
    settings: &LlmSettings,
    name_or_id: Option<&str>,
    model: Option<&str>,
    task: Task,
    keys: &LlmKeys,
) -> Result<Box<dyn PipelineGenerator>, InternalErrors> {
    connection_generator(&connection_use(settings, name_or_id, model, task)?, keys)
}

/// The generator of `used` as it is, with its key from `keys`. A model
/// without the refusal fallback (Haiku) is asked without it, else the API
/// refuses the request.
pub fn connection_generator(
    used: &LlmUse,
    keys: &LlmKeys,
) -> Result<Box<dyn PipelineGenerator>, InternalErrors> {
    let connection = &used.connection;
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
                model: used.model.clone(),
                base_url: s.base_url.trim_end_matches('/').to_owned(),
                max_tokens: s.max_tokens.unwrap_or(MAX_TOKENS),
                effort: used
                    .effort
                    .clone()
                    .unwrap_or_else(crate::user::llm::default_claude_effort),
                refusal_fallback: used.refusal_fallback(),
                timeout: Duration::from_secs(s.timeout_secs),
            }))
        }
        LlmConnectionKind::OpenAiCompatible(s) => Box::new(OpenAiCompatible::new(OpenAiConfig {
            base_url: s.base_url.trim_end_matches('/').to_owned(),
            model: used.model.clone(),
            api_key: key.map(str::to_owned),
            json_mode: s.json_mode,
            max_tokens: s.max_tokens,
            timeout: Duration::from_secs(s.timeout_secs),
        })),
    })
}

/// The models the connection `name_or_id` (default: see [`connection`])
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
    use crate::user::llm::{LlmChoice, OpenAiSettings};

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
        let mut settings = LlmSettings::default();
        let none = LlmKeys::default();
        let err = generator(&settings, None, None, Task::Build, &none)
            .err()
            .unwrap();
        assert!(err.to_string().contains("Build is off"), "{err}");
        settings.set_choice(Task::Build, Some(LlmChoice::of("claude")));
        let err = generator(&settings, None, None, Task::Build, &none)
            .err()
            .unwrap();
        assert!(err.to_string().contains("set-key claude"), "{err}");
        let local = generator(&settings, Some("Ollama"), Some("phi4"), Task::Build, &none).unwrap();
        assert_eq!(local.name(), "phi4 (http://localhost:11434/v1)");
        let err = generator(&settings, Some("ChatGPT"), None, Task::Build, &none)
            .err()
            .unwrap();
        assert!(err.to_string().contains("Claude, Ollama"), "{err}");
    }

    /// The task's choice when it is the connection named, else that
    /// connection's defaults; a model given replaces either; Haiku goes
    /// without the refusal fallback.
    #[test]
    fn a_connection_is_used_with_the_task_s_choice() {
        let mut settings = LlmSettings::default();
        let err = connection_use(&settings, None, None, Task::Ask).unwrap_err();
        assert!(
            err.to_string().contains("only searches the manual"),
            "{err}"
        );
        settings.set_choice(
            Task::Ask,
            Some(LlmChoice {
                connection: "claude".into(),
                model: Some("claude-sonnet-5-5".into()),
                effort: Some("low".into()),
            }),
        );
        settings.set_choice(Task::Build, Some(LlmChoice::of("claude")));
        let ask = connection_use(&settings, None, None, Task::Ask).unwrap();
        assert_eq!(
            (ask.model.as_str(), ask.effort.as_deref()),
            ("claude-sonnet-5-5", Some("low"))
        );
        let named = connection_use(&settings, Some("Claude"), None, Task::Ask).unwrap();
        assert_eq!(named, ask);
        let build = connection_use(&settings, None, None, Task::Build).unwrap();
        assert_eq!(build.model, "claude-opus-5-5");
        let haiku = connection_use(&settings, None, Some("claude-haiku-5-5"), Task::Ask).unwrap();
        assert_eq!(haiku.effort.as_deref(), Some("low"));
        assert!(!haiku.refusal_fallback() && build.refusal_fallback());
        let other = connection_use(&settings, Some("ollama"), None, Task::Ask).unwrap();
        assert_eq!(other.model, "qwen3:8b");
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

    /// With its key Claude is set up (nothing is sent before a request):
    /// the model of the task's choice.
    #[test]
    fn claude_with_a_key_is_the_task_s_model() {
        let mut settings = LlmSettings::default();
        settings.set_choice(Task::Build, Some(LlmChoice::of("claude")));
        let mut keys = LlmKeys::default();
        keys.keys.insert("claude".into(), "sk-test".into());
        let claude = generator(&settings, None, None, Task::Build, &keys).unwrap();
        assert_eq!(claude.name(), "Claude (claude-opus-5-5)");
        let other = generator(
            &settings,
            Some("claude"),
            Some("claude-haiku-5-5"),
            Task::Build,
            &keys,
        )
        .unwrap();
        assert_eq!(other.name(), "Claude (claude-haiku-5-5)");
        // An empty key is no key.
        keys.keys.insert("claude".into(), String::new());
        assert!(generator(&settings, None, None, Task::Build, &keys).is_err());
    }

    /// None named: the one Build asks, else Ask's, else the first; without
    /// any connection an error that says where to add one.
    #[test]
    fn the_connection_meant_without_a_name() {
        let mut settings = LlmSettings::default();
        let first = settings.connections[0].id.clone();
        assert_eq!(connection(&settings, None).unwrap().id, first);
        settings.set_choice(Task::Ask, Some(LlmChoice::of("ollama")));
        assert_eq!(connection(&settings, None).unwrap().id, "ollama");
        settings.set_choice(Task::Build, Some(LlmChoice::of("claude")));
        assert_eq!(connection(&settings, None).unwrap().id, "claude");

        let empty = LlmSettings {
            connections: Vec::new(),
            ..LlmSettings::default()
        };
        let err = connection(&empty, None).unwrap_err();
        assert!(err.to_string().contains("no AI connection set up"), "{err}");
    }
}
