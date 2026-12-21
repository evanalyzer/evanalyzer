//! # evanalyzer_llm::backends::claude
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! Claude through Anthropic's Messages API (`POST /v1/messages`), streamed:
//! a whole project file is a long answer, and a stream keeps the connection
//! busy instead of idle until the answer is done; the app shows the
//! thinking and the text as they come ([`Delta`]).
//!
//! The system messages (the rules with the list of commands; for a Build
//! with room, every command's settings) are the same for every request, so
//! each is a block marked for prompt caching: within five minutes of a
//! request, the next reads them from the cache at a fraction of the price.

use std::io::{BufRead, BufReader};
use std::time::Duration;

use serde_json::{Value, json};
use ureq::Agent;

use super::http;
use crate::{
    Completion, Delta, LlmError, Message, OnDelta, Picture, PipelineGenerator, Role, Task, Tokens,
};

const API_VERSION: &str = "2026-10-21";
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

/// The most tokens of one answer asked for when the settings set none:
/// enough for a large project and the thinking before it.
pub const MAX_TOKENS: u32 = 64_000;

/// Settings of [`Claude`].
#[derive(Clone)]
pub struct ClaudeConfig {
    /// The API key from the Claude Console.
    pub api_key: String,
    /// Model id, e.g. `claude-opus-5-5`, `claude-sonnet-5-5`.
    pub model: String,
    /// Up to the API's path, without a trailing `/`.
    pub base_url: String,
    /// Most tokens of one answer, thinking included.
    pub max_tokens: u32,
    /// How hard the model thinks: `low`, `medium`, `high`, `xhigh`, `max`.
    pub effort: String,
    /// When a safety check declines the request, the API runs it again on
    /// another model by itself. Not every model supports it (e.g. Haiku):
    /// turn it off there.
    pub refusal_fallback: bool,
    /// Longest time one request may take, answer included.
    pub timeout: Duration,
}

impl ClaudeConfig {
    /// Claude Opus 5.5 on the Claude API, effort `high`.
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            model: "claude-opus-5-5".into(),
            base_url: "https://api.anthropic.com".into(),
            max_tokens: MAX_TOKENS,
            effort: "high".into(),
            refusal_fallback: true,
            timeout: Duration::from_secs(20 * 60),
        }
    }
}

/// Claude as [`PipelineGenerator`].
pub struct Claude {
    config: ClaudeConfig,
    name: String,
    agent: Agent,
}

impl Claude {
    pub fn new(config: ClaudeConfig) -> Self {
        Self {
            name: format!("Claude ({})", config.model),
            agent: http::agent(config.timeout),
            config,
        }
    }
}

impl std::fmt::Debug for Claude {
    /// Without the API key.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Claude")
            .field("model", &self.config.model)
            .field("base_url", &self.config.base_url)
            .finish_non_exhaustive()
    }
}

impl PipelineGenerator for Claude {
    fn name(&self) -> &str {
        &self.name
    }

    fn complete(&self, messages: &[Message], task: Task) -> Result<Completion, LlmError> {
        self.complete_streamed(messages, task, &mut |_| true)
    }

    fn complete_streamed(
        &self,
        messages: &[Message],
        _task: Task,
        on: &mut OnDelta<'_>,
    ) -> Result<Completion, LlmError> {
        let url = format!("{}/v1/messages", self.config.base_url);
        let mut headers = vec![
            ("x-api-key", self.config.api_key.as_str()),
            ("anthropic-version", API_VERSION),
        ];
        if self.config.refusal_fallback {
            headers.push(("anthropic-beta", FALLBACK_BETA));
        }
        let body = request_body(&self.config, messages);
        let response = http::post(&self.agent, &url, &headers, &body)?;
        read_stream(BufReader::new(response.into_body().into_reader()), on)
    }

    fn shown_request(&self, messages: &[Message], _task: Task) -> Option<String> {
        let body = body(&self.config, messages, &super::placeholder);
        Some(super::shown(
            &format!("{}/v1/messages", self.config.base_url),
            &body,
        ))
    }
}

/// The request: each system message as a cached block, the rest as turns.
fn request_body(config: &ClaudeConfig, messages: &[Message]) -> Value {
    body(config, messages, &|p| super::base64(&p.png))
}

/// [`request_body`], with `data` as each picture's data.
fn body(config: &ClaudeConfig, messages: &[Message], data: &dyn Fn(&Picture) -> String) -> Value {
    let system: Vec<Value> = messages
        .iter()
        .filter(|m| m.role == Role::System)
        .map(|m| json!({"type": "text", "text": m.content, "cache_control": {"type": "ephemeral"}}))
        .collect();
    let turns: Vec<Value> = messages
        .iter()
        .filter(|m| m.role != Role::System)
        .map(|m| {
            let role = if m.role == Role::User {
                "user"
            } else {
                "assistant"
            };
            if m.pictures.is_empty() {
                return json!({"role": role, "content": m.content});
            }
            // The pictures first, then the text that refers to them.
            let mut content: Vec<Value> = m
                .pictures
                .iter()
                .map(|p| {
                    json!({"type": "image", "source": {
                        "type": "base64",
                        "media_type": "image/png",
                        "data": data(p),
                    }})
                })
                .collect();
            content.push(json!({"type": "text", "text": m.content}));
            json!({"role": role, "content": content})
        })
        .collect();
    let mut body = json!({
        "model": config.model,
        "max_tokens": config.max_tokens,
        "stream": true,
        "system": system,
        "messages": turns,
        "output_config": {"effort": config.effort},
        // Also caches the whole chat, so a correction after an invalid
        // answer reads the earlier turns from the cache.
        "cache_control": {"type": "ephemeral"},
    });
    if config.refusal_fallback {
        body["fallbacks"] = json!("default");
    }
    body
}

/// Collects the answer text of a Messages API event stream, and its tokens,
/// telling `on` the thinking (a thinking block, also one whose text the
/// API leaves out) and each piece of text. Other blocks are skipped.
fn read_stream(reader: impl BufRead, on: &mut OnDelta<'_>) -> Result<Completion, LlmError> {
    let mut text = String::new();
    let mut stop_reason = String::new();
    let mut tokens = Tokens::default();
    for line in reader.lines() {
        let line = line.map_err(|e| LlmError::Backend(format!("stream broke off: {e}")))?;
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let Ok(event) = serde_json::from_str::<Value>(data.trim()) else {
            continue;
        };
        let go_on = match event["type"].as_str() {
            Some("content_block_start")
                if matches!(
                    event["content_block"]["type"].as_str(),
                    Some("thinking" | "redacted_thinking")
                ) =>
            {
                on(Delta::Thinking(""))
            }
            Some("content_block_delta") if event["delta"]["type"] == "thinking_delta" => on(
                Delta::Thinking(event["delta"]["thinking"].as_str().unwrap_or_default()),
            ),
            Some("content_block_delta") if event["delta"]["type"] == "text_delta" => {
                let piece = event["delta"]["text"].as_str().unwrap_or_default();
                text.push_str(piece);
                on(Delta::Text(piece))
            }
            // The input at the start, the output (so far) at the end; the
            // end may repeat the input, final.
            Some("message_start") => {
                read_usage(&event["message"]["usage"], &mut tokens);
                true
            }
            Some("message_delta") => {
                if let Some(reason) = event["delta"]["stop_reason"].as_str() {
                    stop_reason = reason.to_owned();
                }
                read_usage(&event["usage"], &mut tokens);
                true
            }
            Some("error") => {
                return Err(LlmError::Backend(
                    event["error"]["message"]
                        .as_str()
                        .unwrap_or("error in the stream")
                        .to_owned(),
                ));
            }
            _ => true,
        };
        if !go_on {
            return Err(LlmError::Stopped);
        }
    }
    match stop_reason.as_str() {
        "max_tokens" => Err(LlmError::Truncated),
        "refusal" => Err(LlmError::Refused),
        _ => Ok(Completion { text, tokens }),
    }
}

/// Takes what a stream event's `usage` tells into `tokens`.
fn read_usage(usage: &Value, tokens: &mut Tokens) {
    let count = |field: &str| usage[field].as_u64().and_then(|t| u32::try_from(t).ok());
    tokens.sent = input_tokens(usage).or(tokens.sent);
    tokens.cached = count("cache_read_input_tokens").or(tokens.cached);
    tokens.received = count("output_tokens").or(tokens.received);
}

/// All the input of a request: read uncached, written to the cache and
/// read from it (`input_tokens` alone is only the first).
fn input_tokens(usage: &Value) -> Option<u32> {
    let parts = [
        "input_tokens",
        "cache_creation_input_tokens",
        "cache_read_input_tokens",
    ]
    .map(|field| usage[field].as_u64());
    if parts.iter().all(Option::is_none) {
        return None;
    }
    let sum: u64 = parts.into_iter().flatten().sum();
    u32::try_from(sum).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_caches_the_system_text_and_maps_roles() {
        let messages = [
            Message::new(Role::System, "rules"),
            Message::new(Role::System, "every command"),
            Message::new(Role::User, "q"),
            Message::new(Role::Assistant, "a"),
            Message::new(Role::User, "q2"),
        ];
        let body = request_body(&ClaudeConfig::new("key"), &messages);
        assert_eq!(body["system"][0]["text"], "rules");
        assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
        // A second system message is a cache point of its own: an Ask
        // shares the first with a Build.
        assert_eq!(body["system"][1]["text"], "every command");
        assert_eq!(body["system"][1]["cache_control"]["type"], "ephemeral");
        assert_eq!(body["messages"].as_array().unwrap().len(), 3);
        assert_eq!(body["messages"][1]["role"], "assistant");
        assert_eq!(body["stream"], true);
        assert_eq!(body["fallbacks"], "default");
        // The key goes in a header only.
        assert!(!body.to_string().contains("key\""));
    }

    /// A message with pictures: each as a Base64 PNG block, then its text.
    #[test]
    fn pictures_go_before_their_text() {
        let mut question = Message::new(Role::User, "what is this?");
        question.pictures = vec![crate::Picture {
            name: "Region 1".into(),
            png: std::sync::Arc::from(&b"foo"[..]),
            width: 2,
            height: 2,
            facts: String::new(),
        }];
        let messages = [Message::new(Role::System, "rules"), question];
        let body = request_body(&ClaudeConfig::new("key"), &messages);
        let content = &body["messages"][0]["content"];
        assert_eq!(content[0]["type"], "image");
        assert_eq!(content[0]["source"]["media_type"], "image/png");
        assert_eq!(content[0]["source"]["data"], "Zm9v");
        assert_eq!(content[1]["text"], "what is this?");
    }

    /// "What is sent" shows the request as sending makes it: its address
    /// and body, the picture's data as a placeholder, never the key.
    #[test]
    fn the_shown_request_is_the_sent_one_without_picture_data() {
        let mut question = Message::new(Role::User, "what is this?");
        question.pictures = vec![crate::Picture {
            name: "Region 1".into(),
            png: std::sync::Arc::from(&b"foo"[..]),
            width: 312,
            height: 247,
            facts: String::new(),
        }];
        let messages = [Message::new(Role::System, "rules"), question];
        let claude = Claude::new(ClaudeConfig::new("secret-key"));
        let shown = claude.shown_request(&messages, Task::Ask).unwrap();
        let (address, body) = shown.split_once("\n\n").unwrap();
        assert_eq!(address, "POST https://api.anthropic.com/v1/messages");
        let mut sent = request_body(&claude.config, &messages);
        sent["messages"][0]["content"][0]["source"]["data"] =
            "<PNG 312 × 247 px, 1 KB, not shown here>".into();
        assert_eq!(serde_json::from_str::<Value>(body).unwrap(), sent);
        assert!(!shown.contains("secret-key"));
    }

    #[test]
    fn stream_collects_only_answer_text() {
        let stream = "\
event: message_start
data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":120,\"cache_creation_input_tokens\":30,\"cache_read_input_tokens\":9000,\"output_tokens\":1}}}

event: content_block_delta
data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"hm\"}}

event: content_block_delta
data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"{\\\"a\\\":\"}}

event: ping
data: {\"type\":\"ping\"}

event: content_block_delta
data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"1}\"}}

event: message_delta
data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":8}}
";
        let mut told = Vec::new();
        let reply = read_stream(stream.as_bytes(), &mut |d| {
            told.push(format!("{d:?}"));
            true
        })
        .unwrap();
        assert_eq!(reply.text, "{\"a\":1}");
        // Thinking, then the text piece by piece.
        assert_eq!(
            told,
            ["Thinking(\"hm\")", "Text(\"{\\\"a\\\":\")", "Text(\"1}\")"]
        );
        // Stopped at the first piece: no answer.
        assert!(matches!(
            read_stream(stream.as_bytes(), &mut |_| false),
            Err(LlmError::Stopped)
        ));
        // Uncached, written to and read from the cache: all sent; the
        // output as the end tells it.
        assert_eq!(
            reply.tokens,
            Tokens {
                sent: Some(9150),
                cached: Some(9000),
                received: Some(8)
            }
        );
    }

    #[test]
    fn stream_reports_cut_off_refused_and_error() {
        let cut = "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"max_tokens\"}}\n";
        assert!(matches!(
            read_stream(cut.as_bytes(), &mut |_| true),
            Err(LlmError::Truncated)
        ));
        let refused =
            "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"refusal\"}}\n";
        assert!(matches!(
            read_stream(refused.as_bytes(), &mut |_| true),
            Err(LlmError::Refused)
        ));
        let error = "data: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n";
        let Err(LlmError::Backend(text)) = read_stream(error.as_bytes(), &mut |_| true) else {
            panic!()
        };
        assert_eq!(text, "Overloaded");
    }

    /// One request to a local server: what it got (head and body) and
    /// what it answered, an event stream.
    fn serve_once(body: &str) -> (String, std::thread::JoinHandle<String>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let reply = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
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
    fn completes_against_a_server_with_the_key_in_a_header() {
        let stream = "event: message_start\n\
             data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":12}}}\n\n\
             data: not json\n\
             data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"hello\"}}\n\
             data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":3}}\n";
        let (url, server) = serve_once(stream);
        let mut config = ClaudeConfig::new("sk-test");
        config.base_url = url;
        config.model = "claude-haiku-5-5".into();
        let backend = Claude::new(config);
        assert_eq!(backend.name(), "Claude (claude-haiku-5-5)");

        let answer = backend
            .complete(&[Message::new(Role::User, "hi")], Task::Ask)
            .unwrap();

        assert_eq!(answer.text, "hello");
        assert_eq!(answer.tokens.sent, Some(12));
        assert_eq!(answer.tokens.received, Some(3));
        let request = server.join().unwrap().to_ascii_lowercase();
        assert!(request.starts_with("post /v1/messages "), "{request}");
        assert!(request.contains("x-api-key: sk-test"), "{request}");
        assert!(
            request.contains(&format!("anthropic-version: {API_VERSION}").to_ascii_lowercase())
        );
        assert!(request.contains(&format!("anthropic-beta: {FALLBACK_BETA}").to_ascii_lowercase()));
        assert!(
            request.contains("\"model\":\"claude-haiku-5-5\""),
            "{request}"
        );
    }

    #[test]
    fn without_the_refusal_fallback_no_beta_header_is_sent() {
        let stream = "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"ok\"}}\n";
        let (url, server) = serve_once(stream);
        let mut config = ClaudeConfig::new("sk-test");
        config.base_url = url;
        config.refusal_fallback = false;
        let answer = Claude::new(config)
            .complete(&[Message::new(Role::User, "hi")], Task::Build)
            .unwrap();
        assert_eq!(answer.text, "ok");
        let request = server.join().unwrap().to_ascii_lowercase();
        assert!(!request.contains("anthropic-beta"), "{request}");
    }

    #[test]
    fn the_debug_output_never_shows_the_key() {
        let backend = Claude::new(ClaudeConfig::new("sk-very-secret"));
        let shown = format!("{backend:?}");
        assert!(shown.contains("claude-opus-5-5"), "{shown}");
        assert!(shown.contains("https://api.anthropic.com"), "{shown}");
        assert!(!shown.contains("sk-very-secret"), "{shown}");
    }

    #[test]
    fn a_stream_that_breaks_off_is_an_error() {
        struct Broken;
        impl std::io::Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("reset"))
            }
        }
        let Err(LlmError::Backend(text)) = read_stream(BufReader::new(Broken), &mut |_| true)
        else {
            panic!("expected a backend error")
        };
        assert!(text.starts_with("stream broke off"), "{text}");
        // An error event without a message still is one.
        let bare = "data: {\"type\":\"error\"}\n";
        let Err(LlmError::Backend(text)) = read_stream(bare.as_bytes(), &mut |_| true) else {
            panic!("expected a backend error")
        };
        assert_eq!(text, "error in the stream");
    }
}
