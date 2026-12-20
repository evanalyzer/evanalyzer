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
//! (`http://localhost:11434/v1`), vLLM, LM Studio.
//!
//! Streamed (`stream: true`, the tokens in the last chunk): a local model
//! on a CPU writes slowly, and the app shows its thinking and its text as
//! they come ([`Delta`]). The thinking comes as `reasoning_content`
//! (llama.cpp, vLLM), `reasoning` (Ollama, OpenRouter) or, from a server
//! that doesn't split it off, as a `<think>` block at the start of the
//! text - never part of the answer. A server that answers in one piece
//! anyway is read so.

use std::io::{BufRead, BufReader};
use std::time::Duration;

use serde_json::{Value, json};
use ureq::Agent;

use super::http;
use crate::{
    Completion, Delta, LlmError, Message, OnDelta, Picture, PipelineGenerator, Role, Task, Tokens,
};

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
        self.complete_streamed(messages, task, &mut |_| true)
    }

    fn complete_streamed(
        &self,
        messages: &[Message],
        task: Task,
        on: &mut OnDelta<'_>,
    ) -> Result<Completion, LlmError> {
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
        read_stream(BufReader::new(response.into_body().into_reader()), on)
    }

    fn shown_request(&self, messages: &[Message], task: Task) -> Option<String> {
        let body = body(&self.config, messages, task, &super::placeholder);
        Some(super::shown(
            &format!("{}/chat/completions", self.config.base_url),
            &body,
        ))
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
    body(config, messages, task, &|p| super::base64(&p.png))
}

/// [`request_body`], with `data` as each picture's data.
fn body(
    config: &OpenAiConfig,
    messages: &[Message],
    task: Task,
    data: &dyn Fn(&Picture) -> String,
) -> Value {
    // The system messages at the start as one: many servers' chat
    // templates take only one, and a server's prefix cache doesn't need
    // them apart.
    let systems = messages
        .iter()
        .take_while(|m| m.role == Role::System)
        .count();
    let joined = (systems > 1).then(|| {
        Message::new(
            Role::System,
            messages[..systems]
                .iter()
                .map(|m| m.content.as_str())
                .collect::<Vec<_>>()
                .join("\n\n"),
        )
    });
    let messages = match &joined {
        Some(one) => std::iter::once(one)
            .chain(&messages[systems..])
            .collect::<Vec<_>>(),
        None => messages.iter().collect(),
    };
    let messages: Vec<Value> = messages
        .into_iter()
        .map(|m| {
            let role = match m.role {
                Role::System => "system",
                Role::User => "user",
                Role::Assistant => "assistant",
            };
            if m.pictures.is_empty() {
                return json!({"role": role, "content": m.content});
            }
            // The text, then the pictures as data URLs.
            let mut content = vec![json!({"type": "text", "text": m.content})];
            content.extend(m.pictures.iter().map(|p| {
                json!({"type": "image_url", "image_url": {
                    "url": format!("data:image/png;base64,{}", data(p)),
                }})
            }));
            json!({"role": role, "content": content})
        })
        .collect();
    let mut body = json!({
        "model": config.model,
        "messages": messages,
        "stream": true,
        "stream_options": {"include_usage": true},
    });
    if config.json_mode && task == Task::Build {
        body["response_format"] = json!({"type": "json_object"});
    }
    if let Some(max) = config.max_tokens {
        body["max_tokens"] = json!(max);
    }
    body
}

/// The answer of a streamed request (`data:` lines, one chunk each, up to
/// `data: [DONE]`): its text, telling `on` the thinking and each piece of
/// text, and its tokens (the last chunk's `usage`). A body without
/// `data:` lines is a whole answer ([`read_answer`]).
fn read_stream(reader: impl BufRead, on: &mut OnDelta<'_>) -> Result<Completion, LlmError> {
    let mut content = Content::default();
    let mut tokens = Tokens::default();
    let mut finish = String::new();
    let mut streamed = false;
    let mut whole = String::new();
    for line in reader.lines() {
        let line = line.map_err(|e| LlmError::Backend(format!("stream broke off: {e}")))?;
        let Some(data) = line.strip_prefix("data:") else {
            // Comments (`: OPENROUTER PROCESSING`), blank lines - or a
            // whole answer.
            if !streamed {
                whole.push_str(&line);
                whole.push('\n');
            }
            continue;
        };
        streamed = true;
        let data = data.trim();
        if data == "[DONE]" {
            break;
        }
        let Ok(chunk) = serde_json::from_str::<Value>(data) else {
            continue;
        };
        failed(&chunk)?;
        let delta = &chunk["choices"][0]["delta"];
        let go_on = match ["reasoning_content", "reasoning"]
            .iter()
            .find_map(|f| delta[*f].as_str().filter(|t| !t.is_empty()))
        {
            Some(thought) => on(Delta::Thinking(thought)),
            None => true,
        } && match delta["content"].as_str() {
            Some(piece) if !piece.is_empty() => match content.push(piece) {
                Piece::Thinking => on(Delta::Thinking("")),
                Piece::Text(new) if !new.is_empty() => on(Delta::Text(new)),
                _ => true,
            },
            _ => true,
        };
        if !go_on {
            return Err(LlmError::Stopped);
        }
        if let Some(reason) = chunk["choices"][0]["finish_reason"].as_str() {
            finish = reason.to_owned();
        }
        if chunk["usage"].is_object() {
            tokens = usage(&chunk["usage"]);
        }
    }
    if !streamed {
        let answer = serde_json::from_str(&whole)
            .map_err(|e| LlmError::Backend(format!("answer is no JSON: {e}")))?;
        let reply = read_answer(&answer)?;
        if !on(Delta::Text(&reply.text)) {
            return Err(LlmError::Stopped);
        }
        return Ok(reply);
    }
    match finish.as_str() {
        "length" => Err(LlmError::Truncated),
        "content_filter" => Err(LlmError::Refused),
        _ => Ok(Completion {
            text: content.text().to_owned(),
            tokens,
        }),
    }
}

/// What a piece of text is ([`Content::push`]).
enum Piece<'a> {
    /// Inside a `<think>` block at the start.
    Thinking,
    /// New text of the answer (maybe nothing yet: a `<` that may start
    /// `<think>`).
    Text(&'a str),
}

/// The streamed text, a `<think>` block at its start kept apart.
#[derive(Default)]
struct Content {
    raw: String,
    /// Where the answer starts in `raw`, once known.
    start: Option<usize>,
    /// How much of `raw` was told.
    told: usize,
}

impl Content {
    const OPEN: &'static str = "<think>";
    const CLOSE: &'static str = "</think>";

    fn push(&mut self, piece: &str) -> Piece<'_> {
        self.raw.push_str(piece);
        if self.start.is_none() {
            let lead = self.raw.len() - self.raw.trim_start().len();
            let rest = &self.raw[lead..];
            if rest.starts_with(Self::OPEN) {
                let Some(end) = rest.find(Self::CLOSE) else {
                    return Piece::Thinking;
                };
                self.start = Some(lead + end + Self::CLOSE.len());
            } else if Self::OPEN.starts_with(rest) {
                // Maybe the start of `<think>`.
                return Piece::Text("");
            } else {
                self.start = Some(0);
            }
            self.told = self.start.unwrap_or(0);
        }
        let new = &self.raw[self.told..];
        self.told = self.raw.len();
        Piece::Text(new)
    }

    /// The answer: without a `<think>` block, without the space after it.
    fn text(&self) -> &str {
        match self.start {
            Some(start) if start > 0 => self.raw[start..].trim_start(),
            Some(_) => &self.raw,
            // Ended inside an open `<think>`: no answer; else what came.
            None if self.raw.trim_start().starts_with(Self::OPEN) => "",
            None => &self.raw,
        }
    }
}

/// A chunk or answer that says the model failed: a router (OpenRouter)
/// answers 200 also when the model behind it failed, with an `error`
/// object at the top or in the choice and the finish reason `error`.
fn failed(answer: &Value) -> Result<(), LlmError> {
    let choice = &answer["choices"][0];
    let failed = choice["finish_reason"].as_str() == Some("error");
    if failed || answer["error"].is_object() || choice["error"].is_object() {
        let message = [&answer["error"], &choice["error"]]
            .into_iter()
            .find_map(|e| e["message"].as_str())
            .unwrap_or("the model stopped with an error");
        return Err(LlmError::Backend(message.to_owned()));
    }
    Ok(())
}

/// What a server tells of the tokens. Every server we know reports the
/// prompt and the answer (Ollama, llama.cpp, LM Studio, vLLM, OpenRouter,
/// OpenAI), the cached part only some (OpenAI, OpenRouter); what one
/// doesn't tell shows none.
fn usage(usage: &Value) -> Tokens {
    let count = |v: &Value| v.as_u64().and_then(|t| u32::try_from(t).ok());
    Tokens {
        sent: count(&usage["prompt_tokens"]),
        cached: count(&usage["prompt_tokens_details"]["cached_tokens"]),
        received: count(&usage["completion_tokens"]),
    }
}

/// The text of the first choice of a whole (not streamed) answer. A router (OpenRouter) answers 200 also
/// when the model behind it failed: with an `error` object at the top or
/// in the choice and the finish reason `error` - its message is the error.
fn read_answer(answer: &Value) -> Result<Completion, LlmError> {
    failed(answer)?;
    let choice = &answer["choices"][0];
    match choice["finish_reason"].as_str() {
        Some("length") => return Err(LlmError::Truncated),
        Some("content_filter") => return Err(LlmError::Refused),
        _ => {}
    }
    let raw = choice["message"]["content"]
        .as_str()
        .ok_or_else(|| LlmError::Backend(format!("answer without text: {answer}")))?;
    let mut content = Content::default();
    content.push(raw);
    Ok(Completion {
        text: content.text().to_owned(),
        tokens: usage(&answer["usage"]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    /// Several system messages at the start go as one: many chat
    /// templates reject a second.
    #[test]
    fn the_system_messages_go_as_one() {
        let config = OpenAiConfig::local("http://x/v1", "m");
        let body = request_body(
            &config,
            &[
                Message::new(Role::System, "rules"),
                Message::new(Role::System, "every command"),
                Message::new(Role::User, "u"),
            ],
            Task::Build,
        );
        let messages = body["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["role"], "system");
        assert_eq!(messages[0]["content"], "rules\n\nevery command");
        assert_eq!(messages[1]["content"], "u");
    }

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
        assert_eq!(body["stream"], true);
        assert_eq!(body["stream_options"]["include_usage"], true);
        // An answer in words: never JSON only, or "Hello" comes back as {}.
        let body = request_body(&config, &[], Task::Ask);
        assert!(body.get("response_format").is_none());
        config.json_mode = false;
        config.max_tokens = None;
        let body = request_body(&config, &[], Task::Build);
        assert!(body.get("response_format").is_none() && body.get("max_tokens").is_none());
    }

    /// A message with pictures: its text, then each as a PNG data URL.
    #[test]
    fn pictures_follow_their_text_as_data_urls() {
        let mut question = Message::new(Role::User, "what is this?");
        question.pictures = vec![crate::Picture {
            name: "Region 1".into(),
            png: std::sync::Arc::from(&b"foo"[..]),
            width: 2,
            height: 2,
            facts: String::new(),
        }];
        let body = request_body(
            &OpenAiConfig::local("http://x/v1", "m"),
            &[question],
            Task::Ask,
        );
        let content = &body["messages"][0]["content"];
        assert_eq!(content[0]["text"], "what is this?");
        assert_eq!(content[1]["image_url"]["url"], "data:image/png;base64,Zm9v");
    }

    /// A streamed answer: thinking (as a field or a `<think>` block) told
    /// as such and never part of the text, the text piece by piece, the
    /// tokens from the last chunk.
    #[test]
    fn a_stream_tells_thinking_and_text_and_its_tokens() {
        let stream = "\
data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"reasoning\":\"hm\"}}]}

: OPENROUTER PROCESSING

data: {\"choices\":[{\"delta\":{\"content\":\"Use \"}}]}

data: {\"choices\":[{\"delta\":{\"content\":\"Watershed.\"},\"finish_reason\":\"stop\"}]}

data: {\"choices\":[],\"usage\":{\"prompt_tokens\":900,\"completion_tokens\":12}}

data: [DONE]
";
        let mut told = Vec::new();
        let reply = read_stream(stream.as_bytes(), &mut |d| {
            told.push(format!("{d:?}"));
            true
        })
        .unwrap();
        assert_eq!(reply.text, "Use Watershed.");
        assert_eq!(
            told,
            ["Thinking(\"hm\")", "Text(\"Use \")", "Text(\"Watershed.\")"]
        );
        assert_eq!(reply.tokens.sent, Some(900));
        assert_eq!(reply.tokens.received, Some(12));

        // A server that leaves the thinking in the text, the tags cut in
        // pieces.
        let tagged = ["<th", "ink>let me ", "see</thi", "nk>\n\nUse ", "Otsu."]
            .map(|c| {
                format!(
                    "data: {}\n",
                    json!({"choices": [{"delta": {"content": c}}]})
                )
            })
            .concat();
        let mut told = Vec::new();
        let reply = read_stream(tagged.as_bytes(), &mut |d| {
            told.push(format!("{d:?}"));
            true
        })
        .unwrap();
        assert_eq!(reply.text, "Use Otsu.");
        assert_eq!(
            told,
            [
                "Thinking(\"\")",
                "Thinking(\"\")",
                "Text(\"\\n\\nUse \")",
                "Text(\"Otsu.\")"
            ]
        );

        // Stopped: no answer.
        assert!(matches!(
            read_stream(stream.as_bytes(), &mut |_| false),
            Err(LlmError::Stopped)
        ));
        // Cut off, and a router's error in the stream.
        let cut =
            "data: {\"choices\":[{\"delta\":{\"content\":\"{\"},\"finish_reason\":\"length\"}]}\n";
        assert!(matches!(
            read_stream(cut.as_bytes(), &mut |_| true),
            Err(LlmError::Truncated)
        ));
        let error = "data: {\"error\":{\"message\":\"upstream timed out\"}}\n";
        let err = read_stream(error.as_bytes(), &mut |_| true).unwrap_err();
        assert_eq!(err.to_string(), "LLM backend error: upstream timed out");
    }

    /// A whole answer keeps only the text after a `<think>` block.
    #[test]
    fn a_think_block_is_no_part_of_the_answer() {
        let mut content = Content::default();
        content.push("<think>\nhm\n</think>\n\nYes.");
        assert_eq!(content.text(), "Yes.");
        let mut content = Content::default();
        content.push("<b>bold</b>");
        assert_eq!(content.text(), "<b>bold</b>");
        let mut content = Content::default();
        content.push("<think>never done");
        assert_eq!(content.text(), "");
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

    /// "What is sent" shows the request to the chat endpoint, pictures as
    /// placeholders.
    #[test]
    fn the_shown_request_goes_to_the_chat_endpoint() {
        let backend = OpenAiCompatible::new(OpenAiConfig::local("http://host:1/v1", "m"));
        let shown = backend
            .shown_request(&[Message::new(Role::User, "count nuclei")], Task::Ask)
            .unwrap();
        assert!(
            shown.contains("http://host:1/v1/chat/completions"),
            "{shown}"
        );
        assert!(shown.contains("count nuclei"), "{shown}");
    }

    #[test]
    fn an_earlier_answer_goes_as_the_assistant_s() {
        let body = request_body(
            &OpenAiConfig::local("http://x/v1", "m"),
            &[
                Message::new(Role::User, "q"),
                Message::new(Role::Assistant, "a"),
            ],
            Task::Ask,
        );
        assert_eq!(body["messages"][1]["role"], "assistant");
        assert_eq!(body["messages"][1]["content"], "a");
    }

    /// Unreadable chunks are skipped; an answer that isn't streamed can
    /// still be stopped.
    #[test]
    fn broken_chunks_are_skipped_and_a_whole_answer_can_be_stopped() {
        let stream = "data: {broken\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n";
        let reply = read_stream(stream.as_bytes(), &mut |_| true).unwrap();
        assert_eq!(reply.text, "ok");

        let whole = r#"{"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"hi"}}]}"#;
        assert!(matches!(
            read_stream(whole.as_bytes(), &mut |_| false),
            Err(LlmError::Stopped)
        ));
        assert_eq!(
            read_stream(whole.as_bytes(), &mut |_| true).unwrap().text,
            "hi"
        );
    }

    /// A `<` could still become `<think>`: nothing is told until it can't.
    #[test]
    fn a_possible_think_start_waits() {
        let mut content = Content::default();
        assert!(matches!(content.push("<th"), Piece::Text("")));
        assert_eq!(content.text(), "<th", "ended there: the text as it came");
        assert!(matches!(
            content.push("e answer"),
            Piece::Text("<the answer")
        ));
        assert_eq!(content.text(), "<the answer");
    }
}
