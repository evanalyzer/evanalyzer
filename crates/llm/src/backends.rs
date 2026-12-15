//! # evanalyzer_llm::backends
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! The providers behind [`PipelineGenerator`](crate::PipelineGenerator):
//!
//! - [`claude::Claude`] - Anthropic's Messages API.
//! - [`openai::OpenAiCompatible`] - the chat completions API of OpenAI,
//!   which local servers speak too: llama.cpp (`llama-server`), Ollama,
//!   vLLM, LM Studio. Models from Hugging Face run through one of these.
//!
//! API keys come from the caller (user settings), never from environment
//! variables, and are never written to a log or a `Debug` output.

pub mod claude;
mod http;
pub mod openai;
