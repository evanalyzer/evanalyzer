//! # evanalyzer_llm::backends::openai
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! The chat completions API (`POST {base_url}/chat/completions`): OpenAI,
//! routers like OpenRouter (`https://openrouter.ai/api/v1`, model ids like
//! `anthropic/claude-sonnet-4.5`), and the local servers that speak it -
//! llama.cpp's `llama-server` (`http://localhost:8080/v1`), Ollama
//! (`http://localhost:11434/v1`), vLLM, LM Studio. Not streamed: a local
//! server on the same machine has no proxy that would cut an idle
//! connection.

use std::time::Duration;

use serde_json::{Value, json};
use ureq::Agent;

use super::http;
use crate::{Completion, LlmError, Message, PipelineGenerator, Role, Task, Tokens};

/// Settings of [`OpenAiCompatible`].
#[derive(Clone)]
pub struct OpenAiConfig {
    /// Up to and with the version, without a trailing `/`, e.g.
    /// `http://localhost:11434/v1`, `https://openrouter.ai/api/v1` or
    /// `https://api.openai.com/v1`.
    pub base_url: String,
    /// The model as the server names it, e.g. `qwen3:8b` or
    /// `anthropic/claude-sonnet-4.5` (OpenRouter).
    pub model: String,
    /// Sent as `Authorization: Bearer`. A local server mostly needs none,
    /// OpenRouter and OpenAI do.
    pub api_key: Option<String>,
    /// Asks the server for JSON only (`response_format: json_object`) when
    /// a project is built ([`Task::Build`]), never for an answer in words.
    /// Keeps small local models from writing text around the project.
    /// Turn off for a server that rejects it.
    pub json_mode: bool,
    /// Most tokens of one answer. `None` leaves it to the server.
    pub max_tokens: Option<u32>,
    /// Longest time one request may take, answer included. A local model
    /// on a CPU may need many minutes for a whole project.
    pub timeout: Duration,
}

impl OpenAiConfig {
    /// A local server without key, JSON mode on.
    pub fn local(base_url: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            model: model.into(),
            api_key: None,
            json_mode: true,
            max_tokens: None,
            timeout: Duration::from_secs(60 * 60),
        }
    }
}

/// A chat completions server as [`PipelineGenerator`].
pub struct OpenAiCompatible {
    config: OpenAiConfig,
    name: String,
    agent: Agent,
}

impl OpenAiCompatible {
    pub fn new(config: OpenAiConfig) -> Self {
        Self {
            name: format!("{} ({})", config.model, config.base_url),
            agent: http::agent(config.timeout),
            config,
        }
    }
}

impl std::fmt::Debug for OpenAiCompatible {
    /// Without the API key.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAiCompatible")
            .field("model", &self.config.model)
            .field("base_url", &self.config.base_url)
            .finish_non_exhaustive()
    }
}

impl PipelineGenerator for OpenAiCompatible {
    fn name(&self) -> &str {
        &self.name
    }

    fn complete(&self, messages: &[Message], task: Task) -> Result<Completion, LlmError> {
        let url = format!("{}/chat/completions", self.config.base_url);
        let auth = self
            .config
            .api_key
            .as_ref()
            .map(|key| format!("Bearer {key}"));
        let headers: Vec<(&str, &str)> = auth
            .as_deref()
            .map(|a| vec![("authorization", a)])
            .unwrap_or_default();
        let response = http::post(
            &self.agent,
            &url,
            &headers,
            &request_body(&self.config, messages, task),
        )?;
        read_answer(&http::read_json(response)?)
    }
}

/// A model a server offers ([`list_models`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerModel {
    /// Its name for requests, e.g. `qwen3:8b` or `anthropic/claude-sonnet-4.5`.
    pub id: String,
    /// Its context window in tokens, if the server tells it (OpenRouter).
    pub context: Option<u32>,
}

/// The models the server at `base_url` offers (`GET {base_url}/models`,
/// which OpenAI, OpenRouter, Ollama, llama.cpp, vLLM and LM Studio all
/// answer), sorted by name. `api_key` only for a server that asks for one
/// (OpenAI). Gives up after 10 s: a server that doesn't answer by then is
/// shown as not reachable.
pub fn list_models(base_url: &str, api_key: Option<&str>) -> Result<Vec<ServerModel>, LlmError> {
    let url = format!("{}/models", base_url.trim_end_matches('/'));
    let auth = api_key.map(|key| format!("Bearer {key}"));
    let headers: Vec<(&str, &str)> = auth
        .as_deref()
        .map(|a| vec![("authorization", a)])
        .unwrap_or_default();
    let agent = http::agent(Duration::from_secs(10));
    read_models(&http::read_json(http::get(&agent, &url, &headers)?)?)
}

fn read_models(answer: &Value) -> Result<Vec<ServerModel>, LlmError> {
    let list = answer["data"]
        .as_array()
        .ok_or_else(|| LlmError::Backend("the server sent no list of models".into()))?;
    let mut models: Vec<ServerModel> = list
        .iter()
        .filter_map(|m| {
            Some(ServerModel {
                id: m["id"].as_str()?.to_owned(),
                context: m["context_length"]
                    .as_u64()
                    .and_then(|c| u32::try_from(c).ok()),
            })
        })
        .collect();
    models.sort_by(|a, b| a.id.cmp(&b.id));
    models.dedup_by(|a, b| a.id == b.id);
    Ok(models)
}

fn request_body(config: &OpenAiConfig, messages: &[Message], task: Task) -> Value {
    let messages: Vec<Value> = messages
        .iter()
        .map(|m| {
            let role = match m.role {
                Role::System => "system",
                Role::User => "user",
                Role::Assistant => "assistant",
            };
            json!({"role": role, "content": m.content})
        })
        .collect();
    let mut body = json!({"model": config.model, "messages": messages});
    if config.json_mode && task == Task::Build {
        body["response_format"] = json!({"type": "json_object"});
    }
    if let Some(max) = config.max_tokens {
        body["max_tokens"] = json!(max);
    }
    body
}

/// The text of the first choice. A router (OpenRouter) answers 200 also
/// when the model behind it failed: with an `error` object at the top or
/// in the choice and the finish reason `error` - its message is the error.
fn read_answer(answer: &Value) -> Result<Completion, LlmError> {
    let choice = &answer["choices"][0];
    let failed = choice["finish_reason"].as_str() == Some("error");
    if failed || answer["error"].is_object() || choice["error"].is_object() {
        let message = [&answer["error"], &choice["error"]]
            .into_iter()
            .find_map(|e| e["message"].as_str())
            .unwrap_or("the model stopped with an error");
        return Err(LlmError::Backend(message.to_owned()));
    }
    match choice["finish_reason"].as_str() {
        Some("length") => return Err(LlmError::Truncated),
        Some("content_filter") => return Err(LlmError::Refused),
        _ => {}
    }
    let text = choice["message"]["content"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| LlmError::Backend(format!("answer without text: {answer}")))?;
    // Every server we know reports the prompt and the answer (Ollama,
    // llama.cpp, LM Studio, vLLM, OpenRouter, OpenAI), the cached part
    // only some (OpenAI, OpenRouter); what one doesn't tell shows none.
    let usage = &answer["usage"];
    let count = |v: &Value| v.as_u64().and_then(|t| u32::try_from(t).ok());
    let tokens = Tokens {
        sent: count(&usage["prompt_tokens"]),
        cached: count(&usage["prompt_tokens_details"]["cached_tokens"]),
        received: count(&usage["completion_tokens"]),
    };
    Ok(Completion { text, tokens })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    #[test]
    fn request_maps_roles_and_options() {
        let mut config = OpenAiConfig::local("http://x/v1", "m");
        config.max_tokens = Some(100);
        let body = request_body(
            &config,
            &[
                Message::new(Role::System, "s"),
                Message::new(Role::User, "u"),
            ],
            Task::Build,
        );
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["content"], "u");
        assert_eq!(body["response_format"]["type"], "json_object");
        assert_eq!(body["max_tokens"], 100);
        // An answer in words: never JSON only, or "Hello" comes back as {}.
        let body = request_body(&config, &[], Task::Ask);
        assert!(body.get("response_format").is_none());
        config.json_mode = false;
        config.max_tokens = None;
        let body = request_body(&config, &[], Task::Build);
        assert!(body.get("response_format").is_none() && body.get("max_tokens").is_none());
    }

    #[test]
    fn answer_reports_cut_off() {
        let cut = json!({"choices": [{"finish_reason": "length", "message": {"content": "{"}}]});
        assert!(matches!(read_answer(&cut), Err(LlmError::Truncated)));
    }

    #[test]
    fn answer_reports_error_of_the_model_behind() {
        let in_choice = json!({"choices": [{"finish_reason": "error",
            "error": {"code": 502, "message": "upstream timed out"},
            "message": {"content": ""}}]});
        let err = read_answer(&in_choice).unwrap_err();
        assert_eq!(err.to_string(), "LLM backend error: upstream timed out");
        let at_top = json!({"error": {"code": 429, "message": "rate limited"}});
        let err = read_answer(&at_top).unwrap_err();
        assert_eq!(err.to_string(), "LLM backend error: rate limited");
        let bare = json!({"choices": [{"finish_reason": "error", "message": {}}]});
        let err = read_answer(&bare).unwrap_err();
        assert_eq!(
            err.to_string(),
            "LLM backend error: the model stopped with an error"
        );
    }

    /// One request to a local server: what it got and what it answered.
    fn serve_once(status: &str, body: &str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let reply = format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut head = String::new();
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap();
                }
                head.push_str(&line);
                if line == "\r\n" {
                    break;
                }
            }
            let mut request_body = vec![0; length];
            reader.read_exact(&mut request_body).unwrap();
            reader.get_mut().write_all(reply.as_bytes()).unwrap();
            head + &String::from_utf8(request_body).unwrap()
        });
        (url, handle)
    }

    #[test]
    fn completes_against_a_server() {
        let (url, server) = serve_once(
            "200 OK",
            r#"{"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"{}"}}],"usage":{"prompt_tokens":812,"completion_tokens":2,"prompt_tokens_details":{"cached_tokens":512}}}"#,
        );
        let mut config = OpenAiConfig::local(url, "qwen3:8b");
        config.api_key = Some("secret".into());
        let backend = OpenAiCompatible::new(config);
        let answer = backend
            .complete(&[Message::new(Role::User, "hi")], Task::Ask)
            .unwrap();
        assert_eq!(answer.text, "{}");
        assert_eq!(
            answer.tokens,
            Tokens {
                sent: Some(812),
                cached: Some(512),
                received: Some(2)
            }
        );
        let request = server.join().unwrap();
        assert!(
            request.starts_with("POST /v1/chat/completions"),
            "{request}"
        );
        assert!(
            request
                .to_ascii_lowercase()
                .contains("authorization: bearer secret")
        );
        assert!(request.contains("\"model\":\"qwen3:8b\""));
        assert!(!format!("{backend:?}").contains("secret"));
    }

    /// The models of a server, sorted, with the context window where the
    /// server tells it (OpenRouter), the key sent if there is one.
    #[test]
    fn lists_the_models_of_a_server() {
        let (url, server) = serve_once(
            "200 OK",
            r#"{"object":"list","data":[{"id":"qwen3:8b","object":"model"},{"id":"gemma3:4b"},{"id":"anthropic/claude-sonnet-4.5","context_length":200000},{"object":"model"}]}"#,
        );
        let models = list_models(&format!("{url}/"), Some("secret")).unwrap();
        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            ["anthropic/claude-sonnet-4.5", "gemma3:4b", "qwen3:8b"]
        );
        assert_eq!(models[0].context, Some(200_000));
        assert_eq!(models[1].context, None);
        let request = server.join().unwrap();
        assert!(request.starts_with("GET /v1/models "), "{request}");
        assert!(
            request
                .to_ascii_lowercase()
                .contains("authorization: bearer secret")
        );
        assert!(read_models(&json!({"error": "x"})).is_err());
    }

    #[test]
    fn server_error_carries_its_message() {
        let (url, server) = serve_once(
            "404 Not Found",
            r#"{"error":{"message":"model 'x' not found"}}"#,
        );
        let backend = OpenAiCompatible::new(OpenAiConfig::local(url, "x"));
        let err = backend
            .complete(&[Message::new(Role::User, "hi")], Task::Ask)
            .unwrap_err();
        server.join().unwrap();
        assert_eq!(
            err.to_string(),
            "LLM backend error: 404 model 'x' not found"
        );
    }
}
