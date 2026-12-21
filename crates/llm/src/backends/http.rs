//! # evanalyzer_llm::backends::http
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! The one HTTP POST every backend makes: JSON in, status checked, the
//! provider's error text out on failure.

use std::time::Duration;

use serde_json::Value;
use ureq::Agent;

use crate::LlmError;

/// An agent that hands every status back (the provider's error body is
/// the useful message) and gives up after `timeout` for the whole request.
pub fn agent(timeout: Duration) -> Agent {
    Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .build()
        .into()
}

/// POSTs `body` to `url` with `headers`. A status other than 2xx becomes
/// [`LlmError::Backend`] with the provider's message.
pub fn post(
    agent: &Agent,
    url: &str,
    headers: &[(&str, &str)],
    body: &Value,
) -> Result<ureq::http::Response<ureq::Body>, LlmError> {
    let mut request = agent.post(url).header("content-type", "application/json");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = request
        .send(body.to_string())
        .map_err(|e| LlmError::Backend(format!("{url}: {e}")))?;
    success(response)
}

/// GETs `url` with `headers`, like [`post`].
pub fn get(
    agent: &Agent,
    url: &str,
    headers: &[(&str, &str)],
) -> Result<ureq::http::Response<ureq::Body>, LlmError> {
    let mut request = agent.get(url);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = request
        .call()
        .map_err(|e| LlmError::Backend(format!("{url}: {e}")))?;
    success(response)
}

/// The response if its status is 2xx, else [`LlmError::Backend`] with the
/// provider's message.
fn success(
    mut response: ureq::http::Response<ureq::Body>,
) -> Result<ureq::http::Response<ureq::Body>, LlmError> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let text = response.body_mut().read_to_string().unwrap_or_default();
    Err(LlmError::Backend(format!(
        "{} {}",
        status.as_u16(),
        error_message(&text)
    )))
}

/// The `error.message` of a provider's error body (Anthropic, OpenAI and
/// the local servers all use it), else the body as it is.
pub fn error_message(body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_owned))
        .unwrap_or_else(|| body.trim().to_owned())
}

/// Reads a whole JSON response body.
pub fn read_json(response: ureq::http::Response<ureq::Body>) -> Result<Value, LlmError> {
    let text = response
        .into_body()
        .read_to_string()
        .map_err(|e| LlmError::Backend(format!("cannot read the answer: {e}")))?;
    serde_json::from_str(&text).map_err(|e| LlmError::Backend(format!("answer is no JSON: {e}")))
}
